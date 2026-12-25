mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::health::{record_push_event, record_sync_event, PushOutcome, RETENTION_MS};
use mael_store::jobs::{put_job, retry_job};
use mael_store::push::set_push_token;
use serde_json::json;

fn get(uri: &str, token: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

#[tokio::test]
async fn status_needs_a_token_and_health_stays_public() {
    let app = TestApp::new().await;
    let (s, _) = app
        .json(
            Request::builder()
                .uri("/api/v1/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, v) = app
        .json(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["status"], "ok");
    assert_eq!(v.as_object().unwrap().len(), 2);
}

#[tokio::test]
async fn status_reports_failures_and_never_leaks_secrets() {
    let app = TestApp::new().await;
    let (_, t) = app.login("198.51.100.60").await;
    let tok = t["access_token"].as_str().unwrap().to_owned();
    let ctx = app.state.auth.authenticate(&tok).await.unwrap();

    // A healthy-looking server first.
    let (s, v) = app.json(get("/api/v1/status", &tok)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["attention"]["level"], "ok");
    assert_eq!(v["push"]["fcm_configured"], false);
    assert!(v["server"]["db_bytes"].as_u64().unwrap() > 0);

    let mut c = app.state.store.pool().acquire().await.unwrap();
    upsert_account(
        &mut c,
        &AccountRecord {
            id: "acc1".into(),
            user_id: ctx.user_id.clone(),
            name: "Work".into(),
            email: "me@work.example".into(),
            provider: Provider::Gmail,
            color: 1,
            config: json!({}),
            status: AccountStatus::AuthError,
            status_detail: Some("Google rejected the token".into()),
            created_at: 1,
            position: 0,
        },
    )
    .await
    .unwrap();
    let n = now();
    record_sync_event(&mut c, "acc1", "rate_limited", &"x".repeat(500), n)
        .await
        .unwrap();
    put_job(&mut c, &ctx.user_id, "reminder", "k1", n - 120_000, "{}", n)
        .await
        .unwrap();
    let id: String = mael_store::sqlx::query_scalar("SELECT id FROM job")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    retry_job(&mut c, &id, n - 60_000, "boom").await.unwrap();
    set_push_token(&mut c, &ctx.user_id, &ctx.device_id, "SECRET-FCM-TOKEN", n)
        .await
        .unwrap();
    record_push_event(
        &mut c,
        Some(&ctx.device_id),
        PushOutcome::Failed,
        "FCM answered 500",
        n,
    )
    .await
    .unwrap();
    record_push_event(&mut c, None, PushOutcome::Skipped, "muted", n)
        .await
        .unwrap();
    drop(c);

    let (s, v) = app.json(get("/api/v1/status", &tok)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["attention"]["level"], "error");
    let codes: Vec<&str> = v["attention"]["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        ["auth_error", "quota", "jobs_failing", "push_failing"]
    );
    let a = &v["accounts"][0];
    assert_eq!(a["status"], "auth_error");
    assert_eq!(a["quota_events_24h"], 1);
    assert_eq!(
        a["recent_quota_events"][0]["detail"]
            .as_str()
            .unwrap()
            .len(),
        200
    );
    assert_eq!(v["jobs"]["by_kind"][0]["retrying"], 1);
    assert_eq!(v["jobs"]["recent_failures"][0]["error"], "boom");
    assert!(v["jobs"]["oldest_due_age_seconds"].as_u64().unwrap() >= 59);
    assert_eq!(
        v["push"]["devices"][0]["last_failure_reason"],
        "FCM answered 500"
    );
    assert_eq!(v["push"]["skipped_24h"][0]["reason"], "muted");

    // No secret, token or password anywhere in the answer.
    let text = v.to_string();
    for needle in [
        "SECRET-FCM-TOKEN",
        "password",
        "refresh_token",
        "access_token",
    ] {
        assert!(!text.contains(needle), "`{needle}` leaked into /status");
    }
}

#[tokio::test]
async fn old_events_are_pruned_when_new_ones_are_recorded() {
    let app = TestApp::new().await;
    let mut c = app.state.store.pool().acquire().await.unwrap();
    let n = now();
    record_sync_event(&mut c, "a", "rate_limited", "old", n - RETENTION_MS - 1000)
        .await
        .unwrap();
    record_push_event(
        &mut c,
        None,
        PushOutcome::Skipped,
        "old",
        n - RETENTION_MS - 1000,
    )
    .await
    .unwrap();
    record_sync_event(&mut c, "a", "rate_limited", "new", n)
        .await
        .unwrap();
    record_push_event(&mut c, None, PushOutcome::Skipped, "new", n)
        .await
        .unwrap();
    for sql in [
        "SELECT COUNT(*) FROM sync_event",
        "SELECT COUNT(*) FROM push_event",
    ] {
        let k: i64 = mael_store::sqlx::query_scalar(sql)
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(k, 1, "{sql}");
    }
}

#[tokio::test]
#[ignore = "timing probe: cargo test --test status_api -- --ignored --nocapture"]
async fn status_is_fast_on_a_100k_message_database() {
    let app = TestApp::new().await;
    let (_, t) = app.login("198.51.100.61").await;
    let tok = t["access_token"].as_str().unwrap().to_owned();
    let ctx = app.state.auth.authenticate(&tok).await.unwrap();
    let mut c = app.state.store.pool().acquire().await.unwrap();
    upsert_account(
        &mut c,
        &AccountRecord {
            id: "acc1".into(),
            user_id: ctx.user_id.clone(),
            name: "Work".into(),
            email: "me@work.example".into(),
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
    mael_store::sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000)
         INSERT INTO message (id, user_id, account_id, thread_id, date)
         SELECT 'm' || i, ?1, 'acc1', 't' || i, i * 1000 FROM n",
    )
    .bind(&ctx.user_id)
    .execute(&mut *c)
    .await
    .unwrap();
    drop(c);
    app.json(get("/api/v1/status", &tok)).await; // warms the blob-size cache
    let t0 = std::time::Instant::now();
    let (s, v) = app.json(get("/api/v1/status", &tok)).await;
    println!("status took {:?}", t0.elapsed());
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["server"]["message_count"], 100_000);
}
