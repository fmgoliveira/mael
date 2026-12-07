//! Deciding which new mail is worth a push notification.
//!
//! Runs after the hooks of [`crate::hooks`], so rules, the Gatekeeper and snooze have already
//! acted. A conversation notifies when it is still in the inbox, unread, not muted, held back,
//! or snoozed, and its category is one the user wants (setting `notify.categories`; People and
//! Invitations by default). At most one push per conversation per sync pass.

use std::sync::Arc;

use async_trait::async_trait;
use mael_proto::{Category, MailboxRole};
use mael_store::accounts::AccountRecord;
use mael_store::mailboxes::list_mailboxes;
use mael_store::messages::get_message;
use mael_store::settings::get_value;
use mael_store::threads::get_thread;

use crate::ingest::Arrival;
use crate::ops::OpsEngine;
use crate::reminders::own_addresses;

/// Setting: categories that notify, a JSON array of category names.
pub const NOTIFY_CATEGORIES: &str = "notify.categories";

/// Receives the conversations that should notify. The server implements it with FCM.
#[async_trait]
pub trait NewMailNotifier: Send + Sync {
    /// Tells the user's devices about a conversation. Must not block the sync for long.
    async fn new_mail(&self, user_id: &str, account_id: &str, thread_id: &str);
}

/// Handle stored by the [`OpsEngine`].
pub(crate) type SharedNotifier = Arc<dyn NewMailNotifier>;

fn category_name(c: Category) -> &'static str {
    match c {
        Category::People => "people",
        Category::Invitations => "invitations",
        Category::Notifications => "notifications",
        Category::Newsletters => "newsletters",
    }
}

impl OpsEngine {
    /// Uses this notifier for push notifications about new mail.
    #[must_use]
    pub fn with_notifier(mut self, notifier: SharedNotifier) -> Self {
        self.notifier = Some(notifier);
        self
    }

    /// Notifies about the arrivals that deserve it. Failures are logged only.
    pub(crate) async fn notify_arrivals(&self, account: &AccountRecord, arrivals: &[Arrival]) {
        let Some(notifier) = self.notifier.clone() else {
            return;
        };
        if let Err(e) = self.notify_inner(&notifier, account, arrivals).await {
            tracing::warn!(account = %account.id, reason = %e, "push decision failed");
        }
    }

    async fn notify_inner(
        &self,
        notifier: &SharedNotifier,
        account: &AccountRecord,
        arrivals: &[Arrival],
    ) -> Result<(), String> {
        let candidates: Vec<&Arrival> = arrivals
            .iter()
            .filter(|a| a.role == MailboxRole::Inbox && !a.blocked)
            .collect();
        if candidates.is_empty() {
            return Ok(());
        }
        let mut conn = self
            .store
            .pool()
            .acquire()
            .await
            .map_err(|e| e.to_string())?;
        let wanted: Vec<String> = get_value(&mut conn, &account.user_id, NOTIFY_CATEGORIES)
            .await
            .map_err(|e| e.to_string())?
            .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
            .unwrap_or_else(|| vec!["people".to_owned(), "invitations".to_owned()]);
        let own = own_addresses(&mut conn, &account.id).await?;
        let inbox_ids: Vec<String> = list_mailboxes(&mut conn, &account.id)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|m| m.role == MailboxRole::Inbox)
            .map(|m| m.id)
            .collect();
        let mut done: Vec<&str> = Vec::new();
        for a in candidates {
            if done.contains(&a.thread_id.as_str()) {
                continue;
            }
            let from_me = get_message(&mut conn, &a.message_id)
                .await
                .map_err(|e| e.to_string())?
                .is_none_or(|m| {
                    m.flags.draft
                        || m.headers
                            .from
                            .iter()
                            .any(|f| own.contains(&f.email.to_ascii_lowercase()))
                });
            if from_me {
                tracing::info!(thread = %a.thread_id, reason = "from_self_or_draft", "push skipped");
                continue;
            }
            let Some(t) = get_thread(&mut conn, &a.thread_id)
                .await
                .map_err(|e| e.to_string())?
            else {
                tracing::info!(thread = %a.thread_id, reason = "thread_missing", "push skipped");
                continue;
            };
            let in_inbox = t.labels.iter().any(|l| inbox_ids.contains(l));
            let skip = if !in_inbox {
                Some("not_in_inbox")
            } else if !t.unread {
                Some("already_read")
            } else if t.muted {
                Some("muted")
            } else if t.screened {
                Some("screened")
            } else if t.snoozed_until.is_some() {
                Some("snoozed")
            } else if !wanted.iter().any(|w| w == category_name(t.category)) {
                Some("category_not_wanted")
            } else {
                None
            };
            if let Some(reason) = skip {
                tracing::info!(thread = %a.thread_id, category = category_name(t.category), reason, "push skipped");
                continue;
            }
            done.push(a.thread_id.as_str());
            notifier
                .new_mail(&account.user_id, &account.id, &a.thread_id)
                .await;
        }
        Ok(())
    }
}
