//! Snooze: hide a thread until a chosen time, then bring it back to the top of the inbox.
//!
//! Snoozed mail is moved to a mailbox of its own (`Mael/Snoozed` on Gmail, `Mael Snoozed`
//! elsewhere; created on first use) so it also leaves the inbox in the provider's own apps. A
//! job per thread moves it back, marks it unread and bumps it above newer mail. The server does
//! this with every device off. State lives in three places that always change together: the
//! `snooze` row, the thread's `snoozed_until` and the job.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome};
use mael_proto::{MailboxRole, Provider, ThreadId, WakeReason};
use mael_store::jobs::JobRecord;
use mael_store::mailboxes::{upsert_mailbox, MailboxRecord};
use mael_store::threads::{bump_thread, get_thread, set_snoozed_until};
use mael_store::{new_id, sqlx, Tx};

use crate::adapter::{ProviderOp, SNOOZED_MAILBOX, SNOOZED_MAILBOX_FLAT};
use crate::ops::{db, Failure, Kind, OpsEngine, Session};

/// Job kind of snooze wake-ups.
pub const UNSNOOZE_JOB: &str = "unsnooze";

/// Setting: bring a snoozed thread back as soon as somebody replies (default on).
pub const UNSNOOZE_ON_REPLY: &str = "unsnooze_on_reply";

