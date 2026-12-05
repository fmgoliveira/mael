//! Maps accounts to provider adapters.
//!
//! The IMAP, Gmail and Graph adapters are registered here as they land; until then every
//! account reports its provider as unsupported.

use std::collections::HashMap;

use async_trait::async_trait;
use mael_store::accounts::AccountRecord;
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use mael_sync::supervisor::AdapterFactory;

/// The production [`AdapterFactory`].
pub struct Providers;

#[async_trait]
impl AdapterFactory for Providers {
    async fn create(
        &self,
        _account: &AccountRecord,
        _secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        Err(ProviderError::Unsupported)
    }
}
