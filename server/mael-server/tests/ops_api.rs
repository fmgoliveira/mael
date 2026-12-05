mod common;

use axum::http::StatusCode;
use common::{get, post_json, TestApp};
use serde_json::json;

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.30").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

fn authed_post(token: &str, body: serde_json::Value) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::post("/api/v1/ops")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn requires_authentication() {
    let app = TestApp::new().await;
    let (s, _) = app
        .json(post_json("/api/v1/ops", json!({"ops": []}), None))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn validates_the_batch() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let (s, e) = app.json(authed_post(&t, json!({"ops": []}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let many: Vec<_> = (0..201)
        .map(|i| json!({"id": format!("o{i}"), "op": "pin", "thread_ids": ["x"], "pinned": true}))
        .collect();
    let (s, _) = app.json(authed_post(&t, json!({"ops": many}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .json(authed_post(
            &t,
            json!({"ops": [{"id": "", "op": "pin", "thread_ids": [], "pinned": true}]}),
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Unknown op kinds are rejected by the typed body.
    let (s, _) = app
        .json(authed_post(
            &t,
            json!({"ops": [{"id": "a", "op": "launch_rocket"}]}),
        ))
        .await;
    assert!(
        s == StatusCode::UNPROCESSABLE_ENTITY || s == StatusCode::BAD_REQUEST,
        "{s}"
    );
}

#[tokio::test]
async fn returns_one_result_per_op_and_replays_idempotently() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let body = json!({"ops": [
        {"id": "a", "op": "pin", "thread_ids": ["missing"], "pinned": true},
        {"id": "b", "op": "snooze", "thread_ids": [], "until": 1},
    ]});
    let (s, r) = app.json(authed_post(&t, body.clone())).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["id"], "a");
    assert_eq!(results[0]["status"], "failed");
    assert!(results[0]["reason"].as_str().unwrap().contains("not found"));
    assert_eq!(results[1]["status"], "failed");

    // Same ids again: same outcomes, served from the log.
    let (_, again) = app.json(authed_post(&t, body)).await;
    assert_eq!(again, r);
    let n: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM op_log")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    assert_eq!(n, 2);
    let _ = get;
}
