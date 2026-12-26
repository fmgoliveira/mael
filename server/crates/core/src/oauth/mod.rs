//! OAuth 2.0 (authorization code + PKCE) for Google and Microsoft accounts.
//!
//! Hand-written on `reqwest` instead of an OAuth crate: the flow is a redirect plus two form
//! posts. Refresh tokens are sealed in `account_secret`; access tokens live in memory only and
//! are refreshed a minute before they expire. A revoked refresh token surfaces as
//! [`OAuthError::Revoked`], which the sync layer turns into the `auth_error` account status.

mod token_source;

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub use token_source::{DbTokenStore, RefreshTokenStore, TokenCache, TokenSource, REFRESH_SECRET};

/// The two supported identity providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OAuthProvider {
    /// Google (Gmail API).
    Google,
    /// Microsoft identity platform (Graph).
    Microsoft,
}

impl OAuthProvider {
    /// Parses the `:provider` path segment (`google` or `microsoft`).
    pub fn from_slug(s: &str) -> Option<Self> {
        match s {
            "google" => Some(Self::Google),
            "microsoft" => Some(Self::Microsoft),
            _ => None,
        }
    }

    /// The path segment.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
        }
    }

    /// The Mael provider family accounts of this identity use.
    pub fn account_provider(self) -> mael_proto::Provider {
        match self {
            Self::Google => mael_proto::Provider::Gmail,
            Self::Microsoft => mael_proto::Provider::Graph,
        }
    }
}

/// Client credentials of one registered app.
#[derive(Clone)]
pub struct ClientCredentials {
    /// Application (client) id.
    pub client_id: String,
    /// Client secret. Never logged.
    pub client_secret: String,
}

impl std::fmt::Debug for ClientCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientCredentials")
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

/// URLs of the identity providers; overridable so tests can point at a mock server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// Google consent page.
    pub google_auth: String,
    /// Google token endpoint.
    pub google_token: String,
    /// Google userinfo endpoint.
    pub google_userinfo: String,
    /// Microsoft consent page.
    pub microsoft_auth: String,
    /// Microsoft token endpoint.
    pub microsoft_token: String,
    /// Microsoft Graph profile endpoint.
    pub microsoft_me: String,
}

impl Endpoints {
    /// The real endpoints. `tenant` is `common`, `organizations`, `consumers` or a tenant id.
    pub fn production(tenant: &str) -> Self {
        Self {
            google_auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            google_token: "https://oauth2.googleapis.com/token".into(),
            google_userinfo: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            microsoft_auth: format!(
                "https://login.microsoftonline.com/{tenant}/oauth2/v2.0/authorize"
            ),
            microsoft_token: format!(
                "https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token"
            ),
            microsoft_me: "https://graph.microsoft.com/v1.0/me".into(),
        }
    }
}

const GOOGLE_SCOPES: &[&str] = &[
    "openid",
    "email",
    "profile",
    "https://mail.google.com/",
    "https://www.googleapis.com/auth/contacts.readonly",
    // Read-only calendar: events and the list of calendars (agenda, conflicts, free slots).
    "https://www.googleapis.com/auth/calendar.events.readonly",
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
];

const MICROSOFT_SCOPES: &[&str] = &[
    "offline_access",
    "openid",
    "email",
    "profile",
    "https://graph.microsoft.com/User.Read",
    "https://graph.microsoft.com/Mail.ReadWrite",
    "https://graph.microsoft.com/Mail.Send",
    "https://graph.microsoft.com/MailboxSettings.Read",
    "https://graph.microsoft.com/Contacts.Read",
    "https://graph.microsoft.com/Calendars.Read",
    "https://graph.microsoft.com/User.ReadBasic.All",
];

/// Why an OAuth call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OAuthError {
    /// The refresh token was revoked or expired (`invalid_grant`): the user must sign in again.
    #[error("access was revoked or expired: {0}")]
    Revoked(String),
    /// The provider rejected the request (bad code, wrong client secret, ...).
    #[error("the provider refused: {0}")]
    Rejected(String),
    /// Network trouble or a 5xx; retry later.
    #[error("cannot reach the provider: {0}")]
    Unreachable(String),
}

