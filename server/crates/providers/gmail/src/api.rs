//! Thin Gmail REST client: auth header, rate budget, retries and error mapping.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mael_core::oauth::{OAuthError, TokenSource};
use mael_sync::adapter::{ProviderError, ProviderResult};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;

/// Where to find the API; tests point it at a local server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// REST base, without trailing slash.
    pub api: String,
    /// Media-upload base (message send), without trailing slash.
    pub upload: String,
    /// People API base (address book), without trailing slash.
    pub people: String,
    /// Calendar API base (agenda), without trailing slash.
    pub calendar: String,
}

impl Endpoints {
    /// Google's production endpoints.
    pub fn production() -> Self {
        Self {
            api: "https://gmail.googleapis.com/gmail/v1/users/me".into(),
            upload: "https://gmail.googleapis.com/upload/gmail/v1/users/me".into(),
            people: "https://people.googleapis.com/v1".into(),
            calendar: "https://www.googleapis.com/calendar/v3".into(),
        }
    }
}

/// Retry and rate knobs; tests use fast ones.
#[derive(Debug, Clone, Copy)]
pub struct Tuning {
    /// Quota units per second the client spends at most (Google allows about 250 per user; the budget is shared by everything that talks to one account, with headroom).
    pub units_per_second: f64,
    /// First retry delay; doubles per attempt.
    pub backoff: Duration,
    /// Retries after the first attempt for 429/5xx.
    pub retries: u32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            units_per_second: 50.0,
            backoff: Duration::from_secs(1),
            retries: 5,
        }
    }
}

/// Quota cost of a call, for the token bucket (Gmail "quota units").
#[derive(Debug, Clone, Copy)]
pub enum Cost {
    /// labels.list, history.list, profile.
    Light = 2,
    /// messages.get, messages.list, modify, trash, labels.
    Normal = 5,
    /// messages.send.
    Send = 100,
    /// A message the person just opened: never waits behind background sync (it may push the
    /// budget into debt, which the background calls then pay off by waiting).
    Interactive = 6,
}

pub(crate) struct Bucket {
    tokens: f64,
    last: Instant,
    /// Spending rate right now: halved whenever Google throttles, restored after a quiet spell.
    rate: f64,
    /// Nobody on this account calls Gmail before this instant (Google said to slow down).
    blocked_until: Option<Instant>,
    throttled_at: Option<Instant>,
}

impl Bucket {
    /// Back to full speed after ten quiet minutes.
    fn recover(&mut self, now: Instant, cap: f64) {
        if self.rate < cap
            && self
                .throttled_at
                .is_none_or(|t| now.duration_since(t) > Duration::from_secs(600))
        {
            self.rate = cap;
        }
    }
}

/// The rate budget of one Google account, shared by every client opened for it (sync, send,
/// search, pictures), because Google counts per user, not per connection.
#[derive(Clone)]
pub struct Budget(Arc<Mutex<Bucket>>);

impl Budget {
    /// A full budget.
    pub fn new(tuning: Tuning) -> Self {
        Self(Arc::new(Mutex::new(Bucket {
            tokens: tuning.units_per_second,
            last: Instant::now(),
            rate: tuning.units_per_second,
            blocked_until: None,
            throttled_at: None,
        })))
    }
}

/// Authenticated access to one mailbox.
pub struct Client {
    http: reqwest::Client,
    tokens: TokenSource,
    pub(crate) ep: Endpoints,
    tuning: Tuning,
    bucket: Arc<Mutex<Bucket>>,
}

/// A Gmail error body: `{"error": {"code": 404, "message": "...", "errors": [{"reason": "..."}]}}`.
#[derive(serde::Deserialize)]
struct ErrorBody {
    error: Option<ErrorInner>,
}
#[derive(serde::Deserialize)]
struct ErrorInner {
    message: Option<String>,
    errors: Option<Vec<ErrorItem>>,
}
#[derive(serde::Deserialize)]
struct ErrorItem {
    reason: Option<String>,
}

fn auth_err(e: OAuthError) -> ProviderError {
    match e {
        OAuthError::Revoked(m) => ProviderError::Auth(format!("Google access was revoked: {m}")),
        OAuthError::Rejected(m) => ProviderError::Auth(format!("Google refused the sign-in: {m}")),
        OAuthError::Unreachable(m) => ProviderError::Offline(m),
    }
}

impl Client {
    /// Creates a client.
    pub fn new(tokens: TokenSource, ep: Endpoints, tuning: Tuning) -> Self {
        Self::with_budget(tokens, ep, tuning, Budget::new(tuning))
    }

