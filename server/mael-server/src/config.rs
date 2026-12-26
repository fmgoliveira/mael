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
    /// Origins allowed to call the API from another origin (`MAEL_CORS_ORIGINS`, comma-separated).
    /// Empty by default: the web UI is served by this server and needs none. The Windows app's
    /// webview is a different origin, so it lists `http://tauri.localhost` and `tauri://localhost`.
    pub cors_origins: Vec<String>,
    /// Master key sealing secrets at rest (`MAEL_MASTER_KEY`, base64 of 32 bytes). Never logged.
    pub master_key: MasterKey,
    /// `tracing` filter directive (`MAEL_LOG`).
    pub log_filter: String,
    /// Log output format (`MAEL_LOG_FORMAT`).
    pub log_format: LogFormat,
    /// Whether `X-Forwarded-*` headers are trusted (`MAEL_TRUST_PROXY`).
    pub trust_proxy: bool,
    /// Google OAuth app (`MAEL_GOOGLE_CLIENT_ID` / `MAEL_GOOGLE_CLIENT_SECRET`), if both are set.
    pub google: Option<(String, String)>,
    /// Microsoft OAuth app (`MAEL_MS_CLIENT_ID` / `MAEL_MS_CLIENT_SECRET`), if both are set.
    pub microsoft: Option<(String, String)>,
    /// Microsoft tenant (`MAEL_MS_TENANT`): `common` (default), `organizations`, `consumers` or a tenant id.
    pub ms_tenant: String,
    /// Firebase service-account key file for push (`MAEL_FCM_CREDENTIALS`). Push is off when unset.
    pub fcm_credentials: Option<PathBuf>,
    /// Largest file that can be shared by link (`MAEL_SHARE_MAX_FILE`, bytes, default 1 GB).
    pub share_max_file: u64,
    /// Most the links that still work may host in total (`MAEL_SHARE_MAX_TOTAL`, bytes, default 5 GB).
    pub share_max_total: u64,
}

/// Default of `MAEL_SHARE_MAX_FILE`.
pub const DEFAULT_SHARE_MAX_FILE: u64 = 1024 * 1024 * 1024;
/// Default of `MAEL_SHARE_MAX_TOTAL`.
pub const DEFAULT_SHARE_MAX_TOTAL: u64 = 5 * 1024 * 1024 * 1024;