impl OpsEngine {
    /// The `snooze` operation.
    pub(crate) async fn snooze(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_ids: &[ThreadId],
        until: i64,
    ) -> Result<(), Failure> {
        let now = self.scheduler.now_ms();
        if until <= now {
            return Err("pick a time in the future".into());
        }
        if thread_ids.is_empty() {
            return Ok(());
        }
        let threads = self.load_threads(user_id, thread_ids).await?;
        // One snooze mailbox per account involved.
        let mut targets: HashMap<String, String> = HashMap::new();
        for (_, account_id, _) in &threads {
            if !targets.contains_key(account_id) {
                let id = self.snooze_mailbox(s, user_id, account_id).await?;
                targets.insert(account_id.clone(), id);
            }
        }
        for (account_id, target) in &targets {
            let of_account: Vec<ThreadId> = threads
                .iter()
                .filter(|(_, a, _)| a == account_id)
                .map(|(t, _, _)| ThreadId::new(t))
                .collect();
            self.move_threads(s, user_id, &of_account, Kind::Snooze(target.clone()))
                .await?;
        }
        let mut tx = self.store.begin().await.map_err(db)?;
        for (t, account_id, _) in &threads {
            set_snoozed_until(&mut tx, user_id, t, Some(until))
                .await
                .map_err(db)?;
            sqlx::query(
                "INSERT INTO snooze (thread_id, user_id, until, account_id) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(thread_id) DO UPDATE SET until = excluded.until, deleted = 0",
            )
            .bind(t)
            .bind(user_id)
            .bind(until)
            .bind(account_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            self.scheduler
                .schedule_in(
                    &mut tx,
                    user_id,
                    UNSNOOZE_JOB,
                    t,
                    until,
                    &serde_json::json!({}),
                )
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.scheduler.wake();
        self.store.announce().await;
        Ok(())
    }

    /// The local id of an account's snooze mailbox, created at the provider on first use.
    async fn snooze_mailbox(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        account_id: &str,
    ) -> Result<String, Failure> {
        let existing = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            mael_store::mailboxes::list_mailboxes(&mut conn, account_id)
                .await
                .map_err(db)?
                .into_iter()
                .find(|m| m.role == MailboxRole::Snoozed)
        };
        if let Some(m) = existing {
            return Ok(m.id);
        }
        let account = self.account(account_id).await?;
        let (name, short) = match account.provider {
            Provider::Gmail => (SNOOZED_MAILBOX, "Snoozed"),
            _ => (SNOOZED_MAILBOX_FLAT, SNOOZED_MAILBOX_FLAT),
        };
        let outcome = s
            .adapter_for(&account)
            .await?
            .apply(&ProviderOp::CreateMailbox {
                name: name.to_owned(),
            })
            .await
            .map_err(|e| format!("could not create the snooze folder: {e}"))?;
        let remote_id = outcome
            .new_remote_id
            .ok_or_else(|| "the provider did not say where the snooze folder is".to_owned())?;
        let rec = MailboxRecord {
            id: new_id(),
            user_id: user_id.to_owned(),
            account_id: account_id.to_owned(),
            name: short.to_owned(),
            role: MailboxRole::Snoozed,
            parent_id: None,
            remote_id,
            cursor: None,
            unread_count: 0,
            total_count: 0,
        };
        let mut tx = self.store.begin().await.map_err(db)?;
        // A concurrent sync may have discovered the new folder already; keep its row.
        let by_remote: Option<String> = sqlx::query_scalar(
            "SELECT id FROM mailbox WHERE account_id = ?1 AND remote_id = ?2 AND deleted = 0",
        )
        .bind(account_id)
        .bind(&rec.remote_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match by_remote {
            Some(id) => id,
            None => {
                upsert_mailbox(&mut tx, &rec).await.map_err(db)?;
                rec.id.clone()
            }
        };
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(id)
    }

    /// The `unsnooze` operation: bring threads back now.
    pub(crate) async fn unsnooze_now(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_ids: &[ThreadId],
    ) -> Result<(), Failure> {
        for t in thread_ids {
            self.wake_thread(s, user_id, t.as_str()).await?;
        }
        Ok(())
    }

    /// Moves one snoozed thread back to the inbox, marks it unread and bumps it. Does nothing
    /// for a thread that is not snoozed (so a job that runs twice is harmless).
    pub(crate) async fn wake_thread(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_id: &str,
    ) -> Result<(), Failure> {
        let snoozed = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            get_thread(&mut conn, thread_id)
                .await
                .map_err(db)?
                .filter(|t| t.user_id == user_id)
                .and_then(|t| t.snoozed_until)
        };
        if snoozed.is_none() {
            return Ok(());
        }
        let ids = [ThreadId::new(thread_id)];
        self.move_threads(s, user_id, &ids, Kind::Wake).await?;
        // A thread that was already Done when it was snoozed has nothing in the snooze folder:
        // it returns from the archive instead.
        let still_out = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            let t = get_thread(&mut conn, thread_id).await.map_err(db)?;
            let boxes = self.thread_roles(&mut conn, t.as_ref()).await?;
            !boxes.contains(&MailboxRole::Inbox)
        };
        if still_out {
            self.move_threads(s, user_id, &ids, Kind::Undone).await?;
        }
        let mut tx = self.store.begin().await.map_err(db)?;
        set_snoozed_until(&mut tx, user_id, thread_id, None)
            .await
            .map_err(db)?;
        bump_thread(
            &mut tx,
            user_id,
            thread_id,
            self.scheduler.now_ms(),
            WakeReason::Snooze,
        )
        .await
        .map_err(db)?;
        sqlx::query("DELETE FROM snooze WHERE thread_id = ?1")
            .bind(thread_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        self.scheduler
            .cancel_in(&mut tx, UNSNOOZE_JOB, thread_id)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        // Back as unread, so it stands out. Not worth failing the wake-up for.
        if let Err(e) = self.set_flags(s, user_id, &ids, |f| f.seen = false).await {
            tracing::warn!(reason = %e, "could not mark a woken thread unread");
        }
        Ok(())
    }

    /// Roles of the mailboxes holding a thread.
    pub(crate) async fn thread_roles(
        &self,
        conn: &mut sqlx::SqliteConnection,
        thread: Option<&mael_store::threads::ThreadRecord>,
    ) -> Result<Vec<MailboxRole>, Failure> {
        let Some(t) = thread else {
            return Ok(Vec::new());
        };
        let mut roles = Vec::new();
        for id in &t.labels {
            if let Some(m) = mael_store::mailboxes::get_mailbox(conn, id)
                .await
                .map_err(db)?
            {
                roles.push(m.role);
            }
        }
        Ok(roles)
    }

    /// Forgets the snooze of threads that no longer have anything in the snooze mailbox (they
    /// were archived, trashed or moved by hand). Runs inside the transaction of the move.
    pub(crate) async fn clear_stale_snoozes(
        &self,
        tx: &mut Tx,
        user_id: &str,
        thread_ids: &[String],
        mailboxes: &HashMap<String, MailboxRecord>,
    ) -> Result<(), Failure> {
        for t in thread_ids {
            let Some(rec) = get_thread(tx, t).await.map_err(db)? else {
                continue;
            };
            if rec.snoozed_until.is_none() {
                continue;
            }
            let in_snooze = rec.labels.iter().any(|l| {
                mailboxes
                    .get(l)
                    .is_some_and(|m| m.role == MailboxRole::Snoozed)
            });
            if in_snooze {
                continue;
            }
            set_snoozed_until(tx, user_id, t, None).await.map_err(db)?;
            sqlx::query("DELETE FROM snooze WHERE thread_id = ?1")
                .bind(t)
                .execute(&mut **tx)
                .await
                .map_err(db)?;
            self.scheduler
                .cancel_in(tx, UNSNOOZE_JOB, t)
                .await
                .map_err(db)?;
        }
        Ok(())
    }

    /// Scheduler entry: the snooze of `thread_id` has ended.
    pub async fn run_unsnooze_job(&self, thread_id: &str) -> JobOutcome {
        let user: Option<String> =
            match sqlx::query_scalar("SELECT user_id FROM thread WHERE id = ?1 AND deleted = 0")
                .bind(thread_id)
                .fetch_optional(self.store.pool())
                .await
            {
                Ok(u) => u,
                Err(e) => return retry(&e.to_string()),
            };
        let Some(user) = user else {
            return JobOutcome::Done;
        };
        let mut session = Session::new(self);
        match self.wake_thread(&mut session, &user, thread_id).await {
            Ok(()) => JobOutcome::Done,
            Err(reason) => retry(&reason),
        }
    }
}

fn retry(reason: &str) -> JobOutcome {
    JobOutcome::Retry {
        reason: reason.to_owned(),
        after: Some(Duration::from_secs(60)),
    }
}

/// Runs snooze wake-ups for the scheduler.
pub struct UnsnoozeJobs(pub OpsEngine);

#[async_trait]
impl JobHandler for UnsnoozeJobs {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        self.0.run_unsnooze_job(&job.key).await
    }
}
