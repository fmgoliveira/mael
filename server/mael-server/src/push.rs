//! Delivers "new mail" pushes through FCM to the owner's registered devices.

use async_trait::async_trait;
use mael_push::{Delivery, FcmClient};
use mael_store::health::{record_push_event, PushOutcome};
use mael_store::push::{drop_push_token, list_push_targets};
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
        let targets = match self.store.pool().acquire().await {
            Ok(mut c) => list_push_targets(&mut c, user_id).await.unwrap_or_default(),
            Err(_) => return,
        };
        if targets.is_empty() {
            tracing::warn!(account = %account_id, thread = %thread_id, "no push: no device registered for push");
            self.record(None, PushOutcome::Skipped, "no device registered for push")
                .await;
        }
        for (device_id, token) in targets {
            match self.fcm.send_new_mail(&token, account_id, thread_id).await {
                Ok(Delivery::Sent) => {
                    tracing::info!(account = %account_id, thread = %thread_id, "push handed to FCM");
                    self.record(Some(&device_id), PushOutcome::Sent, "").await;
                }
                Ok(Delivery::TokenGone) => {
                    tracing::warn!(account = %account_id, "push token no longer valid; dropped (the app registers again when opened)");
                    self.record(
                        Some(&device_id),
                        PushOutcome::TokenGone,
                        "FCM no longer accepts this device's token; the app registers again when opened",
                    )
                    .await;
                    if let Ok(mut c) = self.store.pool().acquire().await {
                        let _ = drop_push_token(&mut c, &token).await;
                    }
                }
                Err(e) => {
                    tracing::warn!(account = %account_id, thread = %thread_id, reason = %e, "push delivery failed");
                    self.record(Some(&device_id), PushOutcome::Failed, &e.to_string())
                        .await;
                }
            }
        }
    }
}

impl FcmNotifier {
    /// Remembers the outcome for the health page. Failing to record is not worth reporting.
    async fn record(&self, device_id: Option<&str>, outcome: PushOutcome, reason: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        if let Ok(mut c) = self.store.pool().acquire().await {
            let _ = record_push_event(&mut c, device_id, outcome, reason, now).await;
        }
    }
}
