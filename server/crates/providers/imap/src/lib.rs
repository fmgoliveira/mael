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
