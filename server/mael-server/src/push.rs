//! Delivers "new mail" pushes through FCM to the owner's registered devices.

use async_trait::async_trait;
use mael_push::{Delivery, FcmClient};
use mael_store::push::{drop_push_token, list_push_tokens};
use mael_store::Store;
use mael_sync::notify::NewMailNotifier;

/// Sends `{account_id, thread_id}` data messages; never any mail content.
pub struct FcmNotifier {
    store: Store,
    fcm: FcmClient,
}

impl FcmNotifier {
    /// Creates a notifier for one database and one Firebase project.
    pub fn new(store: Store, fcm: FcmClient) -> Self {
        Self { store, fcm }
    }
}

#[async_trait]
impl NewMailNotifier for FcmNotifier {
    async fn new_mail(&self, user_id: &str, account_id: &str, thread_id: &str) {
        let tokens = match self.store.pool().acquire().await {
            Ok(mut c) => list_push_tokens(&mut c, user_id).await.unwrap_or_default(),
            Err(_) => return,
        };
        if tokens.is_empty() {
            tracing::warn!(account = %account_id, thread = %thread_id, "no push: no device registered for push");
        }
        for token in tokens {
            match self.fcm.send_new_mail(&token, account_id, thread_id).await {
                Ok(Delivery::Sent) => {
                    tracing::info!(account = %account_id, thread = %thread_id, "push handed to FCM");
                }
                Ok(Delivery::TokenGone) => {
                    tracing::warn!(account = %account_id, "push token no longer valid; dropped (the app registers again when opened)");
                    if let Ok(mut c) = self.store.pool().acquire().await {
                        let _ = drop_push_token(&mut c, &token).await;
                    }
                }
                Err(e) => {
                    tracing::warn!(account = %account_id, thread = %thread_id, reason = %e, "push delivery failed")
                }
            }
        }
    }
}
