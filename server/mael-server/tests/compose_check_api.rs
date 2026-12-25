mod common;

use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, upsert_identity, AccountRecord};
use serde_json::{json, Value};

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.40").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(match body {
            Some(v) => Body::from(v.to_string()),
            None => Body::empty(),
        })
        .unwrap()
}

async fn user_id(app: &TestApp) -> String {
    mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap()
}

async fn seed_account(app: &TestApp, user: &str, id: &str, email: &str) {
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    upsert_account(
        &mut conn,
        &AccountRecord {
            id: id.into(),
            user_id: user.into(),
            name: email.into(),
            email: email.into(),
            provider: Provider::Imap,
            color: 1,
            config: json!({}),
            status: AccountStatus::Ok,
            status_detail: None,
            created_at: 1,
            position: 0,
        },
    )
    .await
    .unwrap();
    upsert_identity(
        &mut conn,
        user,
        &mael_proto::Identity {
            id: mael_proto::IdentityId::new(format!("{id}-main")),
            account_id: mael_proto::AccountId::new(id),
            name: "Me".into(),
            email: email.into(),
            is_default: true,
            kind: Default::default(),
            signature_new: None,
            signature_reply: None,
            hidden: false,
        },
    )
    .await
    .unwrap();
}

const NOW: i64 = 1_733_220_000_000;

async fn add(
    app: &TestApp,
    user: &str,
    id: &str,
    thread: &str,
    from: &str,
    to: &[&str],
    date: i64,
) {
    let addrs = |l: &[&str]| {
        json!(l
            .iter()
            .map(|e| json!({"name": null, "email": e}))
            .collect::<Vec<_>>())
        .to_string()
    };
    mael_store::sqlx::query(
        "INSERT INTO message (id, user_id, account_id, thread_id, from_addrs, to_addrs, date, subject)
         VALUES (?1, ?2, 'a1', ?3, ?4, ?5, ?6, 'Hi')",
    )
    .bind(id)
    .bind(user)
    .bind(thread)
    .bind(addrs(&[from]))
    .bind(addrs(to))
    .bind(date)
    .execute(app.state.store.pool())
    .await
    .unwrap();
}

async fn rebuild(app: &TestApp, user: &str) {
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    mael_store::contacts::rebuild(&mut conn, user, NOW)
        .await
        .unwrap();
}

async fn setup() -> (TestApp, String, String) {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed_account(&app, &user, "a1", "me@example.com").await;
    seed_account(&app, &user, "a2", "me@work.example").await;
    // Personal address: Ann, John, a gmail friend. Work address: Carl and his colleague.
    for i in 0..3 {
        add(
            &app,
            &user,
            &format!("s{i}"),
            &format!("ts{i}"),
            "me@example.com",
            &["ann@x.test", "john@x.test"],
            NOW - i,
        )
        .await;
    }
    add(
        &app,
        &user,
        "g1",
        "tg1",
        "me@example.com",
        &["bob@gmail.com"],
        NOW - 10,
    )
    .await;
    add(
        &app,
        &user,
        "w1",
        "tw1",
        "me@work.example",
        &["carl@corp.test"],
        NOW - 20,
    )
    .await;
    // Mail received in a thread with Ann only.
    add(
        &app,
        &user,
        "r1",
        "tr1",
        "ann@x.test",
        &["me@work.example"],
        NOW - 30,
    )
    .await;
    // A message from a stranger to the personal address.
    add(
        &app,
        &user,
        "r2",
        "tr2",
        "eve@elsewhere.test",
        &["me@example.com"],
        NOW - 40,
    )
    .await;
    rebuild(&app, &user).await;
    (app, t, user)
}

async fn check(app: &TestApp, t: &str, body: Value) -> Vec<Value> {
    let (s, v) = app
        .json(authed("POST", "/api/v1/compose/check", t, Some(body)))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["warnings"].as_array().unwrap().clone()
}

