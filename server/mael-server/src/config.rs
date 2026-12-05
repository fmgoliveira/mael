//! Server configuration, read once from environment variables at start-up.
//!
//! Every variable is documented in `deploy/.env.example`. Validation errors name the
//! variable and say what is wrong so a misconfigured container fails with a readable log line.

use std::net::SocketAddr;

use mael_core::crypto::MasterKey;
use std::path::PathBuf;

/// How log lines are rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Human-readable, for terminals.
    Pretty,
    /// One JSON object per line, for log collectors.
    Json,
}

/// Validated server configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address the HTTP listener binds to (`MAEL_BIND`).
    pub bind: SocketAddr,
    /// Directory holding the database and blob store (`MAEL_DATA_DIR`).
    pub data_dir: PathBuf,
    /// Public HTTPS URL clients and OAuth redirects use (`MAEL_PUBLIC_URL`).
    pub public_url: Option<String>,
    /// Master key sealing secrets at rest (`MAEL_MASTER_KEY`, base64 of 32 bytes). Never logged.
    pub master_key: MasterKey,
    /// `tracing` filter directive (`MAEL_LOG`).
    pub log_filter: String,
    /// Log output format (`MAEL_LOG_FORMAT`).
    pub log_format: LogFormat,
    /// Whether `X-Forwarded-*` headers are trusted (`MAEL_TRUST_PROXY`).
    pub trust_proxy: bool,
}

/// A configuration problem, phrased for the operator.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    /// A required variable is not set.
    #[error("{0} is required but not set (see deploy/.env.example)")]
    Missing(&'static str),
    /// A variable is set to something unusable.
    #[error("{var} is invalid: {reason}")]
    Invalid {
        /// Variable name.
        var: &'static str,
        /// What is wrong with it.
        reason: String,
    },
}

impl Config {
    /// Reads the configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the configuration through `lookup`, which makes tests independent of the real environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |name: &str| lookup(name).filter(|v| !v.trim().is_empty());

        let bind_raw = get("MAEL_BIND").unwrap_or_else(|| "127.0.0.1:8080".into());
        let bind = bind_raw.parse().map_err(|e| ConfigError::Invalid {
            var: "MAEL_BIND",
            reason: format!("`{bind_raw}` is not a host:port address ({e})"),
        })?;

        let data_dir = PathBuf::from(get("MAEL_DATA_DIR").unwrap_or_else(|| "/data".into()));

        let public_url = match get("MAEL_PUBLIC_URL") {
            Some(url) => {
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Err(ConfigError::Invalid {
                        var: "MAEL_PUBLIC_URL",
                        reason: "must start with https:// (or http:// for local testing)".into(),
                    });
                }
                Some(url.trim_end_matches('/').to_owned())
            }
            None => None,
        };

        let master_key = get("MAEL_MASTER_KEY").ok_or(ConfigError::Missing("MAEL_MASTER_KEY"))?;
        let master_key = MasterKey::from_base64(&master_key).map_err(|e| ConfigError::Invalid {
            var: "MAEL_MASTER_KEY",
            reason: e.to_string(),
        })?;

        let log_format = match get("MAEL_LOG_FORMAT").as_deref() {
            None | Some("pretty") => LogFormat::Pretty,
            Some("json") => LogFormat::Json,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    var: "MAEL_LOG_FORMAT",
                    reason: format!("`{other}` is not `pretty` or `json`"),
                })
            }
        };

        let trust_proxy = match get("MAEL_TRUST_PROXY").as_deref() {
            None | Some("false") | Some("0") => false,
            Some("true") | Some("1") => true,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    var: "MAEL_TRUST_PROXY",
                    reason: format!("`{other}` is not `true` or `false`"),
                })
            }
        };

        Ok(Self {
            bind,
            data_dir,
            public_url,
            master_key,
            log_filter: get("MAEL_LOG").unwrap_or_else(|| "info".into()),
            log_format,
            trust_proxy,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Base64 of 32 zero bytes.
    const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

    fn cfg(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults_apply() {
        let c = cfg(&[("MAEL_MASTER_KEY", KEY)]).unwrap();
        assert_eq!(c.bind.to_string(), "127.0.0.1:8080");
        assert_eq!(c.data_dir, PathBuf::from("/data"));
        assert_eq!(c.log_filter, "info");
        assert!(!c.trust_proxy);
        assert_eq!(c.log_format, LogFormat::Pretty);
    }

    #[test]
    fn missing_master_key_is_readable() {
        let err = cfg(&[]).unwrap_err();
        assert_eq!(err, ConfigError::Missing("MAEL_MASTER_KEY"));
        assert!(err.to_string().contains("MAEL_MASTER_KEY is required"));
    }

    #[test]
    fn short_master_key_is_rejected_with_hint() {
        let err = cfg(&[("MAEL_MASTER_KEY", "abc")]).unwrap_err();
        assert!(err.to_string().contains("openssl rand -base64 32"), "{err}");
    }

    #[test]
    fn blank_master_key_counts_as_missing() {
        assert_eq!(
            cfg(&[("MAEL_MASTER_KEY", "  ")]).unwrap_err(),
            ConfigError::Missing("MAEL_MASTER_KEY")
        );
    }

    #[test]
    fn rejects_bad_values() {
        let key = ("MAEL_MASTER_KEY", KEY);
        assert!(cfg(&[key, ("MAEL_BIND", "nope")]).is_err());
        assert!(cfg(&[key, ("MAEL_TRUST_PROXY", "maybe")]).is_err());
        assert!(cfg(&[key, ("MAEL_LOG_FORMAT", "xml")]).is_err());
        assert!(cfg(&[key, ("MAEL_PUBLIC_URL", "mail.example.com")]).is_err());
    }

    #[test]
    fn public_url_loses_trailing_slash() {
        let c = cfg(&[
            ("MAEL_MASTER_KEY", KEY),
            ("MAEL_PUBLIC_URL", "https://mail.example.com/"),
            ("MAEL_TRUST_PROXY", "true"),
        ])
        .unwrap();
        assert_eq!(c.public_url.as_deref(), Some("https://mail.example.com"));
        assert!(c.trust_proxy);
    }
}
