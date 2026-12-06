//! Follow-up reminders: "remind me if nobody has answered in N days".
//!
//! A reminder waits on one message you sent (found by its `Message-ID`, so it can be set before
//! the mail has even reached the Sent folder). When the time comes, a reply from anybody else
//! cancels it; if there is none, the conversation returns to the top of the inbox with a
//! reminder chip. Replies that arrive earlier cancel it at once (see `hooks.rs`).

use std::collections::HashSet;
use std::time::Duration;

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome};
use mael_proto::{ThreadId, WakeReason};
use mael_store::accounts::{get_account, list_identities};
use mael_store::jobs::JobRecord;
use mael_store::messages::{find_by_header_id, get_message, list_thread_messages};
use mael_store::outbox::OutboxRecord;
use mael_store::threads::{bump_thread, get_thread, set_reminder_at};
use mael_store::{new_id, sqlx, Tx};
use sqlx::SqliteConnection;

use crate::ops::{db, Failure, OpsEngine};

/// Job kind of reminders.
pub const REMINDER_JOB: &str = "reminder";

const DAY_MS: i64 = 86_400_000;

/// How often a reminder whose mail has not been found yet looks again, and how often it tries.
const FIND_RETRY: Duration = Duration::from_secs(600);
const FIND_ATTEMPTS: u32 = 6;

