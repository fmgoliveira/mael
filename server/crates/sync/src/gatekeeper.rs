//! The Gatekeeper: first-time senders wait in "New senders" until accepted or blocked.
//!
//! Holding mail back happens while it is ingested (see `ingest.rs`, `categorize_new_threads`),
//! so it never shows up in the inbox first. This module answers the two decisions:
//!
//! * **Accept** (`allow_sender`): the sender's held conversations join the inbox and later mail
//!   from them goes straight there.
//! * **Block** (`block_sender`): their conversations move to Spam (or Trash, see the
//!   `gatekeeper.block_action` setting) now and so does everything they send later.

use mael_proto::{MailboxRole, ThreadId};
use mael_store::senders::{
    screened_threads_from, set_sender_policy, threads_from_sender, SenderPolicy,
};
use mael_store::settings::get_value;
use mael_store::threads::{get_thread, set_screened};

use crate::hooks::BLOCK_ACTION;
use crate::ops::{db, Failure, Kind, OpsEngine, Session};

/// Threads of a blocked sender that are moved away at once.
const BLOCK_RECENT: u32 = 200;

fn valid_email(email: &str) -> Result<String, Failure> {
    let e = email.trim().to_ascii_lowercase();
    match e.split_once('@') {
        Some((l, d)) if !l.is_empty() && d.contains('.') && !e.contains(char::is_whitespace) => {
            Ok(e)
        }
        _ => Err("that is not an email address".into()),
    }
}

impl OpsEngine {
    /// The `allow_sender` operation.
    pub(crate) async fn allow_sender(&self, user_id: &str, email: &str) -> Result<(), Failure> {
        let email = valid_email(email)?;
        let mut tx = self.store.begin().await.map_err(db)?;
        set_sender_policy(&mut tx, user_id, &email, SenderPolicy::Allow)
            .await
            .map_err(db)?;
        for t in screened_threads_from(&mut tx, user_id, &email)
            .await
            .map_err(db)?
        {
            set_screened(&mut tx, user_id, &t, false)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// The `trust_sender` operation: the sender never gets phishing hints, and the hints already
    /// on its mail go away on every device.
    pub(crate) async fn trust_sender(&self, user_id: &str, email: &str) -> Result<(), Failure> {
        let email = valid_email(email)?;
        let mut tx = self.store.begin().await.map_err(db)?;
        mael_store::senders::set_trusted_sender(&mut tx, user_id, &email)
            .await
            .map_err(db)?;
        mael_store::messages::clear_warnings_from(&mut tx, user_id, &email)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// The `block_sender` operation.
    pub(crate) async fn block_sender(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        email: &str,
    ) -> Result<(), Failure> {
        let email = valid_email(email)?;
        let to_trash = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            get_value(&mut conn, user_id, BLOCK_ACTION)
                .await
                .map_err(db)?
                .and_then(|v| v.as_str().map(|s| s == "trash"))
                .unwrap_or(false)
        };
        // Remember the decision first: even if moving fails, new mail is already handled.
        let victims = {
            let mut tx = self.store.begin().await.map_err(db)?;
            set_sender_policy(&mut tx, user_id, &email, SenderPolicy::Block)
                .await
                .map_err(db)?;
            let mut ids = screened_threads_from(&mut tx, user_id, &email)
                .await
                .map_err(db)?;
            // Conversations already in the inbox go too.
            for t in threads_from_sender(&mut tx, user_id, &email, BLOCK_RECENT)
                .await
                .map_err(db)?
            {
                if ids.contains(&t) {
                    continue;
                }
                let rec = get_thread(&mut tx, &t).await.map_err(db)?;
                let roles = self.thread_roles(&mut tx, rec.as_ref()).await?;
                if roles.contains(&MailboxRole::Inbox) {
                    ids.push(t);
                }
            }
            tx.commit().await.map_err(db)?;
            ids
        };
        let ids: Vec<ThreadId> = victims.iter().map(ThreadId::new).collect();
        if !ids.is_empty() {
            let kind = if to_trash { Kind::Trash } else { Kind::Spam };
            self.move_threads(s, user_id, &ids, kind).await?;
            let mut tx = self.store.begin().await.map_err(db)?;
            for t in &victims {
                set_screened(&mut tx, user_id, t, false).await.map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
        }
        self.store.announce().await;
        Ok(())
    }
}
