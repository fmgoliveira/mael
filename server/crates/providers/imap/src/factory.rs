//! Creates [`ImapAdapter`]s for stored accounts.

use std::collections::HashMap;

use async_trait::async_trait;
use mael_store::accounts::AccountRecord;
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use mael_sync::supervisor::AdapterFactory;

use crate::adapter::ImapAdapter;
use crate::config::ImapConfig;

/// [`AdapterFactory`] for generic IMAP accounts.
pub struct ImapFactory;

#[async_trait]
impl AdapterFactory for ImapFactory {
    async fn create(
        &self,
        account: &AccountRecord,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        let cfg = ImapConfig::from_stored(&account.config, secrets)?;
        Ok(Box::new(ImapAdapter::new(cfg)))
    }
}
