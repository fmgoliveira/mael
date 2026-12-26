mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use mael_proto::{AccountStatus, CalendarState, EventResponse, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::calendar::{replace_account_events, set_state, NewCalendar, NewEvent};
use serde_json::{json, Value};

const HOUR: i64 = 3_600_000;

fn authed(method: &str, uri: &str, token: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

async fn seed(app: &TestApp, user: &str, id: &str, provider: Provider) {
    upsert_account(
        &mut app.state.store.pool().acquire().await.unwrap(),
        &AccountRecord {
            id: id.into(),
            user_id: user.into(),
            name: id.into(),
            email: format!("{id}@example.com"),
            provider,
            color: 2,
            config: json!({}),
            status: AccountStatus::Ok,
            status_detail: None,
            created_at: 1,
            position: 0,
        },
    )
    .await
    .unwrap();
}

fn event(id: &str, title: &str, start: i64, hours: i64) -> NewEvent {
    NewEvent {
        provider_event_id: id.into(),
        series_id: None,
        etag: None,
        title: title.into(),
        start_ms: start,
        end_ms: start + hours * HOUR,
        tz: None,
        all_day: false,
        location: Some("Room 1".into()),
        status: "confirmed".into(),
        response: EventResponse::Accepted,
        busy: true,
        web_link: Some("https://calendar.example/e".into()),
        attendee_count: 3,
    }
}

#[tokio::test]
async fn status_agenda_and_free_slots() {
    let app = TestApp::new().await;
    let (_, t) = app.login("198.51.100.50").await;
    let token = t["access_token"].as_str().unwrap().to_owned();
    let user: String = mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    seed(&app, &user, "g1", Provider::Gmail).await;
    seed(&app, &user, "g2", Provider::Graph).await;
    seed(&app, &user, "i1", Provider::Imap).await;
    let now = now_ms();
    let busy_start = (now / HOUR + 3) * HOUR;
    {
        let mut conn = app.state.store.pool().acquire().await.unwrap();
        set_state(
            &mut conn,
            &user,
            "g1",
            CalendarState::Enabled,
            Some(now),
            None,
        )
        .await
        .unwrap();
        replace_account_events(
            &mut conn,
            &user,
            "g1",
            &[(
                NewCalendar {
                    remote_id: "primary".into(),
                    name: "Work".into(),
                    is_primary: true,
                },
                vec![event("e1", "Planning", busy_start, 2)],
            )],
        )
        .await
        .unwrap();
        for (k, v) in [
            ("calendar.work_days", json!([1, 2, 3, 4, 5, 6, 7])),
            ("calendar.work_start", json!("00:00")),
            ("calendar.work_end", json!("23:00")),
        ] {
            mael_store::settings::set_setting(&mut conn, &user, k, &v, now)
                .await
                .unwrap();
        }
    }

    // Status: Gmail enabled, Graph never granted, IMAP has no calendar.
    let (s, v) = app
        .json(authed("GET", "/api/v1/agenda/status", &token))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["any_enabled"], true);
    let state_of = |id: &str| -> Value {
        v["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["account_id"] == id)
            .unwrap()["state"]
            .clone()
    };
    assert_eq!(state_of("g1"), "enabled");
    assert_eq!(state_of("g2"), "needs_reconnect");
    assert_eq!(state_of("i1"), "unsupported");

    // Agenda.
    let uri = format!("/api/v1/agenda?from={}&to={}", now, now + 24 * HOUR);
    let (s, v) = app.json(authed("GET", &uri, &token)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let events = v["events"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["title"], "Planning");
    assert_eq!(events[0]["calendar_name"], "Work");
    assert_eq!(events[0]["color"], 2);
    // A bad range is refused.
    let uri = format!("/api/v1/agenda?from={}&to={}", now, now - 1);
    let (s, _) = app.json(authed("GET", &uri, &token)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Free slots never overlap the busy event, nor its 15 minute buffer.
    let (s, v) = app
        .json(authed(
            "GET",
            "/api/v1/agenda/free?days=7&duration=60&buffer=15&limit=20&tz=Europe/Lisbon",
            &token,
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["time_zone"], "Europe/Lisbon");
    let slots = v["slots"].as_array().unwrap();
    assert!(!slots.is_empty() && slots.len() <= 20);
    for sl in slots {
        let (a, b) = (
            sl["start_ms"].as_i64().unwrap(),
            sl["end_ms"].as_i64().unwrap(),
        );
        assert!(a >= now, "no slot in the past");
        assert_eq!(b - a, HOUR);
        let (bs, be) = (busy_start - HOUR / 4, busy_start + 2 * HOUR + HOUR / 4);
        assert!(b <= bs || a >= be, "slot {a}-{b} touches the busy event");
    }
    // Unknown zones and empty working weeks are refused.
    let (s, _) = app
        .json(authed("GET", "/api/v1/agenda/free?tz=Mars/Base", &token))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}
