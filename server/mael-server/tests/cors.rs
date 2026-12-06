//! Cross-origin access for the Windows app's webview: off unless `MAEL_CORS_ORIGINS` names it.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;

const TAURI: &str = "http://tauri.localhost";

fn preflight(origin: &str) -> Request<Body> {
    Request::builder()
        .method("OPTIONS")
        .uri("/api/v1/threads")
        .header("origin", origin)
        .header("access-control-request-method", "GET")
        .header("access-control-request-headers", "authorization")
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn a_listed_origin_passes_the_preflight_before_authentication() {
    let app = TestApp::with_cors(vec![TAURI.into(), "tauri://localhost".into()]).await;
    let (status, res) = app.send(preflight(TAURI)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res.headers()["access-control-allow-origin"], TAURI);
    let headers = res.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .to_lowercase();
    assert!(headers.contains("authorization"));
    let (_, res) = app.send(preflight("tauri://localhost")).await;
    assert_eq!(
        res.headers()["access-control-allow-origin"],
        "tauri://localhost"
    );
}

#[tokio::test]
async fn real_responses_carry_the_allow_origin_header_too() {
    let app = TestApp::with_cors(vec![TAURI.into()]).await;
    let req = Request::get("/api/v1/health")
        .header("origin", TAURI)
        .body(Body::empty())
        .unwrap();
    let (_, res) = app.send(req).await;
    assert_eq!(res.headers()["access-control-allow-origin"], TAURI);
}

#[tokio::test]
async fn other_origins_get_no_cors_headers() {
    let app = TestApp::with_cors(vec![TAURI.into()]).await;
    let (_, res) = app.send(preflight("https://evil.example")).await;
    assert!(!res.headers().contains_key("access-control-allow-origin"));
}

#[tokio::test]
async fn by_default_cors_is_off() {
    let app = TestApp::new().await;
    let (_, res) = app.send(preflight(TAURI)).await;
    assert!(!res.headers().contains_key("access-control-allow-origin"));
}
