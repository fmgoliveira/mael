//! Owner authentication: password + TOTP, per-device sessions with rotating refresh tokens.
//!
//! * Passwords are hashed with Argon2id; TOTP secrets are sealed with the master key.
//! * Access and refresh tokens are random opaque strings; only their SHA-256 is stored.
//! * Presenting an already-rotated refresh token is treated as theft: the whole device is revoked.
//! * Every failure on the login path returns the same [`AuthError::InvalidCredentials`].

mod limiter;
mod password;
mod service;
mod totp;

pub use limiter::LoginLimiter;
pub use password::{hash_password, verify_password};
pub use service::{AuthContext, AuthError, AuthService, Clock, ACCESS_TTL_SECS, REFRESH_TTL_SECS};
pub use totp::code_at as totp_code_at;
