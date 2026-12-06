//! Account configuration as stored by the accounts API.

use std::collections::HashMap;

use mael_proto::ConnectionSecurity;
use mael_sync::adapter::ProviderError;
use serde::Deserialize;

/// Settings of one IMAP + SMTP account, with the password opened from the secret store.
#[derive(Clone)]
pub struct ImapConfig {
    /// IMAP host.
    pub host: String,
    /// IMAP port.
    pub port: u16,
    /// IMAP transport security.
    pub security: ConnectionSecurity,
    /// SMTP host.
    pub smtp_host: String,
    /// SMTP port.
    pub smtp_port: u16,
    /// SMTP transport security.
    pub smtp_security: ConnectionSecurity,
    /// Login for both servers.
    pub username: String,
    /// Password or app password.
    pub password: String,
}

// Passwords must never reach logs.
impl std::fmt::Debug for ImapConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImapConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// The stored shape: `ImapSettings` without the password.
#[derive(Deserialize)]
struct Stored {
    imap_host: String,
    imap_port: u16,
    imap_security: ConnectionSecurity,
    smtp_host: String,
    smtp_port: u16,
    smtp_security: ConnectionSecurity,
    username: String,
}

impl ImapConfig {
    /// Builds the configuration from what the user typed in the account form.
    pub fn from_settings(s: &mael_proto::ImapSettings) -> Self {
        Self {
            host: s.imap_host.clone(),
            port: s.imap_port,
            security: s.imap_security,
            smtp_host: s.smtp_host.clone(),
            smtp_port: s.smtp_port,
            smtp_security: s.smtp_security,
            username: s.username.clone(),
            password: s.password.clone(),
        }
    }

    /// Builds the configuration from an account's stored JSON and its decrypted secrets.
    pub fn from_stored(
        config: &serde_json::Value,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Self, ProviderError> {
        let s: Stored = serde_json::from_value(config.clone()).map_err(|e| {
            ProviderError::Protocol(format!("stored account settings invalid: {e}"))
        })?;
        let password = secrets
            .get("password")
            .ok_or_else(|| ProviderError::Auth("no password stored".into()))?;
        let password = String::from_utf8(password.clone())
            .map_err(|_| ProviderError::Auth("stored password is not valid UTF-8".into()))?;
        Ok(Self {
            host: s.imap_host,
            port: s.imap_port,
            security: s.imap_security,
            smtp_host: s.smtp_host,
            smtp_port: s.smtp_port,
            smtp_security: s.smtp_security,
            username: s.username,
            password,
        })
    }
}