/// Lower-case addresses that are "you" in an account.
pub(crate) async fn own_addresses(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<HashSet<String>, Failure> {
    let mut own = HashSet::new();
    if let Some(a) = get_account(conn, account_id).await.map_err(db)? {
        own.insert(a.email.to_ascii_lowercase());
    }
    for i in list_identities(conn, account_id).await.map_err(db)? {
        own.insert(i.email.to_ascii_lowercase());
    }
    Ok(own)
}

struct Reminder {
    id: String,
    user_id: String,
    account_id: String,
    msgid_header: String,
    due_at: i64,
}

type ReminderRow = (String, String, Option<String>, Option<String>, i64);

async fn load(conn: &mut SqliteConnection, id: &str) -> Result<Option<Reminder>, Failure> {
    let row: Option<ReminderRow> = sqlx::query_as(
        "SELECT id, user_id, account_id, msgid_header, due_at FROM reminder WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(
        row.map(|(id, user_id, account_id, msgid_header, due_at)| Reminder {
            id,
            user_id,
            account_id: account_id.unwrap_or_default(),
            msgid_header: msgid_header.unwrap_or_default(),
            due_at,
        }),
    )
}

impl OpsEngine {
    /// Creates the reminder of a mail that was just sent (when the sender asked for one).
    pub(crate) async fn reminder_for_sent(&self, entry: &OutboxRecord) {
        let Some(days) = entry.remind_after_days else {
            return;
        };
        let result = async {
            let due = self.scheduler.now_ms() + i64::from(days) * DAY_MS;
            let mut tx = self.store.begin().await.map_err(db)?;
            let id = new_id();
            sqlx::query(
                "INSERT INTO reminder (id, user_id, thread_id, due_at, account_id, msgid_header, created_at)
                 VALUES (?1, ?2, '', ?3, ?4, ?5, ?6)",
            )
            .bind(&id)
            .bind(&entry.user_id)
            .bind(due)
            .bind(&entry.account_id)
            .bind(&entry.msgid_header)
            .bind(self.scheduler.now_ms())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            self.scheduler
                .schedule_in(&mut tx, &entry.user_id, REMINDER_JOB, &id, due, &serde_json::json!({}))
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            self.scheduler.wake();
            Ok::<(), Failure>(())
        }
        .await;
        if let Err(e) = result {
            tracing::warn!(reason = %e, "could not create a follow-up reminder");
        }
    }

    /// The `remind` operation: wait `after_days` for an answer to the newest mail of each
    /// thread that you sent; `None` removes the reminders.
    pub(crate) async fn remind(
        &self,
        user_id: &str,
        thread_ids: &[ThreadId],
        after_days: Option<u32>,
    ) -> Result<(), Failure> {
        if after_days.is_some_and(|d| !(1..=60).contains(&d)) {
            return Err("a reminder waits between 1 and 60 days".into());
        }
        let threads = self.load_threads(user_id, thread_ids).await?;
        let now = self.scheduler.now_ms();
        let mut tx = self.store.begin().await.map_err(db)?;
        for (thread_id, account_id, msgs) in &threads {
            self.drop_reminders(&mut tx, user_id, thread_id).await?;
            let Some(days) = after_days else { continue };
            let own = own_addresses(&mut tx, account_id).await?;
            let mine = msgs
                .iter()
                .rev()
                .find(|m| {
                    !m.flags.draft
                        && m.headers
                            .from
                            .iter()
                            .any(|a| own.contains(&a.email.to_ascii_lowercase()))
                })
                .and_then(|m| m.headers.message_id.clone())
                .ok_or_else(|| "you have not sent anything in this conversation".to_owned())?;
            let due = now + i64::from(days) * DAY_MS;
            let id = new_id();
            sqlx::query(
                "INSERT INTO reminder (id, user_id, thread_id, due_at, account_id, msgid_header, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .bind(&id)
            .bind(user_id)
            .bind(thread_id)
            .bind(due)
            .bind(account_id)
            .bind(&mine)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            set_reminder_at(&mut tx, user_id, thread_id, Some(due))
                .await
                .map_err(db)?;
            self.scheduler
                .schedule_in(
                    &mut tx,
                    user_id,
                    REMINDER_JOB,
                    &id,
                    due,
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

    /// Deletes every reminder of a thread (and its jobs) inside a transaction.
    pub(crate) async fn drop_reminders(
        &self,
        tx: &mut Tx,
        user_id: &str,
        thread_id: &str,
    ) -> Result<(), Failure> {
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM reminder WHERE thread_id = ?1")
            .bind(thread_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        for id in ids {
            self.scheduler
                .cancel_in(tx, REMINDER_JOB, &id)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM reminder WHERE id = ?1")
                .bind(&id)
                .execute(&mut **tx)
                .await
                .map_err(db)?;
        }
        set_reminder_at(tx, user_id, thread_id, None)
            .await
            .map_err(db)?;
        Ok(())
    }

    /// A reply arrived: reminders waiting on these threads are not needed any more.
    pub(crate) async fn cancel_reminders_on_reply(
        &self,
        user_id: &str,
        thread_ids: &[String],
    ) -> Result<(), Failure> {
        let mut tx = self.store.begin().await.map_err(db)?;
        for t in thread_ids {
            let waiting: Option<i64> =
                sqlx::query_scalar("SELECT 1 FROM reminder WHERE thread_id = ?1 LIMIT 1")
                    .bind(t)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            let chip = get_thread(&mut tx, t)
                .await
                .map_err(db)?
                .is_some_and(|r| r.wake_reason == Some(WakeReason::Reminder));
            if waiting.is_some() {
                self.drop_reminders(&mut tx, user_id, t).await?;
            }
            if chip {
                mael_store::threads::clear_wake(&mut tx, user_id, t)
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// Reminders set on a mail that was not in the store yet attach to its thread once the mail
    /// shows up (in the Sent folder).
    pub(crate) async fn link_reminders(
        &self,
        user_id: &str,
        message_ids: &[String],
    ) -> Result<(), Failure> {
        let mut tx = self.store.begin().await.map_err(db)?;
        let mut linked = false;
        for mid in message_ids {
            let Some(m) = get_message(&mut tx, mid).await.map_err(db)? else {
                continue;
            };
            let Some(header) = m.headers.message_id.clone() else {
                continue;
            };
            let waiting: Vec<(String, i64)> = sqlx::query_as(
                "SELECT id, due_at FROM reminder WHERE account_id = ?1 AND msgid_header = ?2 AND thread_id = ''",
            )
            .bind(&m.account_id)
            .bind(&header)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (id, due) in waiting {
                sqlx::query("UPDATE reminder SET thread_id = ?2 WHERE id = ?1")
                    .bind(&id)
                    .bind(&m.thread_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                set_reminder_at(&mut tx, user_id, &m.thread_id, Some(due))
                    .await
                    .map_err(db)?;
                linked = true;
            }
        }
        tx.commit().await.map_err(db)?;
        if linked {
            self.store.announce().await;
        }
        Ok(())
    }

    /// Scheduler entry: a reminder is due.
    pub async fn run_reminder_job(&self, id: &str, attempt: u32) -> JobOutcome {
        match self.fire_reminder(id, attempt).await {
            Ok(o) => o,
            Err(reason) => JobOutcome::Retry {
                reason,
                after: None,
            },
        }
    }

    async fn fire_reminder(&self, id: &str, attempt: u32) -> Result<JobOutcome, Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let Some(r) = load(&mut conn, id).await? else {
            return Ok(JobOutcome::Done);
        };
        // The mail we are waiting on, and whether anybody answered it.
        let anchor = find_by_header_id(&mut conn, &r.account_id, &r.msgid_header)
            .await
            .map_err(db)?;
        let found = match anchor.first() {
            Some(m) => get_message(&mut conn, m).await.map_err(db)?,
            None => None,
        };
        let Some(anchor) = found else {
            // Not synced yet: look again soon, then give up quietly.
            if attempt >= FIND_ATTEMPTS {
                drop(conn);
                self.forget_reminder(&r).await?;
                return Ok(JobOutcome::Done);
            }
            return Ok(JobOutcome::Retry {
                reason: "the mail is not in the store yet".into(),
                after: Some(FIND_RETRY),
            });
        };
        let own = own_addresses(&mut conn, &r.account_id).await?;
        let replied = list_thread_messages(&mut conn, &anchor.thread_id)
            .await
            .map_err(db)?
            .iter()
            .any(|m| {
                !m.flags.draft
                    && m.headers.date.0 > anchor.headers.date.0
                    && !m
                        .headers
                        .from
                        .iter()
                        .any(|a| own.contains(&a.email.to_ascii_lowercase()))
            });
        drop(conn);

        let mut tx = self.store.begin().await.map_err(db)?;
        let user = r.user_id.clone();
        let thread = anchor.thread_id.clone();
        self.drop_reminders(&mut tx, &user, &thread).await?;
        // `drop_reminders` also removed this very job; the row is gone either way.
        if !replied {
            bump_thread(
                &mut tx,
                &user,
                &thread,
                self.scheduler.now_ms().max(r.due_at),
                WakeReason::Reminder,
            )
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(JobOutcome::Done)
    }

    async fn forget_reminder(&self, r: &Reminder) -> Result<(), Failure> {
        let mut tx = self.store.begin().await.map_err(db)?;
        sqlx::query("DELETE FROM reminder WHERE id = ?1")
            .bind(&r.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// Runs reminders for the scheduler.
pub struct ReminderJobs(pub OpsEngine);

#[async_trait]
impl JobHandler for ReminderJobs {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        self.0.run_reminder_job(&job.key, job.attempts).await
    }
}
