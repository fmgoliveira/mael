use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Timestamp;

/// Kind of client a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Platform {
    /// Browser.
    Web,
    /// Windows desktop app.
    Windows,
    /// Android app.
    Android,
}

/// Body of `POST /api/v1/auth/login`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LoginRequest {
    /// Account email.
    pub email: String,
    /// Account password.
    pub password: String,
    /// Current six-digit authenticator code.
    pub totp: String,
    /// Human name of this device, shown in the device list.
    pub device_name: String,
    /// Client kind.
    pub platform: Platform,
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("email", &self.email)
            .field("device_name", &self.device_name)
            .field("platform", &self.platform)
            .finish_non_exhaustive()
    }
}

/// Response of login and refresh.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TokenPair {
    /// Short-lived bearer token for API calls.
    pub access_token: String,
    /// Seconds until the access token expires.
    pub access_expires_in: u32,
    /// Rotating refresh token. Each refresh returns a new one; reusing an old one revokes the device.
    pub refresh_token: String,
    /// The device this session belongs to.
    pub device_id: String,
}

impl std::fmt::Debug for TokenPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenPair")
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

/// Body of `POST /api/v1/auth/refresh`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RefreshRequest {
    /// The current refresh token.
    pub refresh_token: String,
}

impl std::fmt::Debug for RefreshRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RefreshRequest { .. }")
    }
}

/// One signed-in device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Device {
    /// Device id.
    pub id: String,
    /// Name given at login.
    pub name: String,
    /// Client kind.
    pub platform: Platform,
    /// When the device first signed in.
    pub created_at: Timestamp,
    /// Last authenticated request, if any.
    pub last_seen_at: Option<Timestamp>,
    /// Whether this is the device making the request.
    pub current: bool,
}

/// Generic error body for all non-2xx API responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ApiError {
    /// Stable machine-readable code, e.g. `invalid_credentials`, `rate_limited`, `unauthorized`.
    pub code: String,
    /// Short human-readable message. Never contains secrets or mail content.
    pub message: String,
    /// Seconds to wait before retrying, for `rate_limited`.
    pub retry_after: Option<u32>,
}

/// First message a client sends on `WS /api/v1/events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EventsAuth {
    /// Current access token.
    pub token: String,
}

/// Body of `PUT /api/v1/push/token`: the push registration token of this device.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushTokenRequest {
    /// FCM registration token issued by Firebase to this app install.
    pub token: String,
}

impl std::fmt::Debug for PushTokenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushTokenRequest").finish_non_exhaustive()
    }
}

/// Response of `GET /api/v1/push/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushStatus {
    /// The server has Firebase credentials (`MAEL_FCM_CREDENTIALS`).
    pub enabled: bool,
    /// This device has registered a push token.
    pub registered: bool,
}