fn kinds(w: &[Value]) -> Vec<&str> {
    w.iter().map(|x| x["kind"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn new_mail_from_an_address_the_recipient_has_never_heard_from_warns() {
    let (app, t, _) = setup().await;
    let w = check(
        &app,
        &t,
        json!({"identity_id": "a2-main", "kind": "new", "to": ["ann@x.test"]}),
    )
    .await;
    assert_eq!(kinds(&w), ["account_usual_other"]);
    assert_eq!(w[0]["other"], "me@example.com");
    assert_eq!(w[0]["recipient"], "ann@x.test");
    // Negative: the usual address, and a recipient with no history.
    let w = check(
        &app,
        &t,
        json!({"identity_id": "a1-main", "kind": "new", "to": ["ann@x.test"]}),
    )
    .await;
    assert!(w.is_empty(), "{w:?}");
    let w = check(
        &app,
        &t,
        json!({"identity_id": "a2-main", "kind": "new", "to": ["nobody@new.test"]}),
    )
    .await;
    assert!(!kinds(&w).contains(&"account_usual_other"));
}

#[tokio::test]
async fn the_company_domain_stands_in_for_a_new_colleague_but_webmail_does_not() {
    let (app, t, _) = setup().await;
    let w = check(&app, &t, json!({"identity_id": "a1-main", "kind": "new", "to": ["dave@corp.test"], "check_recipients": false})).await;
    assert_eq!(kinds(&w), ["account_usual_other"]);
    assert_eq!(w[0]["other"], "me@work.example");
    let w = check(&app, &t, json!({"identity_id": "a2-main", "kind": "new", "to": ["zed@gmail.com"], "check_recipients": false})).await;
    assert!(w.is_empty(), "{w:?}");
}

#[tokio::test]
async fn replying_from_an_address_the_original_was_not_sent_to_warns() {
    let (app, t, _) = setup().await;
    let w = check(
        &app,
        &t,
        json!({"identity_id": "a1-main", "kind": "reply", "source": "r1", "to": ["ann@x.test"]}),
    )
    .await;
    assert_eq!(kinds(&w), ["account_not_addressed"]);
    assert_eq!(w[0]["other"], "me@work.example");
    let w = check(
        &app,
        &t,
        json!({"identity_id": "a2-main", "kind": "reply", "source": "r1", "to": ["ann@x.test"]}),
    )
    .await;
    assert!(w.is_empty(), "{w:?}");
    let w = check(&app, &t, json!({"identity_id": "a1-main", "kind": "forward", "source": "r1", "to": ["bob@gmail.com"], "check_recipients": false})).await;
    assert_eq!(kinds(&w), ["account_not_addressed"]);
}

#[tokio::test]
async fn a_new_address_close_to_a_known_one_is_a_typo_unless_trusted() {
    let (app, t, _) = setup().await;
    let body = json!({"identity_id": "a1-main", "kind": "new", "to": ["jhon@x.test"], "check_account": false});
    let w = check(&app, &t, body.clone()).await;
    assert_eq!(kinds(&w), ["recipient_typo"]);
    assert_eq!(w[0]["other"], "john@x.test");
    let w = check(&app, &t, json!({"identity_id": "a1-main", "kind": "new", "to": ["bob@gmial.com"], "check_account": false})).await;
    assert_eq!(kinds(&w), ["recipient_typo"], "domain typo");
    // Negative: known, and far from everything.
    for ok in ["john@x.test", "zzzzzzzz@qqqq.example"] {
        let w = check(
            &app,
            &t,
            json!({"identity_id": "a1-main", "kind": "new", "to": [ok], "check_account": false}),
        )
        .await;
        assert!(w.is_empty(), "{ok}: {w:?}");
    }
    let (s, _) = app
        .json(authed(
            "POST",
            "/api/v1/compose/trust",
            &t,
            Some(json!({"email": "JHON@x.test"})),
        ))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(check(&app, &t, body).await.is_empty());
    let (s, _) = app
        .json(authed(
            "POST",
            "/api/v1/compose/trust",
            &t,
            Some(json!({"email": "nope"})),
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_reply_that_reaches_a_new_domain_warns() {
    let (app, t, _) = setup().await;
    let w = check(&app, &t, json!({"identity_id": "a2-main", "kind": "reply", "source": "r1", "to": ["ann@x.test", "rival@other.test"], "check_account": false})).await;
    let found: Vec<_> = w
        .iter()
        .filter(|x| x["kind"] == "recipient_new_domain")
        .collect();
    assert_eq!(found.len(), 1, "{w:?}");
    assert_eq!(found[0]["recipient"], "rival@other.test");
    assert_eq!(found[0]["other"], "x.test");
    // Negative: same domain; and a new mail is not a reply.
    let w = check(&app, &t, json!({"identity_id": "a2-main", "kind": "reply", "source": "r1", "to": ["ann@x.test", "john@x.test"], "check_account": false})).await;
    assert!(w.is_empty(), "{w:?}");
    let w = check(&app, &t, json!({"identity_id": "a2-main", "kind": "new", "to": ["rival@other.test"], "check_account": false})).await;
    assert!(!kinds(&w).contains(&"recipient_new_domain"));
}

#[tokio::test]
async fn reply_all_to_a_crowd_warns_above_ten_people() {
    let (app, t, _) = setup().await;
    let many: Vec<String> = (0..11).map(|i| format!("p{i}@x.test")).collect();
    let w = check(&app, &t, json!({"identity_id": "a2-main", "kind": "reply", "source": "r1", "to": many, "check_account": false})).await;
    let crowd: Vec<_> = w
        .iter()
        .filter(|x| x["kind"] == "recipient_reply_all")
        .collect();
    assert_eq!(crowd.len(), 1, "{w:?}");
    assert_eq!(crowd[0]["count"], 11);
    let ten: Vec<String> = (0..10).map(|i| format!("p{i}@x.test")).collect();
    let w = check(&app, &t, json!({"identity_id": "a2-main", "kind": "reply", "source": "r1", "to": ten, "check_account": false})).await;
    assert!(!kinds(&w).contains(&"recipient_reply_all"));
}

#[tokio::test]
async fn several_findings_come_back_together_and_the_toggles_silence_them() {
    let (app, t, _) = setup().await;
    let body =
        json!({"identity_id": "a2-main", "kind": "new", "to": ["ann@x.test", "jhon@x.test"]});
    let mut got = kinds(&check(&app, &t, body.clone()).await)
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    got.sort();
    assert_eq!(got, ["account_usual_other", "recipient_typo"]);
    let mut off = body.clone();
    off["check_account"] = json!(false);
    assert_eq!(kinds(&check(&app, &t, off).await), ["recipient_typo"]);
    let mut off = body;
    off["check_recipients"] = json!(false);
    assert_eq!(kinds(&check(&app, &t, off).await), ["account_usual_other"]);
}

#[tokio::test]
async fn other_peoples_data_and_bad_ids_give_nothing() {
    let (app, t, _) = setup().await;
    let w = check(
        &app,
        &t,
        json!({"identity_id": "nope", "kind": "new", "to": ["ann@x.test"]}),
    )
    .await;
    assert!(w.is_empty());
    let w = check(&app, &t, json!({"identity_id": "a1-main", "kind": "reply", "source": "missing", "to": ["ann@x.test"]})).await;
    assert!(w.is_empty(), "{w:?}");
    let (s, _) = app
        .json(
            Request::builder()
                .method("POST")
                .uri("/api/v1/compose/check")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rebuilding_contacts_and_the_migration_backfill_agree_on_who_was_written_to_from_where() {
    let (app, _, user) = setup().await;
    let n: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM recipient_identity WHERE user_id = ?1",
    )
    .bind(&user)
    .fetch_one(app.state.store.pool())
    .await
    .unwrap();
    // ann + john + bob via the personal address, carl via work.
    assert_eq!(n, 4);
    // The one-off fill in migration 0020, run again on the same mail, gives the same rows.
    let sql = include_str!("../../crates/store/migrations/0020_compose_check.sql");
    let fill = &sql[sql.find("INSERT INTO recipient_identity").unwrap()..];
    mael_store::sqlx::query("DELETE FROM recipient_identity")
        .execute(app.state.store.pool())
        .await
        .unwrap();
    mael_store::sqlx::query(fill)
        .execute(app.state.store.pool())
        .await
        .unwrap();
    let rows: Vec<(String, String, i64)> = mael_store::sqlx::query_as(
        "SELECT recipient, identity_email, sent_count FROM recipient_identity ORDER BY recipient",
    )
    .fetch_all(app.state.store.pool())
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            ("ann@x.test".into(), "me@example.com".into(), 3),
            ("bob@gmail.com".into(), "me@example.com".into(), 1),
            ("carl@corp.test".into(), "me@work.example".into(), 1),
            ("john@x.test".into(), "me@example.com".into(), 3),
        ]
    );
}

/// The checks read small tables, so a big mailbox does not slow them. Measured on CI-class
/// hardware in a debug build; the limit is the issue's 150 ms.
#[tokio::test]
async fn answers_within_150_ms_with_100k_messages() {
    let (app, t, user) = setup().await;
    let mut tx = app.state.store.begin().await.unwrap();
    for i in 0..100_000i64 {
        mael_store::sqlx::query(
            "INSERT INTO message (id, user_id, account_id, thread_id, from_addrs, to_addrs, date, subject)
             VALUES (?1, ?2, 'a1', ?3, ?4, ?5, ?6, 'Hi')",
        )
        .bind(format!("bulk{i}"))
        .bind(&user)
        .bind(format!("tb{i}"))
        .bind(json!([{"name": null, "email": format!("sender{}@bulk{}.test", i % 3000, i % 50)}]).to_string())
        .bind(json!([{"name": null, "email": "me@example.com"}]).to_string())
        .bind(NOW - i)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    rebuild(&app, &user).await;
    let body = json!({"identity_id": "a2-main", "kind": "new", "to": ["ann@x.test", "jhon@x.test", "sender5@bulk6.test"]});
    check(&app, &t, body.clone()).await; // warm
    let start = Instant::now();
    let w = check(&app, &t, body).await;
    let took = start.elapsed();
    eprintln!("compose check with 100k messages and ~3000 contacts: {took:?}");
    assert!(!w.is_empty());
    assert!(took.as_millis() < 150, "took {took:?}");
}
