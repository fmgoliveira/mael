//! Creates [`GmailAdapter`]s for stored accounts.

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

use crate::adapter::GmailAdapter;
use crate::api::{Budget, Client, Endpoints, Tuning};

/// [`AdapterFactory`] for Gmail accounts.
pub struct GmailFactory {
    /// OAuth client holding the Google app credentials.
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
    /// Rate budget per account, shared by every adapter opened for it.
    budgets: std::sync::Mutex<HashMap<String, Budget>>,
}

impl GmailFactory {
    /// A factory for production use.
    pub fn new(oauth: OAuthClient, store: Store, key: MasterKey) -> Self {
        Self {
            oauth,
            store,
            key,
            endpoints: Endpoints::production(),
            tuning: Tuning::default(),
            tokens: TokenCache::default(),
            budgets: Default::default(),
        }
    }
}

#[async_trait]
impl AdapterFactory for GmailFactory {
    async fn create(
        &self,
        account: &AccountRecord,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        let refresh = secrets
            .get(REFRESH_SECRET)
            .and_then(|s| String::from_utf8(s.clone()).ok())
            .ok_or_else(|| {
                ProviderError::Auth("no Google sign-in stored; reconnect the account".into())
            })?;
        if !self.oauth.is_configured(OAuthProvider::Google) {
            return Err(ProviderError::Auth(
                "Google sign-in is not configured on this server".into(),
            ));
        }
        let tokens = self
            .tokens
            .get_or_create(&account.id, &refresh.clone(), || {
                TokenSource::new(
                    self.oauth.clone(),
                    OAuthProvider::Google,
                    refresh,
                    Arc::new(DbTokenStore {
                        store: self.store.clone(),
                        key: self.key.clone(),
                        user_id: account.user_id.clone(),
                        account_id: account.id.clone(),
                    }),
                )
            });
        let budget = self
            .budgets
            .lock()
            .expect("budget map")
            .entry(account.id.clone())
            .or_insert_with(|| Budget::new(self.tuning))
            .clone();
        let client = Client::with_budget(tokens, self.endpoints.clone(), self.tuning, budget);
        Ok(Box::new(GmailAdapter::new(client)))
    }
}
