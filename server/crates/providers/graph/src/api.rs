//! Thin Microsoft Graph client: auth header, concurrency cap, retries and error mapping.

use std::sync::Arc;
use std::time::Duration;

use mael_core::oauth::{OAuthError, TokenSource};
use mael_sync::adapter::{ProviderError, ProviderResult};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use tokio::sync::Semaphore;

/// Where to find the API; tests point it at a local server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// Mailbox root, without trailing slash (`https://graph.microsoft.com/v1.0/me`).
    pub api: String,
}

impl Endpoints {
    /// Microsoft's production endpoint.
    pub fn production() -> Self {
        Self {
            api: "https://graph.microsoft.com/v1.0/me".into(),
        }
    }
}

/// Retry knobs; tests use fast ones.
#[derive(Debug, Clone, Copy)]
pub struct Tuning {
    /// Requests in flight at once (Graph allows four per app and mailbox).
    pub concurrency: usize,
    /// First retry delay when the server gives no `Retry-After`; doubles per attempt.
    pub backoff: Duration,
    /// Retries after the first attempt for 429/5xx.
    pub retries: u32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            concurrency: 4,
            backoff: Duration::from_secs(2),
            retries: 5,
        }
    }
}

/// Authenticated access to one mailbox.
pub struct Client {
    http: reqwest::Client,
    tokens: TokenSource,
    pub(crate) ep: Endpoints,
    tuning: Tuning,
    slots: Arc<Semaphore>,
}

#[derive(serde::Deserialize)]
struct ErrorBody {
    error: Option<ErrorInner>,
}
#[derive(serde::Deserialize)]
struct ErrorInner {
    code: Option<String>,
    message: Option<String>,
}

fn auth_err(e: OAuthError) -> ProviderError {
    match e {
        OAuthError::Revoked(m) => ProviderError::Auth(format!("Microsoft access was revoked: {m}")),
        OAuthError::Rejected(m) => {
            ProviderError::Auth(format!("Microsoft refused the sign-in: {m}"))
        }
        OAuthError::Unreachable(m) => ProviderError::Offline(m),
    }
}