/// Parses a size such as `5368709120`, `500M` or `5G` (powers of 1024).
fn parse_size(var: &'static str, v: &str) -> Result<u64, ConfigError> {
    let t = v.trim();
    let (digits, mult) = match t.chars().last() {
        Some('k' | 'K') => (&t[..t.len() - 1], 1024),
        Some('m' | 'M') => (&t[..t.len() - 1], 1024 * 1024),
        Some('g' | 'G') => (&t[..t.len() - 1], 1024 * 1024 * 1024),
        _ => (t, 1),
    };
    digits
        .trim()
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(mult))
        .filter(|n| *n > 0)
        .ok_or_else(|| ConfigError::Invalid {
            var,
            reason: format!("`{v}` is not a size like 500M or 5G"),
        })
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

        let mut cors_origins = Vec::new();
        for origin in get("MAEL_CORS_ORIGINS")
            .iter()
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .filter(|o| !o.is_empty())
        {
            // An origin is scheme://host[:port] with no path; `*` is refused on purpose, the API is
            // reached with a bearer token and should only be callable from places you name.
            let ok = origin.contains("://")
                && !origin.ends_with('/')
                && origin.matches("://").count() == 1
                && !origin.contains('*')
                && !origin.contains(char::is_whitespace);
            if !ok {
                return Err(ConfigError::Invalid {
                    var: "MAEL_CORS_ORIGINS",
                    reason: format!("`{origin}` is not an origin like https://app.example.com"),
                });
            }
            cors_origins.push(origin.to_owned());
        }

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

        let pair = |id: &'static str, secret: &'static str| match (get(id), get(secret)) {
            (Some(i), Some(s)) => Ok(Some((i, s))),
            (None, None) => Ok(None),
            (Some(_), None) => Err(ConfigError::Missing(secret)),
            (None, Some(_)) => Err(ConfigError::Missing(id)),
        };
        let google = pair("MAEL_GOOGLE_CLIENT_ID", "MAEL_GOOGLE_CLIENT_SECRET")?;
        let microsoft = pair("MAEL_MS_CLIENT_ID", "MAEL_MS_CLIENT_SECRET")?;
        let ms_tenant = get("MAEL_MS_TENANT").unwrap_or_else(|| "common".into());
        if !ms_tenant
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        {
            return Err(ConfigError::Invalid {
                var: "MAEL_MS_TENANT",
                reason: "must be `common`, `organizations`, `consumers` or a tenant id".into(),
            });
        }

        Ok(Self {
            bind,
            data_dir,
            public_url,
            cors_origins,
            master_key,
            log_filter: get("MAEL_LOG").unwrap_or_else(|| "info,html5ever=error".into()),
            log_format,
            trust_proxy,
            google,
            microsoft,
            ms_tenant,
            fcm_credentials: get("MAEL_FCM_CREDENTIALS")
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from),
            share_max_file: match get("MAEL_SHARE_MAX_FILE") {
                Some(v) => parse_size("MAEL_SHARE_MAX_FILE", &v)?,
                None => DEFAULT_SHARE_MAX_FILE,
            },
            share_max_total: match get("MAEL_SHARE_MAX_TOTAL") {
                Some(v) => parse_size("MAEL_SHARE_MAX_TOTAL", &v)?,
                None => DEFAULT_SHARE_MAX_TOTAL,
            },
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
    fn fcm_credentials_are_optional() {
        let c = cfg(&[("MAEL_MASTER_KEY", KEY)]).unwrap();
        assert!(c.fcm_credentials.is_none());
        let c = cfg(&[
            ("MAEL_MASTER_KEY", KEY),
            ("MAEL_FCM_CREDENTIALS", "/run/secrets/fcm.json"),
        ])
        .unwrap();
        assert_eq!(
            c.fcm_credentials.unwrap().to_str(),
            Some("/run/secrets/fcm.json")
        );
        let c = cfg(&[("MAEL_MASTER_KEY", KEY), ("MAEL_FCM_CREDENTIALS", " ")]).unwrap();
        assert!(c.fcm_credentials.is_none());
    }

    #[test]
    fn defaults_apply() {
        let c = cfg(&[("MAEL_MASTER_KEY", KEY)]).unwrap();
        assert_eq!(c.bind.to_string(), "127.0.0.1:8080");
        assert_eq!(c.data_dir, PathBuf::from("/data"));
        assert_eq!(c.log_filter, "info,html5ever=error");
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
    fn oauth_apps_need_both_halves() {
        let key = ("MAEL_MASTER_KEY", KEY);
        assert!(cfg(&[key]).unwrap().google.is_none());
        let c = cfg(&[
            key,
            ("MAEL_GOOGLE_CLIENT_ID", "id"),
            ("MAEL_GOOGLE_CLIENT_SECRET", "sec"),
            ("MAEL_MS_TENANT", "consumers"),
        ])
        .unwrap();
        assert_eq!(c.google, Some(("id".into(), "sec".into())));
        assert_eq!(c.ms_tenant, "consumers");
        assert_eq!(
            cfg(&[key, ("MAEL_MS_CLIENT_ID", "id")]).unwrap_err(),
            ConfigError::Missing("MAEL_MS_CLIENT_SECRET")
        );
        assert!(cfg(&[key, ("MAEL_MS_TENANT", "a/b")]).is_err());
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
    fn share_limits_have_defaults_and_take_sizes() {
        let c = cfg(&[("MAEL_MASTER_KEY", KEY)]).unwrap();
        assert_eq!(c.share_max_file, 1024 * 1024 * 1024);
        assert_eq!(c.share_max_total, 5 * 1024 * 1024 * 1024);
        let c = cfg(&[
            ("MAEL_MASTER_KEY", KEY),
            ("MAEL_SHARE_MAX_FILE", "500M"),
            ("MAEL_SHARE_MAX_TOTAL", "2g"),
        ])
        .unwrap();
        assert_eq!(c.share_max_file, 500 * 1024 * 1024);
        assert_eq!(c.share_max_total, 2 * 1024 * 1024 * 1024);
        for bad in ["0", "-1", "abc", "5T"] {
            assert!(
                cfg(&[("MAEL_MASTER_KEY", KEY), ("MAEL_SHARE_MAX_FILE", bad)]).is_err(),
                "{bad}"
            );
        }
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

    #[test]
    fn cors_origins_are_parsed_and_validated() {
        let with = |v: &str| cfg(&[("MAEL_MASTER_KEY", KEY), ("MAEL_CORS_ORIGINS", v)]);
        let ok = with("http://tauri.localhost, tauri://localhost ,").unwrap();
        assert_eq!(
            ok.cors_origins,
            ["http://tauri.localhost", "tauri://localhost"]
        );
        assert!(cfg(&[("MAEL_MASTER_KEY", KEY)])
            .unwrap()
            .cors_origins
            .is_empty());
        for bad in [
            "*",
            "https://x.io/",
            "x.io",
            "https://*.x.io",
            "https://a.io https://b.io",
        ] {
            assert!(with(bad).is_err(), "{bad}");
        }
    }
}
