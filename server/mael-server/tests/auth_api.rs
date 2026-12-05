mod common;

use axum::http::StatusCode;
use common::{get, post_json, TestApp, PASSWORD};
use serde_json::json;

#[tokio::test]
async fn protected_routes_require_a_valid_bearer_token() {
    let app = TestApp::new().await;
    let (s, body) = app.json(get("/api/v1/auth/devices", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "unauthorized");
    let (s, _) = app.json(get("/api/v1/auth/devices", Some("bogus"))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn full_session_flow_over_http() {
    let app = TestApp::new().await;
    let (s, tokens) = app.login("198.51.100.10").await;
    assert_eq!(s, StatusCode::OK, "{tokens}");
    let access = tokens["access_token"].as_str().unwrap();
    let refresh = tokens["refresh_token"].as_str().unwrap();

    let (s, devices) = app.json(get("/api/v1/auth/devices", Some(access))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(devices.as_array().unwrap().len(), 1);
    assert_eq!(devices[0]["current"], true);
    assert_eq!(devices[0]["platform"], "web");

    let (s, next) = app
        .json(post_json(
            "/api/v1/auth/refresh",
            json!({"refresh_token": refresh}),
            Some("198.51.100.10"),
        ))
        .await;
    assert_eq!(s, StatusCode::OK);
    let access2 = next["access_token"].as_str().unwrap();

    // Old access token no longer works, new one does.
    assert_eq!(
        app.json(get("/api/v1/auth/devices", Some(access))).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.json(get("/api/v1/auth/devices", Some(access2))).await.0,
        StatusCode::OK
    );

    // Logout kills the session.
    let req = axum::http::Request::post("/api/v1/auth/logout")
        .header("authorization", format!("Bearer {access2}"))
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(app.send(req).await.0, StatusCode::NO_CONTENT);
    assert_eq!(
        app.json(get("/api/v1/auth/devices", Some(access2))).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn wrong_credentials_give_one_generic_401() {
    let app = TestApp::new().await;
    let (s, body) = app
        .json(post_json(
            "/api/v1/auth/login",
            json!({"email":"me@example.com","password":PASSWORD,"totp":"000000","device_name":"x","platform":"web"}),
            Some("198.51.100.11"),
        ))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "invalid_credentials");
}

#[tokio::test]
async fn rate_limit_returns_429_with_retry_after_using_forwarded_ip() {
    let app = TestApp::new().await;
    for _ in 0..5 {
        let (s, _) = app
            .json(post_json(
                "/api/v1/auth/login",
                json!({"email":"me@example.com","password":"nope nope nope","totp":"000000","device_name":"x","platform":"web"}),
                Some("198.51.100.12"),
            ))
            .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
    let req = post_json(
        "/api/v1/auth/login",
        json!({"email":"me@example.com","password":PASSWORD,"totp":app.code(),"device_name":"x","platform":"web"}),
        Some("198.51.100.12"),
    );
    let (s, res) = app.send(req).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert!(res.headers().contains_key("retry-after"));
    // Another client address is unaffected.
    assert_eq!(app.login("198.51.100.13").await.0, StatusCode::OK);
}

#[tokio::test]
async fn revoked_device_is_locked_out_at_once() {
    let app = TestApp::new().await;
    let (_, a) = app.login("198.51.100.20").await;
    // Second device needs a fresh TOTP step.
    let (_, ctx_devices) = app
        .json(get(
            "/api/v1/auth/devices",
            Some(a["access_token"].as_str().unwrap()),
        ))
        .await;
    let a_device = ctx_devices[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(a["device_id"], a_device.as_str());

    let req = axum::http::Request::delete(format!("/api/v1/auth/devices/{a_device}"))
        .header(
            "authorization",
            format!("Bearer {}", a["access_token"].as_str().unwrap()),
        )
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(app.send(req).await.0, StatusCode::NO_CONTENT);
    let started = std::time::Instant::now();
    assert_eq!(
        app.json(get(
            "/api/v1/auth/devices",
            Some(a["access_token"].as_str().unwrap())
        ))
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert!(started.elapsed().as_millis() < 1000);
}
