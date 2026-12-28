//! A small HTTP client for the Mael API, used only while the page is gone. It mirrors the page's
//! `ApiClient`: bearer token, refresh before expiry and once on 401, refresh token rotation.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::session::{Saved, Session, SessionStore};

/// Why a call failed.
#[derive(Debug)]
pub enum ApiError {
    /// The server answered with this HTTP status.
    Status(u16),
    /// The server could not be reached or answered nonsense; try again later.
    Network(String),
    /// The session was refused: signed out for good. Nothing is saved any more.
    SignedOut,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(s) => write!(f, "the server answered {s}"),
            Self::Network(e) => write!(f, "network: {e}"),
            Self::SignedOut => f.write_str("signed out"),
        }
    }
}

/// Milliseconds since the epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Installs the TLS crypto provider once (the updater only does it when it runs).
pub fn install_tls() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // The helper that adds post-quantum key exchange is not in the `ring` build; plain ring is
        // what the updater installs too.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let _ = provider.install_default();
    }
}

pub struct Api {
    http: reqwest::Client,
    server: String,
    store: Arc<SessionStore>,
}

/// Only one refresh at a time in the whole process: the refresh token is single use, and an old
/// background sync that is still winding down may overlap a new one.
static REFRESHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

impl Api {
    pub fn new(server: &str, store: Arc<SessionStore>) -> Result<Self, ApiError> {
        install_tls();
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Ok(Self {
            http,
            server: server.trim_end_matches('/').to_string(),
            store,
        })
    }

    /// `https://server/api/v1` + `path`.
    pub fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.server)
    }

    /// The socket address of the events stream.
    pub fn events_url(&self) -> String {
        let u = self.url("/events");
        if let Some(rest) = u.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = u.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            u
        }
    }

    /// A token that is valid now, refreshing first when needed.
    pub async fn access_token(&self) -> Result<String, ApiError> {
        let mut s = self.store.session().ok_or(ApiError::SignedOut)?;
        if s.access_expires_at <= now_ms() {
            s = self.refresh(&s).await?;
        }
        Ok(s.access_token)
    }

    /// Exchanges the refresh token. A caller that finds a newer session than the stale one it held
    /// uses that instead of rotating again.
    pub async fn refresh(&self, stale: &Session) -> Result<Session, ApiError> {
        let _one = REFRESHING.lock().await;
        let current = self.store.session().ok_or(ApiError::SignedOut)?;
        if current.refresh_token != stale.refresh_token && current.access_expires_at > now_ms() {
            return Ok(current);
        }
        let res = self
            .http
            .post(self.url("/auth/refresh"))
            .json(&json!({ "refresh_token": current.refresh_token }))
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        match res.status().as_u16() {
            401 | 403 => {
                self.store.sign_out();
                Err(ApiError::SignedOut)
            }
            s if !res.status().is_success() => Err(ApiError::Status(s)),
            _ => {
                let pair: Value = res
                    .json()
                    .await
                    .map_err(|e| ApiError::Network(e.to_string()))?;
                let next = session_from_pair(&pair, now_ms()).ok_or_else(|| {
                    ApiError::Network("the refresh answer was not a token pair".into())
                })?;
                self.store.set(Saved {
                    server: self.store.get().map(|s| s.server).unwrap_or_default(),
                    session: Some(next.clone()),
                });
                Ok(next)
            }
        }
    }

    /// Calls the API; refreshes once on 401. A 204 answers `Value::Null`.
    pub async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, ApiError> {
        let mut session = self.store.session().ok_or(ApiError::SignedOut)?;
        if session.access_expires_at <= now_ms() {
            session = self.refresh(&session).await?;
        }
        let mut res = self
            .send(&method, path, body, &session.access_token)
            .await?;
        if res.status().as_u16() == 401 {
            let next = self.refresh(&session).await?;
            res = self.send(&method, path, body, &next.access_token).await?;
        }
        let status = res.status();
        if !status.is_success() {
            return Err(ApiError::Status(status.as_u16()));
        }
        if status.as_u16() == 204 {
            return Ok(Value::Null);
        }
        let text = res
            .text()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if text.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| ApiError::Network(e.to_string()))
    }

    pub async fn get(&self, path: &str) -> Result<Value, ApiError> {
        self.request(reqwest::Method::GET, path, None).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Result<Value, ApiError> {
        self.request(reqwest::Method::POST, path, Some(body)).await
    }

    async fn send(
        &self,
        method: &reqwest::Method,
        path: &str,
        body: Option<&Value>,
        token: &str,
    ) -> Result<reqwest::Response, ApiError> {
        let mut req = self
            .http
            .request(method.clone(), self.url(path))
            .bearer_auth(token)
            .header("Accept", "application/json");
        if let Some(b) = body {
            req = req.json(b);
        }
        req.send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))
    }
}

/// Builds a session from the server's token pair. The access token counts as expired 10 s early,
/// like the page does, so a request in flight never carries a dead token.
pub fn session_from_pair(pair: &Value, now: i64) -> Option<Session> {
    Some(Session {
        access_token: pair["access_token"].as_str()?.to_string(),
        access_expires_at: now + pair["access_expires_in"].as_i64()? * 1000 - 10_000,
        refresh_token: pair["refresh_token"].as_str()?.to_string(),
        device_id: pair["device_id"].as_str()?.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_pair_becomes_a_session_that_expires_early() {
        let pair = json!({"access_token": "a", "access_expires_in": 900, "refresh_token": "r", "device_id": "d"});
        let s = session_from_pair(&pair, 1_000).unwrap();
        assert_eq!(s.access_expires_at, 1_000 + 900_000 - 10_000);
        assert!(session_from_pair(&json!({"access_token": "a"}), 0).is_none());
    }

    #[test]
    fn the_socket_address_follows_the_server_scheme() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(SessionStore::load(dir.path().join("s.json")));
        let a = Api::new("https://mail.example/", store.clone()).unwrap();
        assert_eq!(a.events_url(), "wss://mail.example/api/v1/events");
        let b = Api::new("http://192.168.1.2:8080", store).unwrap();
        assert_eq!(b.events_url(), "ws://192.168.1.2:8080/api/v1/events");
    }
}
