//! The link address must never reach the logs. Its own test binary: tracing's per-call-site cache is
//! process-wide, so a log capture is only reliable when no other test runs beside it.
mod common;

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use common::TestApp;
use http_body_util::BodyExt;
use serde_json::{json, Value};

const MB: u64 = 1024 * 1024;

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.50").await;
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

fn raw_upload(uri: &str, token: &str, body: Vec<u8>) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/pdf")
        .body(Body::from(body))
        .unwrap()
}

fn public(token_path: &str, ip: &str, range: Option<&str>) -> Request<Body> {
    let mut b = Request::get(format!("/s/{token_path}")).header("x-forwarded-for", ip);
    if let Some(r) = range {
        b = b.header(header::RANGE, r);
    }
    b.body(Body::empty()).unwrap()
}

async fn share(
    app: &TestApp,
    t: &str,
    name: &str,
    data: &[u8],
    days: u32,
) -> (String, String, String) {
    let (s, up) = app
        .json(raw_upload(
            &format!("/api/v1/uploads?filename={name}"),
            t,
            data.to_vec(),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{up}");
    let (s, v) = app
        .json(authed(
            "POST",
            "/api/v1/shares",
            t,
            Some(json!({"upload_id": up["id"], "expires_in_days": days})),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let url = v["url"].as_str().unwrap();
    let token = url.strip_prefix("https://mail.example.test/s/").unwrap();
    assert_eq!(token.len(), 43, "256 bits in base64url");
    (
        v["id"].as_str().unwrap().to_owned(),
        token.to_owned(),
        up["id"].as_str().unwrap().to_owned(),
    )
}

async fn fetch(app: &TestApp, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let (s, res) = app.send(req).await;
    let h = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (s, h, body)
}

/// Captures what the request logging writes.
#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Capture {
    type Writer = Capture;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn the_token_never_reaches_the_logs() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let (_, tok, _) = share(&app, &t, "a.bin", b"secret", 1).await;
    let cap = Capture::default();
    let sub = tracing_subscriber::fmt()
        .with_writer(cap.clone())
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let guard = tracing::subscriber::set_default(sub);
    // Other tests in this process may have cached "nobody listens" for these call sites.
    tracing::callsite::rebuild_interest_cache();
    let (s, _, _) = fetch(&app, public(&tok, "203.0.113.40", None)).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = fetch(&app, public(&"B".repeat(43), "203.0.113.40", None)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    drop(guard);
    let log = String::from_utf8(cap.0.lock().unwrap().clone()).unwrap();
    assert!(
        log.contains("/s/[token]"),
        "the request was logged, without its secret:\n{log}"
    );
    assert!(!log.contains(&tok), "token in the log:\n{log}");
    assert!(!log.contains(&"B".repeat(43)), "guess in the log");
}
