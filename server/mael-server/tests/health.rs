mod common;

use axum::http::StatusCode;
use common::{get, TestApp};

#[tokio::test]
async fn health_returns_ok_json_with_request_id() {
    let app = TestApp::new().await;
    let (status, res) = app.send(get("/api/v1/health", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(res.headers().contains_key("x-request-id"));
    let (_, json) = app.json(get("/api/v1/health", None)).await;
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], mael_server::VERSION);
}

#[tokio::test]
async fn unknown_route_is_404() {
    let app = TestApp::new().await;
    let (status, _) = app.send(get("/api/v1/nope", None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn caller_request_id_is_echoed() {
    let app = TestApp::new().await;
    let req = axum::http::Request::get("/api/v1/health")
        .header("x-request-id", "abc-123")
        .body(axum::body::Body::empty())
        .unwrap();
    let (_, res) = app.send(req).await;
    assert_eq!(res.headers()["x-request-id"], "abc-123");
}
