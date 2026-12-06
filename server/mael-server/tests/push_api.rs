mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use serde_json::{json, Value};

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

#[tokio::test]
async fn a_device_registers_and_unregisters_its_push_token() {
    let app = TestApp::new().await;
    let (_, t) = app.login("198.51.100.50").await;
    let tok = t["access_token"].as_str().unwrap().to_owned();

    let (s, v) = app
        .json(authed("GET", "/api/v1/push/status", &tok, None))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({"enabled": false, "registered": false}));

    let (s, _) = app
        .json(authed(
            "PUT",
            "/api/v1/push/token",
            &tok,
            Some(json!({"token": "fcm-1"})),
        ))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v) = app
        .json(authed("GET", "/api/v1/push/status", &tok, None))
        .await;
    assert_eq!(v["registered"], true);

    let user: String = mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    let tokens = mael_store::push::list_push_tokens(&mut conn, &user)
        .await
        .unwrap();
    assert_eq!(tokens, vec!["fcm-1".to_owned()]);
    drop(conn);

    let (s, _) = app
        .json(authed("DELETE", "/api/v1/push/token", &tok, None))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v) = app
        .json(authed("GET", "/api/v1/push/status", &tok, None))
        .await;
    assert_eq!(v["registered"], false);
}

#[tokio::test]
async fn an_empty_token_is_refused_and_anonymous_calls_too() {
    let app = TestApp::new().await;
    let (_, t) = app.login("198.51.100.51").await;
    let tok = t["access_token"].as_str().unwrap().to_owned();
    let (s, _) = app
        .json(authed(
            "PUT",
            "/api/v1/push/token",
            &tok,
            Some(json!({"token": " "})),
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let req = Request::builder()
        .method("PUT")
        .uri("/api/v1/push/token")
        .header("content-type", "application/json")
        .body(Body::from(json!({"token": "x"}).to_string()))
        .unwrap();
    let (s, _) = app.json(req).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
