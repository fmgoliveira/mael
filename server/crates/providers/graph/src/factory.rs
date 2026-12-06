//! Creates [`GraphAdapter`]s for stored accounts.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_core::oauth::{
    DbTokenStore, OAuthClient, OAuthProvider, TokenCache, TokenSource, REFRESH_SECRET,
};
use mael_store::accounts::AccountRecord;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use mael_sync::supervisor::AdapterFactory;

use crate::adapter::GraphAdapter;
use crate::api::{Client, Endpoints, Tuning};

/// [`AdapterFactory`] for Microsoft accounts.
pub struct GraphFactory {
    /// OAuth client holding the Microsoft app credentials.
    pub oauth: OAuthClient,
    /// Database (rotated refresh tokens are written back).
    pub store: Store,
    /// Master key.
    pub key: MasterKey,
    /// API endpoints.
    pub endpoints: Endpoints,
    /// Rate and retry settings.
    pub tuning: Tuning,
    /// Access tokens kept between calls.
    pub tokens: TokenCache,
}

impl GraphFactory {
    /// A factory for production use.
    pub fn new(oauth: OAuthClient, store: Store, key: MasterKey) -> Self {
        Self {
            oauth,
            store,
            key,
            endpoints: Endpoints::production(),
            tuning: Tuning::default(),
            tokens: TokenCache::default(),
        }
    }
}

#[async_trait]
impl AdapterFactory for GraphFactory {
    async fn create(
        &self,
        account: &AccountRecord,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        let refresh = secrets
            .get(REFRESH_SECRET)
            .and_then(|s| String::from_utf8(s.clone()).ok())
            .ok_or_else(|| {
                ProviderError::Auth("no Microsoft sign-in stored; reconnect the account".into())
            })?;
        if !self.oauth.is_configured(OAuthProvider::Microsoft) {
            return Err(ProviderError::Auth(
                "Microsoft sign-in is not configured on this server".into(),
            ));
        }
        let tokens = self
            .tokens
            .get_or_create(&account.id, &refresh.clone(), || {
                TokenSource::new(
                    self.oauth.clone(),
                    OAuthProvider::Microsoft,
                    refresh,
                    Arc::new(DbTokenStore {
                        store: self.store.clone(),
                        key: self.key.clone(),
                        user_id: account.user_id.clone(),
                        account_id: account.id.clone(),
                    }),
                )
            });
        let client = Client::new(tokens, self.endpoints.clone(), self.tuning);
        Ok(Box::new(GraphAdapter::new(client)))
    }
}
