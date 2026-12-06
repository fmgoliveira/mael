mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use mael_core::oauth::{ClientCredentials, Endpoints, OAuthClient};
use serde_json::{json, Value};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PUBLIC: &str = "https://mail.example.test";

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

struct Hang;

#[async_trait::async_trait]
impl mael_sync::supervisor::AdapterFactory for Hang {
    async fn create(
        &self,
        _a: &mael_store::accounts::AccountRecord,
        _s: &std::collections::HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn mael_sync::adapter::ProviderAdapter>, mael_sync::adapter::ProviderError>
    {
        // Never finishes: the account stays "syncing", which is what the tests look at.
        std::future::pending().await
    }
}

async fn app_with_oauth(mock: &MockServer, configured: bool) -> (TestApp, String) {
    let mut app = TestApp::new().await;
    let mut ep = Endpoints::production("common");
    ep.google_token = format!("{}/token", mock.uri());
    ep.google_userinfo = format!("{}/userinfo", mock.uri());
    let creds = configured.then(|| ClientCredentials {
        client_id: "gid".into(),
        client_secret: "gsecret".into(),
    });
    let mut state = app.state.clone();
    state.oauth = OAuthClient::new(mael_core::tls::test_http_client(), creds, None, ep);
    // Accounts started by the callback must not reach the real providers from a test.
    let factory: std::sync::Arc<dyn mael_sync::supervisor::AdapterFactory> =
        std::sync::Arc::new(Hang);
    state.supervisor = mael_sync::supervisor::Supervisor::new(
        state.store.clone(),
        state.blobs.clone(),
        state.key.clone(),
        factory,
        mael_sync::supervisor::SupervisorConfig::default(),
    );
    state.public_url = Some(PUBLIC.into());
    app.router = mael_server::api::router(state.clone());
    app.state = state;
    let (s, t) = app.login("198.51.100.40").await;
    assert_eq!(s, StatusCode::OK);
    let token = t["access_token"].as_str().unwrap().to_owned();
    (app, token)
}

async fn start(app: &TestApp, token: &str, body: Option<Value>) -> (StatusCode, Value) {
    app.json(authed("POST", "/api/v1/oauth/google/start", token, body))
        .await
}

fn state_of(url: &str) -> String {
    reqwest_free_query(url, "state")
}

fn reqwest_free_query(url: &str, key: &str) -> String {
    let q = url.split_once('?').unwrap().1;
    q.split('&')
        .find_map(|kv| kv.strip_prefix(&format!("{key}=")))
        .unwrap()
        .to_owned()
}

async fn callback(app: &TestApp, query: &str) -> (StatusCode, String) {
    let (s, res) = app
        .send(
            Request::builder()
                .uri(format!("/api/v1/oauth/google/callback?{query}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    let loc = res
        .headers()
        .get("location")
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    (s, loc)
}

async fn mock_google(mock: &MockServer, email: &str, refresh: Option<&str>) {
    let mut tok = json!({"access_token": "at", "expires_in": 3600});
    if let Some(r) = refresh {
        tok["refresh_token"] = json!(r);
    }
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("code_verifier="))
        .respond_with(ResponseTemplate::new(200).set_body_json(tok))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/userinfo"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"email": email, "name": "Me"})),
        )
        .mount(mock)
        .await;
}

#[tokio::test]
async fn which_providers_are_configured() {
    let mock = MockServer::start().await;
    let (app, t) = app_with_oauth(&mock, true).await;
    let (s, v) = app
        .json(authed("GET", "/api/v1/oauth/providers", &t, None))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({"google": true, "microsoft": false}));
    let (s, v) = app
        .json(authed("POST", "/api/v1/oauth/microsoft/start", &t, None))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(v["code"], "oauth_not_configured");
    let (s, _) = app
        .json(authed("POST", "/api/v1/oauth/yahoo/start", &t, None))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn full_sign_in_creates_a_gmail_account_with_a_sealed_refresh_token() {
    let mock = MockServer::start().await;
    mock_google(&mock, "me@gmail.com", Some("refresh-1")).await;
    let (app, t) = app_with_oauth(&mock, true).await;
    let (s, v) = start(&app, &t, None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let url = v["url"].as_str().unwrap();
    assert!(url.starts_with("https://accounts.google.com/"));
    assert!(url.contains(
        "redirect_uri=https%3A%2F%2Fmail.example.test%2Fapi%2Fv1%2Foauth%2Fgoogle%2Fcallback"
    ));
    let st = state_of(url);

    // The callback carries no bearer token: the one-time state is the credential.
    let (s, loc) = callback(&app, &format!("code=the-code&state={st}")).await;
    assert!(s.is_redirection(), "{s}");
    assert!(
        loc.starts_with(&format!("{PUBLIC}/settings/accounts?connected=")),
        "{loc}"
    );

    let (_, list) = app.json(authed("GET", "/api/v1/accounts", &t, None)).await;
    let acc = &list.as_array().unwrap()[0];
    assert_eq!(acc["provider"], "gmail");
    assert_eq!(acc["email"], "me@gmail.com");
    assert!(!list.to_string().contains("refresh-1"));
    let id = acc["id"].as_str().unwrap();
    let secrets = mael_sync::supervisor::load_account_secrets(&app.state.store, &app.state.key, id)
        .await
        .unwrap();
    assert_eq!(secrets["refresh_token"], b"refresh-1");

    // The state works once.
    let (_, again) = callback(&app, &format!("code=x&state={st}")).await;
    assert!(again.contains("oauth_error=expired"), "{again}");

    // Signing in again with the same address updates the account instead of adding one.
    let (_, v) = start(&app, &t, None).await;
    let (_, loc) = callback(
        &app,
        &format!("code=c2&state={}", state_of(v["url"].as_str().unwrap())),
    )
    .await;
    assert!(loc.contains("connected="));
    let (_, list) = app.json(authed("GET", "/api/v1/accounts", &t, None)).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn denied_consent_missing_refresh_token_and_wrong_account_are_reported() {
    let mock = MockServer::start().await;
    mock_google(&mock, "me@gmail.com", None).await;
    let (app, t) = app_with_oauth(&mock, true).await;

    let (_, v) = start(&app, &t, None).await;
    let st = state_of(v["url"].as_str().unwrap());
    let (_, loc) = callback(&app, &format!("error=access_denied&state={st}")).await;
    assert!(loc.contains("oauth_error=denied"), "{loc}");

    let (_, v) = start(&app, &t, None).await;
    let st = state_of(v["url"].as_str().unwrap());
    let (_, loc) = callback(&app, &format!("code=c&state={st}")).await;
    assert!(loc.contains("oauth_error=no_refresh_token"), "{loc}");

    let (_, loc) = callback(&app, "code=c&state=made-up").await;
    assert!(loc.contains("oauth_error=expired"), "{loc}");

    // Reconnecting an account with a different Google login is refused.
    mock.reset().await;
    mock_google(&mock, "someone-else@gmail.com", Some("r")).await;
    let id = mael_store::new_id();
    {
        let mut conn = app.state.store.pool().acquire().await.unwrap();
        mael_store::accounts::upsert_account(
            &mut conn,
            &mael_store::accounts::AccountRecord {
                id: id.clone(),
                user_id: first_user(&app).await,
                name: "Me".into(),
                email: "me@gmail.com".into(),
                provider: mael_proto::Provider::Gmail,
                color: 1,
                config: json!({}),
                status: mael_proto::AccountStatus::AuthError,
                status_detail: Some("revoked".into()),
                created_at: 1,
                position: 0,
            },
        )
        .await
        .unwrap();
    }
    let (s, v) = start(&app, &t, Some(json!({"account_id": id}))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["url"]
        .as_str()
        .unwrap()
        .contains("login_hint=me%40gmail.com"));
    let (_, loc) = callback(
        &app,
        &format!("code=c&state={}", state_of(v["url"].as_str().unwrap())),
    )
    .await;
    assert!(loc.contains("oauth_error=wrong_account"), "{loc}");
}

async fn first_user(app: &TestApp) -> String {
    mael_store::sqlx::query_scalar("SELECT id FROM user LIMIT 1")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn reconnecting_clears_auth_error() {
    let mock = MockServer::start().await;
    mock_google(&mock, "me@gmail.com", Some("fresh")).await;
    let (app, t) = app_with_oauth(&mock, true).await;
    let id = mael_store::new_id();
    {
        let mut conn = app.state.store.pool().acquire().await.unwrap();
        mael_store::accounts::upsert_account(
            &mut conn,
            &mael_store::accounts::AccountRecord {
                id: id.clone(),
                user_id: first_user(&app).await,
                name: "Me".into(),
                email: "Me@Gmail.com".into(),
                provider: mael_proto::Provider::Gmail,
                color: 1,
                config: json!({}),
                status: mael_proto::AccountStatus::AuthError,
                status_detail: Some("revoked".into()),
                created_at: 1,
                position: 0,
            },
        )
        .await
        .unwrap();
    }
    let (_, v) = start(&app, &t, Some(json!({"account_id": id}))).await;
    let (_, loc) = callback(
        &app,
        &format!("code=c&state={}", state_of(v["url"].as_str().unwrap())),
    )
    .await;
    assert!(loc.contains(&format!("connected={id}")), "{loc}");
    let (_, acc) = app
        .json(authed("GET", &format!("/api/v1/accounts/{id}"), &t, None))
        .await;
    assert_ne!(acc["status"], "auth_error", "{acc}");
    assert!(acc["status_detail"].is_null());
}

#[tokio::test]
async fn start_needs_a_public_url_and_a_session() {
    let mock = MockServer::start().await;
    let (mut app, t) = app_with_oauth(&mock, true).await;
    let (s, _) = app
        .json(
            Request::builder()
                .method("POST")
                .uri("/api/v1/oauth/google/start")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let mut state = app.state.clone();
    state.public_url = None;
    app.router = mael_server::api::router(state);
    let (s, v) = start(&app, &t, None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v["message"].as_str().unwrap().contains("MAEL_PUBLIC_URL"));
}

#[tokio::test]
async fn a_refused_code_or_profile_says_why() {
    // The token endpoint refuses (typically a redirect URI that differs from the console's).
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"error": "redirect_uri_mismatch", "error_description": "Bad Request"}),
        ))
        .mount(&mock)
        .await;
    let (app, t) = app_with_oauth(&mock, true).await;
    let (_, v) = start(&app, &t, None).await;
    let st = state_of(v["url"].as_str().unwrap());
    let (_, loc) = callback(&app, &format!("code=c&state={st}")).await;
    assert!(loc.contains("oauth_error=exchange"), "{loc}");
    assert!(loc.contains("detail=400"), "{loc}");

    // Tokens are fine but the profile lookup is refused (a missing `email` scope or API).
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"access_token": "at", "refresh_token": "rt", "expires_in": 3600}),
        ))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/userinfo"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&mock)
        .await;
    let (app, t) = app_with_oauth(&mock, true).await;
    let (_, v) = start(&app, &t, None).await;
    let st = state_of(v["url"].as_str().unwrap());
    let (_, loc) = callback(&app, &format!("code=c&state={st}")).await;
    assert!(loc.contains("oauth_error=profile"), "{loc}");
    assert!(loc.contains("detail=profile"), "{loc}");
}
