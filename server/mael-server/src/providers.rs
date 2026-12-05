//! Maps accounts to provider adapters.

use std::collections::HashMap;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_core::oauth::OAuthClient;
use mael_gmail::GmailFactory;
use mael_graph::GraphFactory;
use mael_imap::ImapFactory;
use mael_proto::Provider;
use mael_store::accounts::AccountRecord;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use mael_sync::supervisor::AdapterFactory;

/// The production [`AdapterFactory`].
pub struct Providers {
    gmail: GmailFactory,
    graph: GraphFactory,
}

impl Providers {
    /// Builds the factories for all three providers.
    pub fn new(oauth: OAuthClient, store: Store, key: MasterKey) -> Self {
        Self {
            gmail: GmailFactory::new(oauth.clone(), store.clone(), key.clone()),
            graph: GraphFactory::new(oauth, store, key),
        }
    }
}

#[async_trait]
impl AdapterFactory for Providers {
    async fn create(
        &self,
        account: &AccountRecord,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        match account.provider {
            Provider::Imap => ImapFactory.create(account, secrets).await,
            Provider::Gmail => self.gmail.create(account, secrets).await,
            Provider::Graph => self.graph.create(account, secrets).await,
        }
    }
}
