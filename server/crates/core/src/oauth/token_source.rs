//! Access tokens for provider adapters: cached in memory, refreshed on demand, rotated refresh
//! tokens written back to the encrypted secret store.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use mael_store::Store;
use tokio::sync::Mutex;

use super::{OAuthClient, OAuthError, OAuthProvider};
use crate::crypto::MasterKey;
use crate::secrets::put_secret;

/// Secret kind holding the OAuth refresh token.
pub const REFRESH_SECRET: &str = "refresh_token";

/// Where a rotated refresh token goes.
#[async_trait]
pub trait RefreshTokenStore: Send + Sync {
    /// Persists the new refresh token. Failures are logged by the caller and do not fail the
    /// request that triggered the refresh: the old token usually keeps working.
    async fn save(&self, refresh_token: &str) -> Result<(), String>;
}

/// [`RefreshTokenStore`] writing into `account_secret`, sealed with the master key.
pub struct DbTokenStore {
    /// Database.
    pub store: Store,
    /// Master key.
    pub key: MasterKey,
    /// Owner of the account.
    pub user_id: String,
    /// The account.
    pub account_id: String,
}

#[async_trait]
impl RefreshTokenStore for DbTokenStore {
    async fn save(&self, refresh_token: &str) -> Result<(), String> {
        let mut conn = self
            .store
            .pool()
            .acquire()
            .await
            .map_err(|e| e.to_string())?;
        put_secret(
            &mut conn,
            &self.key,
            &self.user_id,
            &self.account_id,
            REFRESH_SECRET,
            refresh_token.as_bytes(),
        )
        .await
        .map_err(|e| e.to_string())
    }
}

struct Cached {
    access: String,
    valid_until: Instant,
}

/// Hands out valid access tokens for one account. Cheap to clone.
#[derive(Clone)]
pub struct TokenSource {
    inner: Arc<Inner>,
}

struct Inner {
    client: OAuthClient,
    provider: OAuthProvider,
    refresh_token: Mutex<String>,
    cached: Mutex<Option<Cached>>,
    store: Arc<dyn RefreshTokenStore>,
}

/// Refresh this long before the token expires.
const EARLY: Duration = Duration::from_secs(60);

impl TokenSource {
    /// Creates a source from the stored refresh token.
    pub fn new(
        client: OAuthClient,
        provider: OAuthProvider,
        refresh_token: String,
        store: Arc<dyn RefreshTokenStore>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                client,
                provider,
                refresh_token: Mutex::new(refresh_token),
                cached: Mutex::new(None),
                store,
            }),
        }
    }

    /// The HTTP client to use for API calls.
    pub fn http(&self) -> &reqwest::Client {
        self.inner.client.http()
    }

    /// A valid access token, refreshing when needed. Concurrent callers share one refresh.
    pub async fn access_token(&self) -> Result<String, OAuthError> {
        let mut cached = self.inner.cached.lock().await;
        if let Some(c) = cached.as_ref() {
            if Instant::now() + EARLY < c.valid_until {
                return Ok(c.access.clone());
            }
        }
        let mut refresh = self.inner.refresh_token.lock().await;
        let tokens = self
            .inner
            .client
            .refresh(self.inner.provider, &refresh)
            .await?;
        if let Some(new) = &tokens.refresh_token {
            if new != &*refresh {
                // Microsoft rotates refresh tokens: losing the new one would end the session.
                if let Err(e) = self.inner.store.save(new).await {
                    tracing::error!(error = %e, "could not store the rotated refresh token");
                }
                *refresh = new.clone();
            }
        }
        *cached = Some(Cached {
            access: tokens.access_token.clone(),
            valid_until: Instant::now() + tokens.expires_in,
        });
        Ok(tokens.access_token)
    }

    /// Forgets the cached access token (after the API answered 401).
    pub async fn invalidate(&self) {
        *self.inner.cached.lock().await = None;
    }
}
