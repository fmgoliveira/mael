//! Maps accounts to provider adapters.
//!
//! The IMAP adapter is registered; Gmail and Graph accounts report their provider as
//! unsupported until their adapters land.

use std::collections::HashMap;

use async_trait::async_trait;
use mael_imap::ImapFactory;
use mael_proto::Provider;
use mael_store::accounts::AccountRecord;
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use mael_sync::supervisor::AdapterFactory;

/// The production [`AdapterFactory`].
pub struct Providers;

#[async_trait]
impl AdapterFactory for Providers {
    async fn create(
        &self,
        account: &AccountRecord,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        match account.provider {
            Provider::Imap => ImapFactory.create(account, secrets).await,
            Provider::Gmail | Provider::Graph => Err(ProviderError::Unsupported),
        }
    }
}