/// Percent-encodes one URL path segment (Graph ids contain `=`, `+` and `/` characters).
pub fn enc(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Client {
    /// Creates a client.
    pub fn new(tokens: TokenSource, ep: Endpoints, tuning: Tuning) -> Self {
        Self {
            http: tokens.http().clone(),
            tokens,
            ep,
            slots: Arc::new(Semaphore::new(tuning.concurrency.max(1))),
            tuning,
        }
    }

    /// Verifies that a token can be obtained.
    pub async fn check_token(&self) -> ProviderResult<()> {
        self.tokens
            .access_token()
            .await
            .map(|_| ())
            .map_err(auth_err)
    }

    /// Whether `url` points into this mailbox. Cursors are URLs; they must never lead the
    /// bearer token anywhere else.
    pub fn owns(&self, url: &str) -> bool {
        url.strip_prefix(&self.ep.api)
            .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?'))
    }

    async fn pause(&self, attempt: u32, retry_after: Option<Duration>) {
        let exp = self.tuning.backoff * 2u32.saturating_pow(attempt.min(6));
        tokio::time::sleep(retry_after.unwrap_or(exp).min(Duration::from_secs(120))).await;
    }

    async fn send(
        &self,
        build: impl Fn(&reqwest::Client, &str) -> RequestBuilder,
    ) -> ProviderResult<Response> {
        let _slot = self
            .slots
            .acquire()
            .await
            .map_err(|_| ProviderError::Protocol("client closed".into()))?;
        let mut attempt = 0u32;
        let mut refreshed = false;
        loop {
            let token = self.tokens.access_token().await.map_err(auth_err)?;
            let res = build(&self.http, &token)
                .timeout(Duration::from_secs(120))
                .send()
                .await
                .map_err(|e| ProviderError::Offline(e.without_url().to_string()));
            let res = match res {
                Ok(r) => r,
                Err(_) if attempt < self.tuning.retries => {
                    self.pause(attempt, None).await;
                    attempt += 1;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let status = res.status();
            if status.is_success() {
                return Ok(res);
            }
            if status == StatusCode::UNAUTHORIZED && !refreshed {
                refreshed = true;
                self.tokens.invalidate().await;
                continue;
            }
            let retry_after = res
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .map(Duration::from_secs);
            let body: Option<ErrorBody> = res.json().await.ok();
            let (code, message) = body
                .and_then(|b| b.error)
                .map(|e| (e.code.unwrap_or_default(), e.message.unwrap_or_default()))
                .unwrap_or_default();
            let message = if message.is_empty() {
                status.to_string()
            } else {
                message
            };
            let retryable = status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::SERVICE_UNAVAILABLE
                || status == StatusCode::GATEWAY_TIMEOUT
                || status == StatusCode::BAD_GATEWAY
                || status == StatusCode::INTERNAL_SERVER_ERROR
                || code == "ApplicationThrottled"
                || code == "MailboxConcurrency";
            if retryable && attempt < self.tuning.retries {
                tracing::debug!(%status, attempt, "graph asked to slow down");
                self.pause(attempt, retry_after).await;
                attempt += 1;
                continue;
            }
            return Err(match status {
                StatusCode::UNAUTHORIZED => {
                    ProviderError::Auth(format!("Microsoft rejected the token: {message}"))
                }
                StatusCode::FORBIDDEN => {
                    ProviderError::Auth(format!("permission denied: {message}"))
                }
                StatusCode::NOT_FOUND => ProviderError::NotFound(message),
                // An expired or unknown delta token.
                StatusCode::GONE => ProviderError::CursorInvalid,
                s if retryable || s.is_server_error() => {
                    ProviderError::Offline(format!("{s}: {message}"))
                }
                s => ProviderError::Rejected(format!("{s}: {message}")),
            });
        }
    }

    /// `GET` an absolute or mailbox-relative URL, returning JSON.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path_or_url: &str,
        query: &[(&str, String)],
        headers: &[(&str, &str)],
    ) -> ProviderResult<T> {
        let url = self.resolve(path_or_url);
        let res = self
            .send(|h, tok| {
                let mut r = h.request(Method::GET, &url).bearer_auth(tok);
                if !query.is_empty() {
                    r = r.query(query);
                }
                for (k, v) in headers {
                    r = r.header(*k, *v);
                }
                r
            })
            .await?;
        res.json()
            .await
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }

    /// `GET` returning the raw bytes (`/$value`).
    pub async fn get_bytes(&self, path: &str) -> ProviderResult<Vec<u8>> {
        let url = self.resolve(path);
        let res = self
            .send(|h, tok| h.request(Method::GET, &url).bearer_auth(tok))
            .await?;
        res.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| ProviderError::Offline(e.to_string()))
    }

    /// `POST`/`PATCH` with a JSON body; the answer is JSON or empty (`null`).
    pub async fn send_json(
        &self,
        method: Method,
        path: &str,
        body: &serde_json::Value,
    ) -> ProviderResult<serde_json::Value> {
        let url = self.resolve(path);
        let res = self
            .send(|h, tok| h.request(method.clone(), &url).bearer_auth(tok).json(body))
            .await?;
        let bytes = res
            .bytes()
            .await
            .map_err(|e| ProviderError::Offline(e.to_string()))?;
        if bytes.is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }

    /// `POST` of a MIME message as base64 text (`sendMail` and message creation).
    pub async fn post_mime(&self, path: &str, mime: &[u8]) -> ProviderResult<serde_json::Value> {
        use base64::Engine;
        let url = self.resolve(path);
        let body = base64::engine::general_purpose::STANDARD.encode(mime);
        let res = self
            .send(|h, tok| {
                h.post(&url)
                    .bearer_auth(tok)
                    .header(reqwest::header::CONTENT_TYPE, "text/plain")
                    .body(body.clone())
            })
            .await?;
        let bytes = res
            .bytes()
            .await
            .map_err(|e| ProviderError::Offline(e.to_string()))?;
        if bytes.is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }

    /// The Graph root (`…/v1.0`), for resources outside the mailbox (`/users/…`).
    pub fn root(&self) -> &str {
        self.ep.api.strip_suffix("/me").unwrap_or(&self.ep.api)
    }

    fn resolve(&self, path_or_url: &str) -> String {
        if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            path_or_url.to_owned()
        } else {
            format!("{}{path_or_url}", self.ep.api)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_percent_encoded() {
        assert_eq!(enc("AAMk=/+x-y_z"), "AAMk%3D%2F%2Bx-y_z");
    }
}