    /// Creates a client that spends from a budget shared with other clients of the same account.
    pub fn with_budget(tokens: TokenSource, ep: Endpoints, tuning: Tuning, budget: Budget) -> Self {
        Self {
            http: tokens.http().clone(),
            tokens,
            ep,
            tuning,
            bucket: budget.0,
        }
    }

    /// Verifies that a token can be obtained (used by `connect`).
    pub async fn check_token(&self) -> ProviderResult<()> {
        self.tokens
            .access_token()
            .await
            .map(|_| ())
            .map_err(auth_err)
    }

    async fn spend(&self, cost: Cost) {
        let need = if matches!(cost, Cost::Interactive) {
            5.0
        } else {
            f64::from(cost as u8)
        };
        if matches!(cost, Cost::Interactive) {
            let mut b = self.bucket.lock().await;
            let cap = self.tuning.units_per_second;
            let now = Instant::now();
            b.recover(now, cap);
            b.tokens = (b.tokens + now.duration_since(b.last).as_secs_f64() * b.rate).min(cap);
            b.last = now;
            b.tokens -= need;
            return;
        }
        loop {
            let wait = {
                let mut b = self.bucket.lock().await;
                let now = Instant::now();
                let cap = self.tuning.units_per_second;
                if let Some(until) = b.blocked_until.filter(|u| *u > now) {
                    until - now
                } else {
                    b.recover(now, cap);
                    b.tokens =
                        (b.tokens + now.duration_since(b.last).as_secs_f64() * b.rate).min(cap);
                    b.last = now;
                    // A call can cost more than the bucket holds (a send is 100 units, the bucket
                    // 80): it waits for a full bucket and leaves the rest as debt, or it would wait
                    // forever.
                    let ready = need.min(cap);
                    if b.tokens >= ready {
                        b.tokens -= need;
                        return;
                    }
                    Duration::from_secs_f64((ready - b.tokens) / b.rate)
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    fn url(&self, path: &str) -> String {
        if let Some(rest) = path.strip_prefix("people:") {
            format!("{}{rest}", self.ep.people)
        } else if let Some(rest) = path.strip_prefix("calendar:") {
            format!("{}{rest}", self.ep.calendar)
        } else {
            format!("{}{path}", self.ep.api)
        }
    }

    /// Sends a request built by `build`, retrying throttling and server errors.
    async fn send(
        &self,
        cost: Cost,
        build: impl Fn(&reqwest::Client, &str) -> RequestBuilder,
    ) -> ProviderResult<Response> {
        let mut attempt = 0u32;
        let mut refreshed = false;
        loop {
            self.spend(cost).await;
            let token = self.tokens.access_token().await.map_err(auth_err)?;
            let res = build(&self.http, &token)
                .timeout(Duration::from_secs(120))
                .send()
                .await
                .map_err(|e| ProviderError::Offline(e.without_url().to_string()));
            let res = match res {
                Ok(r) => r,
                Err(e) if attempt < self.tuning.retries => {
                    tracing::debug!(error = %e, attempt, "gmail request failed, retrying");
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
                // The cached token may have been revoked early: get a new one once.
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
            let reason = body
                .as_ref()
                .and_then(|b| b.error.as_ref())
                .and_then(|e| e.errors.as_ref())
                .and_then(|e| e.first())
                .and_then(|e| e.reason.clone())
                .unwrap_or_default();
            let message = body
                .and_then(|b| b.error)
                .and_then(|e| e.message)
                .unwrap_or_else(|| status.to_string());
            let throttled = status == StatusCode::TOO_MANY_REQUESTS
                || (status == StatusCode::FORBIDDEN
                    && matches!(
                        reason.as_str(),
                        "rateLimitExceeded" | "userRateLimitExceeded" | "quotaExceeded"
                    ));
            if throttled {
                // Google counts per user: everything on this account stops, and slows down.
                let wait = self.throttled(attempt, retry_after).await;
                tracing::warn!(%status, attempt, wait_secs = wait.as_secs(), "gmail quota hit, backing off");
            }
            if (throttled || status.is_server_error()) && attempt < self.tuning.retries {
                tracing::debug!(%status, attempt, "gmail asked to slow down");
                if !throttled {
                    self.pause(attempt, retry_after).await;
                }
                attempt += 1;
                continue;
            }
            return Err(match status {
                StatusCode::UNAUTHORIZED => {
                    ProviderError::Auth(format!("Google rejected the token: {message}"))
                }
                StatusCode::FORBIDDEN if throttled => {
                    ProviderError::Offline(format!("rate limited: {message}"))
                }
                StatusCode::FORBIDDEN => {
                    ProviderError::Auth(format!("permission denied: {message}"))
                }
                StatusCode::NOT_FOUND => ProviderError::NotFound(message),
                s if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS => {
                    ProviderError::Offline(format!("{s}: {message}"))
                }
                s => ProviderError::Rejected(format!("{s}: {message}")),
            });
        }
    }

    /// Records a quota hit on the shared budget: the account is blocked for a while (the
    /// server's `Retry-After`, else a growing delay) and spends at half the rate afterwards.
    async fn throttled(&self, attempt: u32, retry_after: Option<Duration>) -> Duration {
        let grown = self.tuning.backoff * 30 * 2u32.saturating_pow(attempt.min(4));
        let wait = retry_after
            .unwrap_or(grown)
            .max(grown / 2)
            .min(Duration::from_secs(300));
        let mut b = self.bucket.lock().await;
        let now = Instant::now();
        let until = now + wait;
        if b.blocked_until.is_none_or(|u| u < until) {
            b.blocked_until = Some(until);
        }
        b.throttled_at = Some(now);
        b.rate = (b.rate / 2.0).max(10.0_f64.min(self.tuning.units_per_second));
        b.tokens = 0.0;
        wait
    }

    async fn pause(&self, attempt: u32, retry_after: Option<Duration>) {
        let exp = self.tuning.backoff * 2u32.saturating_pow(attempt.min(6));
        tokio::time::sleep(retry_after.unwrap_or(exp).min(Duration::from_secs(60))).await;
    }

    /// `GET` returning JSON.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
        cost: Cost,
    ) -> ProviderResult<T> {
        let url = self.url(path);
        let res = self
            .send(cost, |h, tok| {
                h.request(Method::GET, &url).bearer_auth(tok).query(query)
            })
            .await?;
        res.json()
            .await
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }

    /// Fetches a profile picture from Google's image hosts, without credentials. Any other host is refused.
    pub async fn fetch_photo(&self, url: &str) -> ProviderResult<Vec<u8>> {
        let parsed = reqwest::Url::parse(url)
            .map_err(|_| ProviderError::Protocol("bad photo url".into()))?;
        let host = parsed.host_str().unwrap_or_default();
        let ok = parsed.scheme() == "https"
            && (host.ends_with(".googleusercontent.com") || host.ends_with(".ggpht.com"));
        if !ok {
            return Err(ProviderError::Rejected("photo host not allowed".into()));
        }
        let res = self
            .http
            .get(parsed)
            .send()
            .await
            .map_err(|e| ProviderError::Offline(e.to_string()))?;
        if !res.status().is_success() {
            return Err(ProviderError::NotFound("no photo".into()));
        }
        res.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| ProviderError::Offline(e.to_string()))
    }

    /// `POST` with a JSON body, returning JSON (`{}` for empty answers).
    pub async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &serde_json::Value,
        cost: Cost,
    ) -> ProviderResult<T> {
        let url = self.url(path);
        let res = self
            .send(cost, |h, tok| h.post(&url).bearer_auth(tok).json(body))
            .await?;
        let bytes = res
            .bytes()
            .await
            .map_err(|e| ProviderError::Offline(e.to_string()))?;
        let bytes = if bytes.is_empty() {
            b"{}".as_slice()
        } else {
            &bytes
        };
        serde_json::from_slice(bytes)
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }

    /// `DELETE`.
    pub async fn delete(&self, path: &str) -> ProviderResult<()> {
        let url = self.url(path);
        self.send(Cost::Normal, |h, tok| h.delete(&url).bearer_auth(tok))
            .await
            .map(|_| ())
    }

    /// Uploads a raw RFC 5322 message (send). With a `thread_id` the mail joins that
    /// conversation (a multipart upload carries the metadata).
    pub async fn upload_message<T: DeserializeOwned>(
        &self,
        path: &str,
        raw: &[u8],
        thread_id: Option<&str>,
    ) -> ProviderResult<T> {
        let (kind, content_type, body) = match thread_id {
            None => ("media", "message/rfc822".to_owned(), raw.to_vec()),
            Some(t) => {
                let boundary = "mael-boundary-7f3a9c";
                let mut b = format!(
                    "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{}\r\n--{boundary}\r\nContent-Type: message/rfc822\r\n\r\n",
                    serde_json::json!({ "threadId": t })
                )
                .into_bytes();
                b.extend_from_slice(raw);
                b.extend_from_slice(format!("\r\n--{boundary}--").as_bytes());
                (
                    "multipart",
                    format!("multipart/related; boundary={boundary}"),
                    b,
                )
            }
        };
        let url = format!("{}{path}?uploadType={kind}", self.ep.upload);
        let res = self
            .send(Cost::Send, |h, tok| {
                h.post(&url)
                    .bearer_auth(tok)
                    .header(reqwest::header::CONTENT_TYPE, content_type.clone())
                    .body(body.clone())
            })
            .await?;
        res.json()
            .await
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }
}