/// Tokens returned by the token endpoint.
#[derive(Clone)]
pub struct Tokens {
    /// Short-lived bearer token for API calls.
    pub access_token: String,
    /// Long-lived token; absent on refreshes that do not rotate it.
    pub refresh_token: Option<String>,
    /// Lifetime of the access token.
    pub expires_in: Duration,
    /// Scopes the provider granted (space separated), when it says.
    pub scope: Option<String>,
}

impl Tokens {
    /// Whether the grant includes read access to the calendar. `None` when the provider did not
    /// list the granted scopes.
    pub fn grants_calendar(&self) -> Option<bool> {
        let scope = self.scope.as_deref()?.to_ascii_lowercase();
        Some(scope.contains("calendar.events.readonly") || scope.contains("calendars.read"))
    }
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens { .. }")
    }
}

/// Who signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Primary email address.
    pub email: String,
    /// Display name, if the provider has one.
    pub name: Option<String>,
}

/// PKCE verifier and its S256 challenge.
pub fn pkce() -> (String, String) {
    let bytes: [u8; 48] = rand::random();
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// A random URL-safe token for the `state` parameter.
pub fn random_state() -> String {
    let bytes: [u8; 32] = rand::random();
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Talks to the identity providers.
#[derive(Clone)]
pub struct OAuthClient {
    http: reqwest::Client,
    google: Option<ClientCredentials>,
    microsoft: Option<ClientCredentials>,
    endpoints: Endpoints,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct TokenErrorBody {
    error: Option<String>,
    error_description: Option<String>,
}

impl OAuthClient {
    /// Creates a client. A provider without credentials is simply "not configured".
    pub fn new(
        http: reqwest::Client,
        google: Option<ClientCredentials>,
        microsoft: Option<ClientCredentials>,
        endpoints: Endpoints,
    ) -> Self {
        Self {
            http,
            google,
            microsoft,
            endpoints,
        }
    }

    /// The HTTP client (shared with the provider adapters).
    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Whether credentials for `p` are configured.
    pub fn is_configured(&self, p: OAuthProvider) -> bool {
        self.creds(p).is_some()
    }

    fn creds(&self, p: OAuthProvider) -> Option<&ClientCredentials> {
        match p {
            OAuthProvider::Google => self.google.as_ref(),
            OAuthProvider::Microsoft => self.microsoft.as_ref(),
        }
    }

    fn token_url(&self, p: OAuthProvider) -> &str {
        match p {
            OAuthProvider::Google => &self.endpoints.google_token,
            OAuthProvider::Microsoft => &self.endpoints.microsoft_token,
        }
    }

    /// The consent URL to send the browser to. `login_hint` pre-selects the account when
    /// reconnecting.
    pub fn authorize_url(
        &self,
        p: OAuthProvider,
        redirect_uri: &str,
        state: &str,
        challenge: &str,
        login_hint: Option<&str>,
    ) -> Result<String, OAuthError> {
        let creds = self.creds(p).ok_or_else(|| {
            OAuthError::Rejected(format!("{} sign-in is not configured", p.slug()))
        })?;
        let (base, scopes) = match p {
            OAuthProvider::Google => (&self.endpoints.google_auth, GOOGLE_SCOPES),
            OAuthProvider::Microsoft => (&self.endpoints.microsoft_auth, MICROSOFT_SCOPES),
        };
        let mut url = reqwest::Url::parse(base)
            .map_err(|e| OAuthError::Rejected(format!("bad authorize URL: {e}")))?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("client_id", &creds.client_id)
                .append_pair("redirect_uri", redirect_uri)
                .append_pair("response_type", "code")
                .append_pair("scope", &scopes.join(" "))
                .append_pair("state", state)
                .append_pair("code_challenge", challenge)
                .append_pair("code_challenge_method", "S256");
            match p {
                // `consent` makes Google return a refresh token every time, also when the user
                // connects the same account a second time.
                OAuthProvider::Google => {
                    q.append_pair("access_type", "offline")
                        .append_pair("prompt", "consent");
                }
                OAuthProvider::Microsoft => {
                    q.append_pair("response_mode", "query")
                        .append_pair("prompt", "select_account");
                }
            }
            if let Some(h) = login_hint {
                q.append_pair("login_hint", h);
            }
        }
        Ok(url.into())
    }

    /// Trades the authorization code for tokens.
    pub async fn exchange_code(
        &self,
        p: OAuthProvider,
        code: &str,
        verifier: &str,
        redirect_uri: &str,
    ) -> Result<Tokens, OAuthError> {
        let creds = self
            .creds(p)
            .ok_or_else(|| OAuthError::Rejected("sign-in is not configured".into()))?;
        self.token_request(
            p,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect_uri),
                ("client_id", &creds.client_id),
                ("client_secret", &creds.client_secret),
            ],
        )
        .await
    }

    /// Gets a fresh access token from a refresh token.
    pub async fn refresh(
        &self,
        p: OAuthProvider,
        refresh_token: &str,
    ) -> Result<Tokens, OAuthError> {
        let creds = self
            .creds(p)
            .ok_or_else(|| OAuthError::Rejected("sign-in is not configured".into()))?;
        self.token_request(
            p,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", &creds.client_id),
                ("client_secret", &creds.client_secret),
            ],
        )
        .await
    }

    async fn token_request(
        &self,
        p: OAuthProvider,
        form: &[(&str, &str)],
    ) -> Result<Tokens, OAuthError> {
        let res = self
            .http
            .post(self.token_url(p))
            .form(form)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| OAuthError::Unreachable(e.without_url().to_string()))?;
        let status = res.status();
        if status.is_success() {
            let t: TokenResponse = res
                .json()
                .await
                .map_err(|e| OAuthError::Unreachable(format!("unreadable token response: {e}")))?;
            return Ok(Tokens {
                access_token: t.access_token,
                refresh_token: t.refresh_token,
                expires_in: Duration::from_secs(t.expires_in.unwrap_or(3600)),
                scope: t.scope,
            });
        }
        let body: TokenErrorBody = res.json().await.unwrap_or(TokenErrorBody {
            error: None,
            error_description: None,
        });
        let code = body.error.unwrap_or_default();
        let detail = body
            .error_description
            .map(|d| d.lines().next().unwrap_or_default().to_owned())
            .unwrap_or_else(|| code.clone());
        if status.is_server_error() || status.as_u16() == 429 {
            return Err(OAuthError::Unreachable(format!("{status}: {detail}")));
        }
        match code.as_str() {
            // The user revoked access, changed the password, or the token expired.
            "invalid_grant" | "interaction_required" | "consent_required" | "login_required" => {
                Err(OAuthError::Revoked(detail))
            }
            _ => Err(OAuthError::Rejected(format!("{status}: {detail}"))),
        }
    }

    /// Looks up who the access token belongs to.
    pub async fn profile(
        &self,
        p: OAuthProvider,
        access_token: &str,
    ) -> Result<Profile, OAuthError> {
        let url = match p {
            OAuthProvider::Google => &self.endpoints.google_userinfo,
            OAuthProvider::Microsoft => &self.endpoints.microsoft_me,
        };
        let res = self
            .http
            .get(url)
            .bearer_auth(access_token)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| OAuthError::Unreachable(e.without_url().to_string()))?;
        if !res.status().is_success() {
            return Err(OAuthError::Rejected(format!(
                "profile lookup failed: {}",
                res.status()
            )));
        }
        let v: serde_json::Value = res
            .json()
            .await
            .map_err(|e| OAuthError::Unreachable(format!("unreadable profile: {e}")))?;
        let (email, name) = match p {
            OAuthProvider::Google => (v["email"].as_str(), v["name"].as_str()),
            OAuthProvider::Microsoft => (
                v["mail"]
                    .as_str()
                    .filter(|m| !m.is_empty())
                    .or_else(|| v["userPrincipalName"].as_str()),
                v["displayName"].as_str(),
            ),
        };
        let email = email.filter(|e| e.contains('@')).ok_or_else(|| {
            OAuthError::Rejected("the provider did not return an email address".into())
        })?;
        Ok(Profile {
            email: email.to_owned(),
            name: name.filter(|n| !n.trim().is_empty()).map(str::to_owned),
        })
    }
}

#[cfg(test)]
mod tests;
