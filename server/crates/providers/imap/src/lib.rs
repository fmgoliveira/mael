//! IMAP/SMTP provider adapter for Mael.
//!
//! [`ImapAdapter`] implements `mael_sync::adapter::ProviderAdapter` for generic IMAP servers
//! (iCloud, Fastmail, self-hosted). It is a dumb transport: threading, categories and storage
//! live in `mael-sync`.

mod adapter;
mod config;
mod factory;
mod mutf7;
mod smtp;
pub mod stream;

pub use adapter::ImapAdapter;
pub use config::ImapConfig;
pub use factory::ImapFactory;

/// Tries the IMAP and SMTP logins of an account that is not saved yet. Returns a short summary
/// on success (the IMAP mailbox count); on failure the provider error says which server refused.
pub async fn test_connection(cfg: ImapConfig) -> Result<String, mael_sync::adapter::ProviderError> {
    use mael_sync::adapter::ProviderAdapter;
    let smtp_cfg = cfg.clone();
    let mut adapter = ImapAdapter::new(cfg);
    adapter.connect().await.map_err(|e| prefix("IMAP", e))?;
    let n = adapter
        .list_mailboxes()
        .await
        .map_err(|e| prefix("IMAP", e))?
        .len();
    smtp::check(&smtp_cfg)
        .await
        .map_err(|e| prefix("SMTP", e))?;
    Ok(format!("IMAP and SMTP logins work ({n} folders)"))
}

fn prefix(server: &str, e: mael_sync::adapter::ProviderError) -> mael_sync::adapter::ProviderError {
    use mael_sync::adapter::ProviderError as E;
    match e {
        E::Auth(m) => E::Auth(format!("{server}: {m}")),
        E::Offline(m) => E::Offline(format!("{server}: {m}")),
        E::Rejected(m) => E::Rejected(format!("{server}: {m}")),
        E::Protocol(m) => E::Protocol(format!("{server}: {m}")),
        other => other,
    }
}
