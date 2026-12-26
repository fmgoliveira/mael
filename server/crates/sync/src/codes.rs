//! One-time codes of notification mail: found when the mail arrives, cleared 30 minutes after
//! its date so codes do not live in the database.
//!
//! Clients copy the code from their synced copy of the message. It is never put in push
//! payloads and never logged.

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome};
use mael_mime::{extract_code, html_to_text};
use mael_proto::{Category, MailboxRole};
use mael_store::accounts::AccountRecord;
use mael_store::jobs::JobRecord;
use mael_store::messages::{get_body_refs, get_message, set_code};
use mael_store::threads::get_thread;

use crate::ingest::Arrival;
use crate::ops::OpsEngine;
use crate::reminders::own_addresses;

/// Job kind that clears a code.
pub const CODE_JOB: &str = "code_expiry";

/// How long a code stays on its message, counted from the message date.
pub const CODE_TTL_MS: i64 = 30 * 60 * 1000;

/// Mail older than this when it arrives never gets a code.
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

impl OpsEngine {
    /// Looks for codes in the notifications that just arrived and schedules their removal.
    /// Failures are logged (without content) and never stop the sync.
    pub(crate) async fn extract_codes(&self, account: &AccountRecord, arrivals: &[Arrival]) {
        for a in arrivals {
            if a.late || a.blocked || a.role != MailboxRole::Inbox {
                continue;
            }
            if let Err(e) = self.extract_code_of(account, a).await {
                tracing::warn!(account = %account.id, reason = %e, "could not look for a code");
            }
        }
    }

    async fn extract_code_of(&self, account: &AccountRecord, a: &Arrival) -> Result<(), String> {
        let now = self.scheduler.now_ms();
        let own = {
            let mut conn = self
                .store
                .pool()
                .acquire()
                .await
                .map_err(|e| e.to_string())?;
            own_addresses(&mut conn, &account.id).await?
        };
        let (subject, text, date, user_id) = {
            let mut conn = self
                .store
                .pool()
                .acquire()
                .await
                .map_err(|e| e.to_string())?;
            let Some(m) = get_message(&mut conn, &a.message_id)
                .await
                .map_err(|e| e.to_string())?
            else {
                return Ok(());
            };
            let notification = get_thread(&mut conn, &a.thread_id)
                .await
                .map_err(|e| e.to_string())?
                .is_some_and(|t| t.category == Category::Notifications);
            let mine = m.flags.draft
                || m.headers
                    .from
                    .iter()
                    .any(|f| own.contains(&f.email.to_ascii_lowercase()));
            let date = m.headers.date.0;
            if !notification || mine || now - date > MAX_AGE_MS || now - date >= CODE_TTL_MS {
                return Ok(());
            }
            let refs = get_body_refs(&mut conn, &a.message_id)
                .await
                .map_err(|e| e.to_string())?;
            let blob = |hash: Option<String>| async {
                match hash {
                    Some(h) => self.blobs.get_bytes(&h).await.ok(),
                    None => None,
                }
            };
            let text = match blob(refs.text).await {
                Some(t) => String::from_utf8_lossy(&t).into_owned(),
                None => match blob(refs.html).await {
                    Some(h) => html_to_text(&String::from_utf8_lossy(&h)),
                    None => return Ok(()),
                },
            };
            (m.headers.subject, text, date, m.user_id)
        };
        let Some(code) = extract_code(&subject, &text) else {
            return Ok(());
        };
        let mut tx = self.store.begin().await.map_err(|e| e.to_string())?;
        set_code(&mut tx, &a.message_id, Some(&code))
            .await
            .map_err(|e| e.to_string())?;
        self.scheduler
            .schedule_in(
                &mut tx,
                &user_id,
                CODE_JOB,
                &a.message_id,
                (date + CODE_TTL_MS).max(now),
                &serde_json::json!({}),
            )
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        self.scheduler.wake();
        self.store.announce().await;
        Ok(())
    }

    /// Removes the code of a message (the scheduler calls this when it expires).
    pub(crate) async fn expire_code(&self, message_id: &str) -> JobOutcome {
        let run = async {
            let mut tx = self.store.begin().await?;
            set_code(&mut tx, message_id, None).await?;
            tx.commit().await?;
            Ok::<_, mael_store::StoreError>(())
        };
        match run.await {
            Ok(()) => {
                self.store.announce().await;
                JobOutcome::Done
            }
            Err(e) => JobOutcome::Retry {
                reason: e.to_string(),
                after: None,
            },
        }
    }
}

/// Runs code expiry for the scheduler.
pub struct CodeJobs(pub OpsEngine);

#[async_trait]
impl JobHandler for CodeJobs {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        self.0.expire_code(&job.key).await
    }
}
