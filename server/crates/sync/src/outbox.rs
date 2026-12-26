//! Sending: the `send` and `cancel_send` operations and the job that hands a queued mail to its
//! provider.
//!
//! Every send goes through the outbox. A plain send waits out the undo window (the
//! `undo_seconds` setting, 0 to 30, default 10) so it can be taken back; a scheduled send waits
//! for the chosen time. Both are a row in `outbox` plus a `send` job, written in one
//! transaction. The server sends by itself when the time comes, with every device off.
//!
//! At-most-once: the job moves the entry from `queued` to `sending` before it talks to the
//! provider. If the process dies in between, the entry is marked failed with a note to check the
//! Sent folder rather than risk a duplicate.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome};
use mael_mime::{build, build_draft, extract_data_images, OutAttachment, OutgoingMessage};
use mael_proto::Identity;
use mael_proto::{Address, MailboxRole, SendState, Timestamp};
use mael_store::accounts::{get_account, get_identity, AccountRecord};
use mael_store::drafts::{delete_draft, get_draft, DraftRecord};
use mael_store::jobs::JobRecord;
use mael_store::mailboxes::{list_mailboxes, MailboxRecord};
use mael_store::messages::get_message;
use mael_store::new_id;
use mael_store::outbox::{
    begin_sending, finish_outbox, get_outbox, insert_outbox, list_outbox, outbox_for_draft,
    remove_outbox, set_outbox_state, OutboxRecord,
};
use mael_store::settings::get_value;
use mael_store::uploads::get_upload;

use crate::adapter::{IdentityInfo, ProviderOp};
use crate::ops::{db, Failure, OpsEngine, Session};

/// Job kind of queued sends.
pub const SEND_JOB: &str = "send";

/// Setting holding the undo window in seconds.
pub const UNDO_SETTING: &str = "undo_seconds";
/// Default undo window.
pub const DEFAULT_UNDO_SECONDS: u64 = 10;
/// Longest undo window.
pub const MAX_UNDO_SECONDS: u64 = 30;

/// Everything needed to build and send one draft.
pub(crate) struct Outgoing {
    pub(crate) account: AccountRecord,
    pub(crate) identity: Identity,
    sent_mailbox: Option<MailboxRecord>,
    pub(crate) raw: Vec<u8>,
}

impl OpsEngine {
    /// The user's undo window.
    async fn undo_window(&self, user_id: &str) -> Duration {
        let secs = match self.store.pool().acquire().await {
            Ok(mut c) => get_value(&mut c, user_id, UNDO_SETTING)
                .await
                .ok()
                .flatten()
                .and_then(|v| v.as_u64()),
            Err(_) => None,
        };
        Duration::from_secs(secs.unwrap_or(DEFAULT_UNDO_SECONDS).min(MAX_UNDO_SECONDS))
    }

    /// Builds the message of a draft (threading headers, attachments, inline images).
    async fn build_outgoing(
        &self,
        rec: &DraftRecord,
        message_id: &str,
        now_ms: i64,
    ) -> Result<Outgoing, Failure> {
        self.build_outgoing_as(rec, message_id, now_ms, false).await
    }

    /// Like `build_outgoing`; `as_draft` allows a message nobody is addressed in yet (the copy
    /// of a draft in the provider's Drafts folder).
    pub(crate) async fn build_outgoing_as(
        &self,
        rec: &DraftRecord,
        message_id: &str,
        now_ms: i64,
        as_draft: bool,
    ) -> Result<Outgoing, Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let d = &rec.draft;
        let identity = get_identity(&mut conn, d.identity_id.as_str())
            .await
            .map_err(db)?
            .ok_or_else(|| "unknown sender identity".to_owned())?;
        let account = get_account(&mut conn, &rec.account_id)
            .await
            .map_err(db)?
            .ok_or_else(|| "account not found".to_owned())?;
        // Threading headers of the message being answered.
        let (in_reply_to, references): (Option<String>, Vec<String>) = match &d.in_reply_to {
            Some(mid) => match get_message(&mut conn, mid.as_str()).await.map_err(db)? {
                Some(m) => {
                    let mut refs = m.headers.references.clone();
                    if let Some(id) = &m.headers.message_id {
                        if !refs.contains(id) {
                            refs.push(id.clone());
                        }
                    }
                    (m.headers.message_id.clone(), refs)
                }
                None => (None, Vec::new()),
            },
            None => (None, Vec::new()),
        };
        let mut files: Vec<OutAttachment> = Vec::new();
        for a in &d.attachments {
            let up = get_upload(&mut conn, &a.id)
                .await
                .map_err(db)?
                .filter(|u| u.user_id == rec.user_id)
                .ok_or_else(|| format!("attachment {} is no longer available", a.filename))?;
            let data = self
                .blobs
                .get_bytes(&up.blob_hash)
                .await
                .map_err(|_| format!("attachment {} is no longer available", a.filename))?;
            files.push(OutAttachment {
                filename: up.filename,
                content_type: up.mime,
                data,
                content_id: a.content_id.clone(),
            });
        }
        let (body_html, pasted) = extract_data_images(&d.body_html);
        files.extend(pasted);
        let sent_mailbox = list_mailboxes(&mut conn, &account.id)
            .await
            .map_err(db)?
            .into_iter()
            .find(|m| m.role == MailboxRole::Sent);
        drop(conn);

