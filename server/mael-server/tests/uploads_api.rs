mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use serde_json::{json, Value};

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.30").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

fn upload(uri: &str, token: &str, mime: &str, body: &[u8]) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", mime)
        .body(Body::from(body.to_vec()))
        .unwrap()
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

#[tokio::test]
async fn upload_and_fetch_back() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let (s, v) = app
        .json(upload(
            "/api/v1/uploads?filename=..%2Fsecret%20plan.pdf",
            &t,
            "application/pdf",
            b"%PDF-1.4",
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["filename"], "secret plan.pdf");
    assert_eq!(v["size"], 8);
    assert!(v["content_id"].is_null());
    let id = v["id"].as_str().unwrap();

    // Non-images are always served as downloads, never inline.
    let (st, res) = app
        .send(authed("GET", &format!("/api/v1/uploads/{id}"), &t, None))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res.headers()["content-disposition"], "attachment");
    assert_eq!(res.headers()["x-content-type-options"], "nosniff");
}

#[tokio::test]
async fn inline_images_need_an_image_type_and_a_sane_content_id() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let (s, v) = app
        .json(upload(
            "/api/v1/uploads?filename=a.png&cid=pic1%40mael",
            &t,
            "image/png",
            b"\x89PNG",
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["content_id"], "pic1@mael");
    let (s, _) = app
        .json(upload(
            "/api/v1/uploads?filename=a.pdf&cid=x",
            &t,
            "application/pdf",
            b"x",
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .json(upload(
            "/api/v1/uploads?filename=a.png&cid=a%20b",
            &t,
            "image/png",
            b"x",
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .json(upload(
            "/api/v1/uploads?filename=a.png",
            &t,
            "image/png",
            b"",
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "empty files are refused");
}

#[tokio::test]
async fn uploads_need_a_session() {
    let app = TestApp::new().await;
    let (s, _) = app
        .json(
            Request::builder()
                .method("POST")
                .uri("/api/v1/uploads?filename=a")
                .body(Body::from("x"))
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn account_test_reports_a_failed_login_without_saving_anything() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let body = json!({
        "provider": "imap", "name": "x", "email": "me@example.test",
        "imap": {
            "imap_host": "127.0.0.1", "imap_port": 1, "imap_security": "plain",
            "smtp_host": "127.0.0.1", "smtp_port": 1, "smtp_security": "plain",
            "username": "me", "password": "pw"
        }
    });
    let (s, v) = app
        .json(authed("POST", "/api/v1/accounts/test", &t, Some(body)))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], false);
    assert!(!v["detail"].as_str().unwrap().is_empty());
    assert!(!v.to_string().contains("pw\""));
    let (_, list) = app.json(authed("GET", "/api/v1/accounts", &t, None)).await;
    assert_eq!(list.as_array().unwrap().len(), 0);

    // OAuth providers cannot be tested this way.
    let (s, _) = app
        .json(authed(
            "POST",
            "/api/v1/accounts/test",
            &t,
            Some(json!({"provider": "gmail", "name": "g", "email": "g@example.test"})),
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}
