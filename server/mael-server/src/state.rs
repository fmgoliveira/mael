//! Shared application state handed to every handler.

use std::sync::Arc;

use mael_core::auth::AuthService;
use mael_core::crypto::MasterKey;
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::ops::OpsEngine;
use mael_sync::supervisor::Supervisor;

/// Everything handlers need. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    /// Database.
    pub store: Store,
    /// Content-addressed blobs.
    pub blobs: BlobStore,
    /// Owner authentication.
    pub auth: Arc<AuthService>,
    /// Master key (secret sealing, derived signing keys).
    pub key: MasterKey,
    /// Whether `X-Forwarded-*` headers are trusted.
    pub trust_proxy: bool,
    /// Origins allowed to call the API cross-origin (empty: none).
    pub cors_origins: Vec<String>,
    /// Public URL of the server, when configured.
    pub public_url: Option<String>,
    /// Per-account sync tasks.
    pub supervisor: Supervisor,
    /// OAuth sign-in with Google and Microsoft.
    pub oauth: mael_core::oauth::OAuthClient,
    /// Client operations.
    pub ops: OpsEngine,
    /// Full-text index.
    pub search: std::sync::Arc<mael_search::SearchIndex>,
    /// Keeps the index in step with the database.
    pub indexer: mael_search::indexer::Indexer,
    /// Lets the image proxy contact private addresses (tests only; always false in production).
    pub img_allow_private: bool,
    /// Firebase sender; `None` when `MAEL_FCM_CREDENTIALS` is not set.
    pub push: Option<mael_push::FcmClient>,
    /// Limits and rate limiter of the public download links.
    pub shares: crate::shares::ShareConfig,
}
