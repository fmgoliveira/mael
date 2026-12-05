use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

fn client(server: &MockServer) -> OAuthClient {
    let creds = |id: &str| ClientCredentials {
        client_id: id.into(),
        client_secret: "shh-secret".into(),
    };
    let mut ep = Endpoints::production("common");
    ep.google_token = format!("{}/google/token", server.uri());
    ep.google_userinfo = format!("{}/google/userinfo", server.uri());
    ep.microsoft_token = format!("{}/ms/token", server.uri());
    ep.microsoft_me = format!("{}/ms/me", server.uri());
    OAuthClient::new(
        crate::tls::test_http_client(),
        Some(creds("google-id")),
        Some(creds("ms-id")),
        ep,
    )
}

#[test]
fn pkce_challenge_is_the_sha256_of_the_verifier() {
    let (v, c) = pkce();
    assert!(v.len() >= 43, "RFC 7636 minimum length");
    let expect = URL_SAFE_NO_PAD.encode(Sha256::digest(v.as_bytes()));
    assert_eq!(c, expect);
    assert_ne!(pkce().0, v);
}

#[test]
fn authorize_urls_carry_pkce_state_and_scopes() {
    let server_less = OAuthClient::new(
        crate::tls::test_http_client(),
        Some(ClientCredentials {
            client_id: "gid".into(),
            client_secret: "s".into(),
        }),
        None,
        Endpoints::production("common"),
    );
    let url = server_less
        .authorize_url(
            OAuthProvider::Google,
            "https://mail.example.com/api/v1/oauth/google/callback",
            "st4te",
            "chal",
            Some("me@gmail.com"),
        )
        .unwrap();
    let u = reqwest::Url::parse(&url).unwrap();
    let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
    assert_eq!(u.host_str(), Some("accounts.google.com"));
    assert_eq!(q["state"], "st4te");
    assert_eq!(q["code_challenge"], "chal");
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["access_type"], "offline");
    assert_eq!(q["prompt"], "consent");
    assert_eq!(q["login_hint"], "me@gmail.com");
    assert!(q["scope"].contains("https://mail.google.com/"));
    assert!(
        !url.contains("client_secret"),
        "the secret never goes in a URL"
    );
    assert!(server_less.is_configured(OAuthProvider::Google));
    assert!(!server_less.is_configured(OAuthProvider::Microsoft));
    assert!(matches!(
        server_less.authorize_url(OAuthProvider::Microsoft, "x", "s", "c", None),
        Err(OAuthError::Rejected(_))
    ));
}

#[tokio::test]
async fn code_exchange_sends_the_verifier_and_parses_tokens() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/google/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(body_string_contains("code_verifier=ver1fier"))
        .and(body_string_contains("client_secret=shh-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "at-1", "refresh_token": "rt-1", "expires_in": 3599
        })))
        .mount(&server)
        .await;
    let t = client(&server)
        .exchange_code(
            OAuthProvider::Google,
            "the-code",
            "ver1fier",
            "https://x/cb",
        )
        .await
        .unwrap();
    assert_eq!(t.access_token, "at-1");
    assert_eq!(t.refresh_token.as_deref(), Some("rt-1"));
    assert_eq!(t.expires_in.as_secs(), 3599);
}

#[tokio::test]
async fn invalid_grant_means_revoked_and_other_errors_are_not() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/google/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant", "error_description": "Token has been expired or revoked."
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/ms/token"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": "invalid_client", "error_description": "Bad secret"
        })))
        .mount(&server)
        .await;
    let c = client(&server);
    let e = c.refresh(OAuthProvider::Google, "old").await.unwrap_err();
    assert!(
        matches!(e, OAuthError::Revoked(ref m) if m.contains("revoked")),
        "{e:?}"
    );
    let e = c
        .refresh(OAuthProvider::Microsoft, "old")
        .await
        .unwrap_err();
    assert!(matches!(e, OAuthError::Rejected(_)), "{e:?}");
}

#[tokio::test]
async fn server_errors_are_retryable() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let e = client(&server)
        .refresh(OAuthProvider::Google, "x")
        .await
        .unwrap_err();
    assert!(matches!(e, OAuthError::Unreachable(_)), "{e:?}");
}

#[tokio::test]
async fn profiles_come_from_userinfo_and_graph() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/google/userinfo"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"email": "me@gmail.com", "name": "Me Myself"})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/ms/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "mail": null, "userPrincipalName": "me@contoso.com", "displayName": "Me"
        })))
        .mount(&server)
        .await;
    let c = client(&server);
    let g = c.profile(OAuthProvider::Google, "at").await.unwrap();
    assert_eq!(
        (g.email.as_str(), g.name.as_deref()),
        ("me@gmail.com", Some("Me Myself"))
    );
    let m = c.profile(OAuthProvider::Microsoft, "at").await.unwrap();
    assert_eq!(
        m.email, "me@contoso.com",
        "falls back to the principal name"
    );
}

struct MemStore(std::sync::Mutex<Vec<String>>);

#[async_trait]
impl RefreshTokenStore for MemStore {
    async fn save(&self, t: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(t.to_owned());
        Ok(())
    }
}

#[tokio::test]
async fn token_source_caches_and_persists_rotated_refresh_tokens() {
    let server = MockServer::start().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = calls.clone();
    Mock::given(method("POST"))
        .and(path("/ms/token"))
        .and(body_string_contains("refresh_token=rt-old"))
        .respond_with(move |_: &wiremock::Request| {
            c2.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "at-fresh", "refresh_token": "rt-new", "expires_in": 3600
            }))
        })
        .mount(&server)
        .await;
    let store = Arc::new(MemStore(Default::default()));
    let src = TokenSource::new(
        client(&server),
        OAuthProvider::Microsoft,
        "rt-old".into(),
        store.clone(),
    );
    assert_eq!(src.access_token().await.unwrap(), "at-fresh");
    assert_eq!(src.access_token().await.unwrap(), "at-fresh");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "second call is served from memory"
    );
    assert_eq!(*store.0.lock().unwrap(), vec!["rt-new".to_owned()]);

    // After invalidation the rotated token is used.
    src.invalidate().await;
    server.reset().await;
    Mock::given(method("POST"))
        .and(body_string_contains("refresh_token=rt-new"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "at-2", "expires_in": 3600
        })))
        .mount(&server)
        .await;
    assert_eq!(src.access_token().await.unwrap(), "at-2");
}

#[tokio::test]
async fn token_source_reports_revocation() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(serde_json::json!({"error": "invalid_grant"})),
        )
        .mount(&server)
        .await;
    let src = TokenSource::new(
        client(&server),
        OAuthProvider::Google,
        "dead".into(),
        Arc::new(MemStore(Default::default())),
    );
    assert!(matches!(
        src.access_token().await,
        Err(OAuthError::Revoked(_))
    ));
}
