//! Calendar sync with the fake provider: reads the window, replaces on each pass, notes
//! refusals as "needs reconnect" and keeps old events when the provider is only unreachable.

use mael_proto::{CalendarState, EventResponse};
use mael_store::calendar::{events_between, get_state};
use mael_store::Store;
use mael_sync::adapter::{ProviderError, RemoteCalendar, RemoteEvent};
use mael_sync::calendar::{counter_key, refresh_calendar};
use mael_sync::fake::FakeServer;

const HOUR: i64 = 3_600_000;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn cal() -> RemoteCalendar {
    RemoteCalendar {
        remote_id: "primary".into(),
        name: "Calendar".into(),
        is_primary: true,
        time_zone: None,
    }
}

fn ev(id: &str, start: i64, hours: i64, response: EventResponse, status: &str) -> RemoteEvent {
    RemoteEvent {
        id: id.into(),
        series_id: None,
        etag: Some("e".into()),
        title: id.into(),
        start_ms: start,
        end_ms: start + hours * HOUR,
        tz: None,
        all_day: false,
        location: None,
        status: status.into(),
        response,
        busy: true,
        web_link: None,
        attendee_count: 0,
    }
}

async fn setup() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    sqlx_account(&store).await;
    (dir, store)
}

async fn sqlx_account(store: &Store) {
    use mael_proto::{AccountStatus, Provider};
    use mael_store::accounts::{upsert_account, AccountRecord};
    upsert_account(
        &mut store.pool().acquire().await.unwrap(),
        &AccountRecord {
            id: "a1".into(),
            user_id: "u1".into(),
            name: "Me".into(),
            email: "me@example.com".into(),
            provider: Provider::Gmail,
            color: 3,
            config: serde_json::json!({}),
            status: AccountStatus::Ok,
            status_detail: None,
            created_at: 1,
            position: 0,
        },
    )
    .await
    .unwrap();
}

async fn pass(store: &Store, server: &FakeServer) {
    let mut a = server.adapter();
    // Force a read on every call: the counter is what throttles passes.
    mael_store::sqlx::query("DELETE FROM counter WHERE name = ?1")
        .bind(counter_key("a1"))
        .execute(store.pool())
        .await
        .unwrap();
    use mael_sync::adapter::ProviderAdapter;
    a.connect().await.unwrap();
    refresh_calendar(&mut a, store, "u1", "a1").await;
}

async fn agenda(store: &Store) -> Vec<String> {
    let now = now_ms();
    events_between(
        &mut store.pool().acquire().await.unwrap(),
        "u1",
        now - 30 * HOUR * 24,
        now + 70 * 24 * HOUR,
    )
    .await
    .unwrap()
    .into_iter()
    .map(|e| e.title)
    .collect()
}

#[tokio::test]
async fn reads_events_hides_cancelled_and_declined_and_replaces_on_each_pass() {
    let (_d, store) = setup().await;
    let server = FakeServer::new();
    let t = now_ms() + 2 * HOUR;
    server.set_calendar(Some(Ok(vec![(
        cal(),
        vec![
            ev("kept", t, 1, EventResponse::Accepted, "confirmed"),
            ev("declined", t, 1, EventResponse::Declined, "confirmed"),
            ev("cancelled", t, 1, EventResponse::None, "cancelled"),
            ev(
                "far",
                now_ms() + 90 * 24 * HOUR,
                1,
                EventResponse::None,
                "confirmed",
            ),
        ],
    )])));
    pass(&store, &server).await;
    assert_eq!(agenda(&store).await, ["kept"]);
    let st = get_state(&mut store.pool().acquire().await.unwrap(), "a1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(st.state, Some(CalendarState::Enabled));
    assert!(st.synced_at.is_some());

    // The event moved: the old copy is gone after the next pass.
    server.set_calendar(Some(Ok(vec![(
        cal(),
        vec![ev(
            "moved",
            t + HOUR,
            1,
            EventResponse::Tentative,
            "confirmed",
        )],
    )])));
    pass(&store, &server).await;
    assert_eq!(agenda(&store).await, ["moved"]);
}

#[tokio::test]
async fn a_pass_inside_the_ttl_reads_nothing() {
    let (_d, store) = setup().await;
    let server = FakeServer::new();
    let t = now_ms() + HOUR;
    server.set_calendar(Some(Ok(vec![(
        cal(),
        vec![ev("a", t, 1, EventResponse::None, "confirmed")],
    )])));
    pass(&store, &server).await;
    server.set_calendar(Some(Ok(vec![(cal(), vec![])])));
    let mut a = server.adapter();
    use mael_sync::adapter::ProviderAdapter;
    a.connect().await.unwrap();
    refresh_calendar(&mut a, &store, "u1", "a1").await;
    assert_eq!(agenda(&store).await, ["a"]);
}

#[tokio::test]
async fn refused_access_needs_a_reconnect_and_is_not_retried() {
    let (_d, store) = setup().await;
    let server = FakeServer::new();
    server.set_calendar(Some(Err(ProviderError::Rejected(
        "403: insufficient scope".into(),
    ))));
    pass(&store, &server).await;
    let st = get_state(&mut store.pool().acquire().await.unwrap(), "a1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(st.state, Some(CalendarState::NeedsReconnect));
    // Even if access appears, the account waits for a reconnect (which resets the state).
    server.set_calendar(Some(Ok(vec![(
        cal(),
        vec![ev(
            "x",
            now_ms() + HOUR,
            1,
            EventResponse::None,
            "confirmed",
        )],
    )])));
    pass(&store, &server).await;
    assert!(agenda(&store).await.is_empty());
    mael_store::calendar::reset_state(&mut store.pool().acquire().await.unwrap(), "a1")
        .await
        .unwrap();
    pass(&store, &server).await;
    assert_eq!(agenda(&store).await, ["x"]);
}

#[tokio::test]
async fn an_unreachable_provider_keeps_the_old_events() {
    let (_d, store) = setup().await;
    let server = FakeServer::new();
    server.set_calendar(Some(Ok(vec![(
        cal(),
        vec![ev(
            "a",
            now_ms() + HOUR,
            1,
            EventResponse::None,
            "confirmed",
        )],
    )])));
    pass(&store, &server).await;
    server.set_calendar(Some(Err(ProviderError::Offline("down".into()))));
    pass(&store, &server).await;
    assert_eq!(agenda(&store).await, ["a"]);
    let st = get_state(&mut store.pool().acquire().await.unwrap(), "a1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(st.state, Some(CalendarState::Enabled));
    assert!(st.error.is_some());
}

#[tokio::test]
async fn a_provider_without_calendar_is_skipped() {
    let (_d, store) = setup().await;
    let server = FakeServer::new();
    pass(&store, &server).await;
    assert!(get_state(&mut store.pool().acquire().await.unwrap(), "a1")
        .await
        .unwrap()
        .is_none());
}