        let from = Address {
            name: Some(identity.name.clone()).filter(|n| !n.trim().is_empty()),
            email: identity.email.clone(),
        };
        let build = if as_draft { build_draft } else { build };
        let raw = build(&OutgoingMessage {
            message_id,
            date: now_ms / 1000,
            from: &from,
            to: &d.to,
            cc: &d.cc,
            bcc: &d.bcc,
            subject: &d.subject,
            body_html: &body_html,
            body_text: &d.body_text,
            in_reply_to: in_reply_to.as_deref(),
            references: &references,
            attachments: &files,
        })
        .map_err(|e| e.to_string())?;
        Ok(Outgoing {
            account,
            identity,
            sent_mailbox,
            raw,
        })
    }

    /// The `send` operation: queue the draft for `send_at`, or after the undo window.
    pub(crate) async fn queue_send(
        &self,
        user_id: &str,
        draft_id: &str,
        send_at: Option<Timestamp>,
        remind_after_days: Option<u32>,
    ) -> Result<(), Failure> {
        if remind_after_days.is_some_and(|d| !(1..=60).contains(&d)) {
            return Err("a reminder waits between 1 and 60 days".into());
        }
        let now = self.scheduler.now_ms();
        let rec = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            get_draft(&mut conn, draft_id)
                .await
                .map_err(db)?
                .filter(|d| d.user_id == user_id)
                .ok_or_else(|| "draft not found".to_owned())?
        };
        let d = &rec.draft;
        if d.to.is_empty() && d.cc.is_empty() && d.bcc.is_empty() {
            return Err("add at least one recipient".into());
        }
        let undo = self.undo_window(user_id).await;
        let (due, scheduled) = match send_at {
            Some(t) if t.0 > now + undo.as_millis() as i64 => (t.0, true),
            _ => (now + undo.as_millis() as i64, false),
        };
        // Building now catches a vanished attachment or an invalid address at once, while the
        // user is still looking at the composer. The real message is built when it is sent.
        let msgid_domain = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            get_identity(&mut conn, d.identity_id.as_str())
                .await
                .map_err(db)?
                .map(|i| i.email.rsplit('@').next().unwrap_or("localhost").to_owned())
                .ok_or_else(|| "unknown sender identity".to_owned())?
        };
        let message_id = format!("{}@{msgid_domain}", new_id());
        self.build_outgoing(&rec, &message_id, now).await?;

        let mut tx = self.store.begin().await.map_err(db)?;
        if let Some(existing) = outbox_for_draft(&mut tx, draft_id).await.map_err(db)? {
            match existing.state {
                SendState::Sending => return Err("this mail is being sent right now".into()),
                // Rescheduling, or retrying after a failure: the old entry makes way.
                SendState::Queued | SendState::Failed => {
                    remove_outbox(&mut tx, &existing.id).await.map_err(db)?;
                    self.scheduler
                        .cancel_in(&mut tx, SEND_JOB, &existing.id)
                        .await
                        .map_err(db)?;
                }
            }
        }
        let id = new_id();
        insert_outbox(
            &mut tx,
            &OutboxRecord {
                id: id.clone(),
                user_id: user_id.to_owned(),
                account_id: rec.account_id.clone(),
                draft_id: draft_id.to_owned(),
                send_at: due,
                scheduled,
                state: SendState::Queued,
                attempts: 0,
                last_error: None,
                msgid_header: message_id,
                remind_after_days,
                created_at: now,
            },
        )
        .await
        .map_err(db)?;
        self.scheduler
            .schedule_in(&mut tx, user_id, SEND_JOB, &id, due, &serde_json::json!({}))
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.scheduler.wake();
        self.store.announce().await;
        Ok(())
    }

    /// The `cancel_send` operation: take a queued mail back to the drafts.
    pub(crate) async fn cancel_send(&self, user_id: &str, draft_id: &str) -> Result<(), Failure> {
        let mut tx = self.store.begin().await.map_err(db)?;
        let Some(entry) = outbox_for_draft(&mut tx, draft_id).await.map_err(db)? else {
            // Nothing queued: fine if the draft is there (cancelled before), else it was sent.
            return match get_draft(&mut tx, draft_id).await.map_err(db)? {
                Some(d) if d.user_id == user_id => Ok(()),
                _ => Err("this mail was already sent".into()),
            };
        };
        if entry.user_id != user_id {
            return Err("draft not found".into());
        }
        if !remove_outbox(&mut tx, &entry.id).await.map_err(db)? {
            return Err("it is already being sent".into());
        }
        self.scheduler
            .cancel_in(&mut tx, SEND_JOB, &entry.id)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// Queues a job for every waiting entry that has none (after a crash between the two
    /// writes of an older version, or a restored database). Cheap; call at start-up.
    pub async fn recover_outbox(&self) -> Result<usize, Failure> {
        let users: Vec<String> =
            mael_store::sqlx::query_scalar("SELECT DISTINCT user_id FROM outbox WHERE deleted = 0")
                .fetch_all(self.store.pool())
                .await
                .map_err(db)?;
        let mut n = 0;
        for user in users {
            let entries = {
                let mut conn = self.store.pool().acquire().await.map_err(db)?;
                list_outbox(&mut conn, &user).await.map_err(db)?
            };
            for e in entries.into_iter().filter(|e| e.state == SendState::Queued) {
                let has_job = {
                    let mut conn = self.store.pool().acquire().await.map_err(db)?;
                    mael_store::jobs::get_job(&mut conn, SEND_JOB, &e.id)
                        .await
                        .map_err(db)?
                        .is_some()
                };
                if !has_job {
                    self.scheduler
                        .schedule(&user, SEND_JOB, &e.id, e.send_at, &serde_json::json!({}))
                        .await
                        .map_err(db)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    /// Hands one queued mail to its provider. Called by the scheduler when it is due.
    pub async fn run_send_job(&self, outbox_id: &str) -> JobOutcome {
        let entry = {
            let Ok(mut conn) = self.store.pool().acquire().await else {
                return retry("database busy");
            };
            match get_outbox(&mut conn, outbox_id).await {
                Ok(Some(e)) => e,
                Ok(None) => return JobOutcome::Done, // cancelled or already sent
                Err(e) => return retry(&e.to_string()),
            }
        };
        match entry.state {
            SendState::Failed => return JobOutcome::Done,
            SendState::Sending => {
                // A previous run died after it began sending: do not risk a duplicate.
                self.fail_entry(
                    &entry,
                    "Sending was interrupted. Check your Sent folder before trying again.",
                )
                .await;
                return JobOutcome::Done;
            }
            SendState::Queued => {}
        }
        let began = async {
            let mut tx = self.store.begin().await?;
            let ok = begin_sending(&mut tx, &entry.id).await?;
            tx.commit().await?;
            Ok::<_, mael_store::StoreError>(ok)
        }
        .await;
        match began {
            Ok(true) => self.store.announce().await,
            Ok(false) => return JobOutcome::Done, // cancelled in the meantime
            Err(e) => return retry(&e.to_string()),
        }

        match self.deliver(&entry).await {
            Ok(()) => JobOutcome::Done,
            Err(SendFailure::Transient(reason)) => {
                self.set_state(&entry.id, SendState::Queued, Some(&reason))
                    .await;
                retry(&reason)
            }
            Err(SendFailure::Final(reason)) => {
                self.fail_entry(&entry, &reason).await;
                JobOutcome::Done
            }
        }
    }

    async fn set_state(&self, id: &str, state: SendState, error: Option<&str>) {
        let result = async {
            let mut tx = self.store.begin().await?;
            set_outbox_state(&mut tx, id, state, error).await?;
            tx.commit().await?;
            Ok::<(), mael_store::StoreError>(())
        }
        .await;
        if let Err(e) = result {
            tracing::error!(error = %e, "could not update a queued mail");
        }
        self.store.announce().await;
    }

    async fn fail_entry(&self, entry: &OutboxRecord, reason: &str) {
        tracing::warn!(account = %entry.account_id, %reason, "a queued mail could not be sent");
        self.set_state(&entry.id, SendState::Failed, Some(reason))
            .await;
    }

    async fn deliver(&self, entry: &OutboxRecord) -> Result<(), SendFailure> {
        let rec = {
            let mut conn = self
                .store
                .pool()
                .acquire()
                .await
                .map_err(|e| SendFailure::Transient(e.to_string()))?;
            get_draft(&mut conn, &entry.draft_id)
                .await
                .map_err(|e| SendFailure::Transient(e.to_string()))?
                .ok_or_else(|| SendFailure::Final("the draft no longer exists".into()))?
        };
        let out = self
            .build_outgoing(&rec, &entry.msgid_header, self.scheduler.now_ms())
            .await
            .map_err(SendFailure::Final)?;

        let mut session = Session::new(self);
        let adapter = session.open(&out.account).await.map_err(|e| {
            if e.transient {
                SendFailure::Transient(e.message)
            } else {
                SendFailure::Final(e.message)
            }
        })?;
        let outcome = adapter
            .send(
                &out.raw,
                &IdentityInfo {
                    email: out.identity.email.clone(),
                    name: out.identity.name.clone(),
                },
            )
            .await
            .map_err(|e| {
                if e.is_transient() {
                    SendFailure::Transient(e.to_string())
                } else {
                    SendFailure::Final(e.to_string())
                }
            })?;
        if !outcome.saved_to_sent {
            if let Some(sent) = &out.sent_mailbox {
                // Best effort: the mail is out; a missing copy in Sent must not fail the send.
                if let Err(e) = adapter
                    .apply(&ProviderOp::Append {
                        mailbox: sent.remote_id.clone(),
                        raw: out.raw.clone(),
                        seen: true,
                        draft: false,
                    })
                    .await
                {
                    tracing::warn!(account = %out.account.id, error = %e, "could not store a copy in Sent");
                }
            }
        }
        // The mail is out. Whatever fails from here on must never send it again.
        let done = async {
            let mut tx = self.store.begin().await?;
            delete_draft(&mut tx, &entry.user_id, &entry.draft_id).await?;
            finish_outbox(&mut tx, &entry.id).await?;
            tx.commit().await?;
            self.schedule_draft_mirror(&entry.user_id, &entry.draft_id)
                .await;
            Ok::<(), mael_store::StoreError>(())
        }
        .await;
        if let Err(e) = done {
            tracing::error!(error = %e, "the mail was sent but its queue entry could not be cleared");
        }
        self.after_sent(entry, &rec).await;
        self.store.announce().await;
        // Fetch the copy in Sent now: without this it waits for the next pass (minutes when only the
        // inbox is watched), and the reply is missing from its conversation and from Sent meanwhile.
        self.request_sync(&out.account.id);
        Ok(())
    }

    /// Follow-ups once a mail is out.
    async fn after_sent(&self, entry: &OutboxRecord, _rec: &DraftRecord) {
        self.reminder_for_sent(entry).await;
    }
}

enum SendFailure {
    Transient(String),
    Final(String),
}

fn retry(reason: &str) -> JobOutcome {
    JobOutcome::Retry {
        reason: reason.to_owned(),
        after: None,
    }
}

/// Runs queued sends for the scheduler.
pub struct SendJobs(pub OpsEngine);

#[async_trait]
impl JobHandler for SendJobs {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        self.0.run_send_job(&job.key).await
    }
}

impl OpsEngine {
    /// Registers the handlers of every job kind this crate knows with the engine's scheduler.
    pub fn register_jobs(&self) {
        self.scheduler
            .register(SEND_JOB, Arc::new(SendJobs(self.clone())));
        self.scheduler.register(
            crate::draft_mirror::DRAFT_MIRROR_JOB,
            Arc::new(crate::draft_mirror::DraftMirrorJobs(self.clone())),
        );
        self.scheduler.register(
            crate::reminders::REMINDER_JOB,
            Arc::new(crate::reminders::ReminderJobs(self.clone())),
        );
        self.scheduler.register(
            crate::codes::CODE_JOB,
            Arc::new(crate::codes::CodeJobs(self.clone())),
        );
        self.scheduler.register(
            crate::snooze::UNSNOOZE_JOB,
            Arc::new(crate::snooze::UnsnoozeJobs(self.clone())),
        );
    }
}
