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

pub use mael_push::policy::NOTIFY_CATEGORIES;
use mael_push::policy::{Policy, Verdict, NOTIFY_MUTED_ACCOUNTS, NOTIFY_QUIET, NOTIFY_VIPS};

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
        // Every arrival gets one log line saying whether it notified and, if not, why (ids only,
        // never mail content), so a missing notification can be traced.
        let skip = |a: &Arrival, reason: &str| {
            tracing::info!(account = %account.id, thread = %a.thread_id, late = a.late, reason, "no push");
        };
        let mut candidates: Vec<&Arrival> = Vec::new();
        for a in arrivals {
            if a.role != MailboxRole::Inbox {
                skip(a, "arrived outside the inbox");
            } else if a.blocked {
                skip(a, "sender blocked");
            } else {
                candidates.push(a);
            }
        }
        if candidates.is_empty() {
            return Ok(());
        }
        let mut conn = self
            .store
            .pool()
            .acquire()
            .await
            .map_err(|e| e.to_string())?;
        let policy = {
            let mut vals = Vec::new();
            for key in [
                NOTIFY_CATEGORIES,
                NOTIFY_MUTED_ACCOUNTS,
                NOTIFY_VIPS,
                NOTIFY_QUIET,
            ] {
                vals.push(
                    get_value(&mut conn, &account.user_id, key)
                        .await
                        .map_err(|e| e.to_string())?,
                );
            }
            Policy::from_settings(
                vals[0].as_ref(),
                vals[1].as_ref(),
                vals[2].as_ref(),
                vals[3].as_ref(),
            )
        };
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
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
                skip(a, "conversation already notified in this sync");
                continue;
            }
            let msg = get_message(&mut conn, &a.message_id)
                .await
                .map_err(|e| e.to_string())?;
            let sender_emails: Vec<String> = msg
                .as_ref()
                .map(|m| m.headers.from.iter().map(|f| f.email.clone()).collect())
                .unwrap_or_default();
            let from_me = msg.is_none_or(|m| {
                m.flags.draft
                    || m.headers
                        .from
                        .iter()
                        .any(|f| own.contains(&f.email.to_ascii_lowercase()))
            });
            if from_me {
                skip(a, "sent by you or a draft");
                continue;
            }
            let Some(t) = get_thread(&mut conn, &a.thread_id)
                .await
                .map_err(|e| e.to_string())?
            else {
                skip(a, "conversation gone");
                continue;
            };
            let reason = if !t.labels.iter().any(|l| inbox_ids.contains(l)) {
                Some("conversation not in the inbox")
            } else if !t.unread {
                Some("already read")
            } else if t.muted {
                Some("muted")
            } else if t.screened {
                Some("new sender waiting in New senders")
            } else if t.snoozed_until.is_some() {
                Some("snoozed")
            } else {
                let senders: Vec<&str> = sender_emails.iter().map(String::as_str).collect();
                match policy.decide(&account.id, category_name(t.category), &senders, now_unix) {
                    Verdict::Notify => None,
                    Verdict::Skip(reason) => Some(reason),
                }
            };
            if let Some(reason) = reason {
                tracing::info!(
                    account = %account.id,
                    thread = %a.thread_id,
                    late = a.late,
                    category = category_name(t.category),
                    reason,
                    "no push"
                );
                let _ = mael_store::health::record_push_event(
                    &mut conn,
                    None,
                    mael_store::health::PushOutcome::Skipped,
                    reason,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as i64),
                )
                .await;
                continue;
            }
            done.push(a.thread_id.as_str());
            tracing::info!(account = %account.id, thread = %a.thread_id, late = a.late, "push");
            notifier
                .new_mail(&account.user_id, &account.id, &a.thread_id)
                .await;
        }
        Ok(())
    }
}
