//! What happens to mail that just arrived, in the same sync pass that fetched it: the
//! Gatekeeper's blocked senders, rules, early snooze wake-ups and reminders that a reply makes
//! unnecessary. Runs before anything could notify about the mail.

use mael_proto::MailboxRole;
use mael_store::accounts::AccountRecord;
use mael_store::messages::get_message;
use mael_store::settings::get_value;
use mael_store::threads::get_thread;

use crate::ingest::Arrival;
use crate::ops::{Kind, OpsEngine, Session};
use crate::reminders::own_addresses;
use crate::snooze::UNSNOOZE_ON_REPLY;

/// Setting: where mail of a blocked sender goes, `spam` (default) or `trash`.
pub const BLOCK_ACTION: &str = "gatekeeper.block_action";

impl OpsEngine {
    /// Runs the hooks for one account's new mail. Failures are logged and never stop the sync.
    pub async fn after_sync(&self, account: &AccountRecord, arrivals: Vec<Arrival>) {
        if arrivals.is_empty() {
            return;
        }
        // Late arrivals (already seen in another mailbox) went through the hooks then; they only
        // get their chance to notify now.
        let first: Vec<Arrival> = arrivals.iter().filter(|a| !a.late).cloned().collect();
        if let Err(e) = self.run_hooks(account, &first).await {
            tracing::warn!(account = %account.id, reason = %e, "hooks for new mail failed");
        }
        self.extract_codes(account, &first).await;
        self.notify_arrivals(account, &arrivals).await;
    }

    async fn run_hooks(&self, account: &AccountRecord, arrivals: &[Arrival]) -> Result<(), String> {
        let user = account.user_id.as_str();

        // Mail you sent: reminders waiting for it can find their thread now.
        let sent: Vec<String> = arrivals
            .iter()
            .filter(|a| a.role == MailboxRole::Sent)
            .map(|a| a.message_id.clone())
            .collect();
        if !sent.is_empty() {
            self.link_reminders(user, &sent).await?;
        }

        // Mail from somebody else: a reply cancels reminders and may end a snooze.
        let own = {
            let mut conn = self
                .store
                .pool()
                .acquire()
                .await
                .map_err(|e| e.to_string())?;
            own_addresses(&mut conn, &account.id).await?
        };
        let mut incoming_threads: Vec<String> = Vec::new();
        for a in arrivals.iter().filter(|a| {
            !matches!(
                a.role,
                MailboxRole::Sent
                    | MailboxRole::Drafts
                    | MailboxRole::Spam
                    | MailboxRole::Trash
                    | MailboxRole::Snoozed
            )
        }) {
            let from_me = {
                let mut conn = self
                    .store
                    .pool()
                    .acquire()
                    .await
                    .map_err(|e| e.to_string())?;
                get_message(&mut conn, &a.message_id)
                    .await
                    .map_err(|e| e.to_string())?
                    .is_none_or(|m| {
                        m.flags.draft
                            || m.headers
                                .from
                                .iter()
                                .any(|f| own.contains(&f.email.to_ascii_lowercase()))
                    })
            };
            if !from_me && !a.new_thread && !incoming_threads.contains(&a.thread_id) {
                incoming_threads.push(a.thread_id.clone());
            }
        }
        if !incoming_threads.is_empty() {
            self.cancel_reminders_on_reply(user, &incoming_threads)
                .await?;
            let wake = {
                let mut conn = self
                    .store
                    .pool()
                    .acquire()
                    .await
                    .map_err(|e| e.to_string())?;
                get_value(&mut conn, user, UNSNOOZE_ON_REPLY)
                    .await
                    .map_err(|e| e.to_string())?
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true)
            };
            if wake {
                let mut session = Session::new(self);
                for t in &incoming_threads {
                    let snoozed = {
                        let mut conn = self
                            .store
                            .pool()
                            .acquire()
                            .await
                            .map_err(|e| e.to_string())?;
                        get_thread(&mut conn, t)
                            .await
                            .map_err(|e| e.to_string())?
                            .is_some_and(|r| r.snoozed_until.is_some())
                    };
                    if snoozed {
                        self.wake_thread(&mut session, user, t).await?;
                    }
                }
            }
        }

        // Rules for mail that landed in the inbox (blocked senders are handled below).
        let inbox: Vec<Arrival> = arrivals
            .iter()
            .filter(|a| a.role == MailboxRole::Inbox && !a.blocked)
            .cloned()
            .collect();
        if !inbox.is_empty() {
            self.apply_rules(user, &inbox).await?;
        }

        // Blocked senders: out of the way before anyone sees them.
        let blocked: Vec<mael_proto::ThreadId> = arrivals
            .iter()
            .filter(|a| a.blocked)
            .map(|a| mael_proto::ThreadId::new(&a.thread_id))
            .collect();
        if !blocked.is_empty() {
            let action = {
                let mut conn = self
                    .store
                    .pool()
                    .acquire()
                    .await
                    .map_err(|e| e.to_string())?;
                get_value(&mut conn, user, BLOCK_ACTION)
                    .await
                    .map_err(|e| e.to_string())?
            };
            let kind = if action.as_ref().and_then(|v| v.as_str()) == Some("trash") {
                Kind::Trash
            } else {
                Kind::Spam
            };
            let mut session = Session::new(self);
            self.move_threads(&mut session, user, &blocked, kind)
                .await?;
        }
        Ok(())
    }
}
