//! Firebase Cloud Messaging sender (HTTP v1).
//!
//! Messages are data-only and carry just `{account_id, thread_id}`: the app fetches the content
//! itself from the server, so nothing about the mail passes through Google. Authentication uses
//! the service-account key file named by `MAEL_FCM_CREDENTIALS`: a signed JWT is exchanged for a
//! short-lived OAuth token that is cached until shortly before it expires.

pub mod policy;

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const DEFAULT_SEND_BASE: &str = "https://fcm.googleapis.com";
/// Renew the access token this long before it expires.
const RENEW_MARGIN_S: u64 = 120;

/// What can go wrong while sending.
#[derive(Debug, thiserror::Error)]
pub enum PushError {
    /// The credentials file is missing or malformed.
    #[error("FCM credentials: {0}")]
    Credentials(String),
    /// Getting the access token failed.
    #[error("FCM authentication failed: {0}")]
    Auth(String),
    /// The HTTP request failed or FCM answered with an error.
    #[error("FCM request failed: {0}")]
    Send(String),
}

/// Outcome of sending to one device token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// FCM accepted the message.
    Sent,
    /// The token is no longer registered: delete it.
    TokenGone,
}

/// The fields of a Google service-account key file that are needed here.
#[derive(Deserialize)]
struct ServiceAccount {
    project_id: String,
    private_key: String,
    client_email: String,
    #[serde(default)]
    token_uri: Option<String>,
}

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    scope: &'a str,
    aud: &'a str,
    iat: u64,
    exp: u64,
}

struct Cached {
    token: String,
    expires_at: u64,
}

/// Sends data messages through FCM. Cheap to clone.
#[derive(Clone)]
pub struct FcmClient {
    inner: Arc<Inner>,
}

struct Inner {
    http: reqwest::Client,
    account: ServiceAccount,
    key: EncodingKey,
    token_uri: String,
    send_base: String,
    cache: Mutex<Option<Cached>>,
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl FcmClient {
    /// Reads the service-account key file.
    ///
    /// `http` should be the server's shared TLS client (system CA bundle).
    pub fn from_file(path: &Path, http: reqwest::Client) -> Result<Self, PushError> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| PushError::Credentials(format!("cannot read {}: {e}", path.display())))?;
        Self::from_json(&raw, http)
    }

    /// Builds a client from the key file's content.
    pub fn from_json(raw: &str, http: reqwest::Client) -> Result<Self, PushError> {
        let account: ServiceAccount = serde_json::from_str(raw)
            .map_err(|e| PushError::Credentials(format!("not a service-account key: {e}")))?;
        let key = EncodingKey::from_rsa_pem(account.private_key.as_bytes())
            .map_err(|e| PushError::Credentials(format!("bad private key: {e}")))?;
        let token_uri = account
            .token_uri
            .clone()
            .unwrap_or_else(|| DEFAULT_TOKEN_URI.to_owned());
        Ok(Self {
            inner: Arc::new(Inner {
                http,
                account,
                key,
                token_uri,
                send_base: DEFAULT_SEND_BASE.to_owned(),
                cache: Mutex::new(None),
            }),
        })
    }

    /// Points the client at other endpoints (tests).
    #[must_use]
    pub fn with_endpoints(self, token_uri: &str, send_base: &str) -> Self {
        let i = &*self.inner;
        Self {
            inner: Arc::new(Inner {
                http: i.http.clone(),
                account: ServiceAccount {
                    project_id: i.account.project_id.clone(),
                    private_key: i.account.private_key.clone(),
                    client_email: i.account.client_email.clone(),
                    token_uri: None,
                },
                key: i.key.clone(),
                token_uri: token_uri.to_owned(),
                send_base: send_base.trim_end_matches('/').to_owned(),
                cache: Mutex::new(None),
            }),
        }
    }

    async fn access_token(&self) -> Result<String, PushError> {
        let i = &*self.inner;
        let mut cache = i.cache.lock().await;
        let now = now_s();
        if let Some(c) = cache.as_ref() {
            if c.expires_at > now + RENEW_MARGIN_S {
                return Ok(c.token.clone());
            }
        }
        let claims = Claims {
            iss: &i.account.client_email,
            scope: SCOPE,
            aud: &i.token_uri,
            iat: now,
            exp: now + 3600,
        };
        let jwt = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &i.key)
            .map_err(|e| PushError::Auth(e.to_string()))?;
        let resp = i
            .http
            .post(&i.token_uri)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", jwt.as_str()),
            ])
            .send()
            .await
            .map_err(|e| PushError::Auth(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(PushError::Auth(format!(
                "token endpoint answered {}",
                resp.status()
            )));
        }
        #[derive(Deserialize)]
        struct Tok {
            access_token: String,
            expires_in: u64,
        }
        let t: Tok = resp
            .json()
            .await
            .map_err(|e| PushError::Auth(e.to_string()))?;
        *cache = Some(Cached {
            token: t.access_token.clone(),
            expires_at: now + t.expires_in,
        });
        Ok(t.access_token)
    }

    /// Sends a high-priority data message `{account_id, thread_id}` to one device token.
    pub async fn send_new_mail(
        &self,
        device_token: &str,
        account_id: &str,
        thread_id: &str,
    ) -> Result<Delivery, PushError> {
        let access = self.access_token().await?;
        let i = &*self.inner;
        let url = format!(
            "{}/v1/projects/{}/messages:send",
            i.send_base, i.account.project_id
        );
        let body = serde_json::json!({
            "message": {
                "token": device_token,
                "data": { "type": "new_mail", "account_id": account_id, "thread_id": thread_id },
                "android": { "priority": "HIGH" }
            }
        });
        let resp = i
            .http
            .post(url)
            .bearer_auth(access)
            .json(&body)
            .send()
            .await
            .map_err(|e| PushError::Send(e.to_string()))?;
        let status = resp.status();
        if status.is_success() {
            return Ok(Delivery::Sent);
        }
        if status.as_u16() == 404 || status.as_u16() == 400 {
            // UNREGISTERED / INVALID_ARGUMENT for the token.
            let text = resp.text().await.unwrap_or_default();
            if text.contains("UNREGISTERED") || text.contains("registration token") {
                return Ok(Delivery::TokenGone);
            }
            return Err(PushError::Send(format!("FCM answered {status}")));
        }
        if status.as_u16() == 401 {
            // Force a new access token next time.
            *i.cache.lock().await = None;
        }
        Err(PushError::Send(format!("FCM answered {status}")))
    }
}
