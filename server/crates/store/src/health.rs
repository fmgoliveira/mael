//! Data behind the server health page: sync, throttling and push events, and the queries that
//! summarise jobs, the outbox and push delivery. Server-local (not part of the change feed).
//! Nothing recorded here may contain mail content or addresses of correspondents.

use mael_proto::{
    BackfillState, JobFailure, JobKindHealth, JobsHealth, MailboxSyncHealth, OutboxHealth,
    PushDeviceHealth, PushSkipCount, SyncEventInfo, Timestamp,
};
use sqlx::{Row, SqliteConnection};

use crate::codec::enum_from_str;
use crate::Result;

/// Events older than this are deleted.
pub const RETENTION_MS: i64 = 14 * 86_400_000;
/// Longest error text kept or shown.
pub const MAX_DETAIL: usize = 200;

const DAY_MS: i64 = 86_400_000;

fn cut(s: &str) -> String {
    s.chars().take(MAX_DETAIL).collect()
}

/// Notes that a mailbox finished a sync pass at `now`.
pub async fn touch_mailbox_synced(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
    account_id: &str,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO mailbox_sync (mailbox_id, account_id, synced_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(mailbox_id) DO UPDATE SET synced_at = excluded.synced_at",
    )
    .bind(mailbox_id)
    .bind(account_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Records a provider throttling or quota hit. `detail` is cut to 200 characters.
pub async fn record_sync_event(
    conn: &mut SqliteConnection,
    account_id: &str,
    kind: &str,
    detail: &str,
    now: i64,
) -> Result<()> {
    sqlx::query("DELETE FROM sync_event WHERE at < ?1")
        .bind(now - RETENTION_MS)
        .execute(&mut *conn)
        .await?;
    sqlx::query("INSERT INTO sync_event (account_id, kind, detail, at) VALUES (?1, ?2, ?3, ?4)")
        .bind(account_id)
        .bind(kind)
        .bind(cut(detail))
        .bind(now)
        .execute(conn)
        .await?;
    Ok(())
}

/// What happened to a push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    /// FCM accepted it.
    Sent,
    /// FCM or the network refused it.
    Failed,
    /// FCM said the token is no longer valid; it was dropped.
    TokenGone,
    /// Policy decided not to notify (no device involved).
    Skipped,
}

impl PushOutcome {
    fn as_str(self) -> &'static str {
        match self {
            PushOutcome::Sent => "sent",
            PushOutcome::Failed => "failed",
            PushOutcome::TokenGone => "token_gone",
            PushOutcome::Skipped => "skipped",
        }
    }
}

/// Records a push outcome (`device_id` is `None` for a skip). `reason` is cut to 200 characters.
pub async fn record_push_event(
    conn: &mut SqliteConnection,
    device_id: Option<&str>,
    outcome: PushOutcome,
    reason: &str,
    now: i64,
) -> Result<()> {
    sqlx::query("DELETE FROM push_event WHERE at < ?1")
        .bind(now - RETENTION_MS)
        .execute(&mut *conn)
        .await?;
    sqlx::query("INSERT INTO push_event (device_id, outcome, reason, at) VALUES (?1, ?2, ?3, ?4)")
        .bind(device_id)
        .bind(outcome.as_str())
        .bind(cut(reason))
        .bind(now)
        .execute(conn)
        .await?;
    Ok(())
}

/// Last sync time of each live mailbox of an account (never-synced mailboxes included).
pub async fn mailbox_syncs(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<Vec<MailboxSyncHealth>> {
    let rows = sqlx::query(
        "SELECT m.name, m.role, s.synced_at FROM mailbox m
         LEFT JOIN mailbox_sync s ON s.mailbox_id = m.id
         WHERE m.account_id = ?1 AND m.deleted = 0 ORDER BY m.name, m.id",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(MailboxSyncHealth {
                name: r.get("name"),
                role: enum_from_str(r.get::<&str, _>("role"))?,
                last_synced_at: r.get::<Option<i64>, _>("synced_at").map(Timestamp),
            })
        })
        .collect()
}

/// Throttling events of an account since `since`: the count and the latest five, newest first.
pub async fn quota_events(
    conn: &mut SqliteConnection,
    account_id: &str,
    since: i64,
) -> Result<(u64, Vec<SyncEventInfo>)> {
    let n: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sync_event WHERE account_id = ?1 AND at >= ?2")
            .bind(account_id)
            .bind(since)
            .fetch_one(&mut *conn)
            .await?;
    let rows = sqlx::query(
        "SELECT kind, detail, at FROM sync_event WHERE account_id = ?1 AND at >= ?2
         ORDER BY at DESC, id DESC LIMIT 5",
    )
    .bind(account_id)
    .bind(since)
    .fetch_all(conn)
    .await?;
    let events = rows
        .iter()
        .map(|r| SyncEventInfo {
            kind: r.get("kind"),
            detail: r.get("detail"),
            at: Timestamp(r.get("at")),
        })
        .collect();
    Ok((n as u64, events))
}

/// Body download state from the number of missing bodies and the recent throttling.
#[must_use]
pub fn backfill_state(missing: u64, throttled_recently: bool) -> BackfillState {
    if missing == 0 {
        BackfillState::Complete
    } else if throttled_recently {
        BackfillState::Paused
    } else {
        BackfillState::Running
    }
}

/// Whether the account was throttled since `since`.
pub async fn throttled_since(
    conn: &mut SqliteConnection,
    account_id: &str,
    since: i64,
) -> Result<bool> {
    let v: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM sync_event WHERE account_id = ?1 AND at >= ?2 LIMIT 1")
            .bind(account_id)
            .bind(since)
            .fetch_optional(conn)
            .await?;
    Ok(v.is_some())
}

/// Summary of the job queue. Queries are bounded: counts use the `(status, run_at)` index and
/// the failure list is limited to 10 rows.
pub async fn jobs_health(conn: &mut SqliteConnection, now: i64) -> Result<JobsHealth> {
    let rows = sqlx::query(
        "SELECT kind,
                SUM(status IN ('pending', 'running')) AS pending,
                SUM(status = 'pending' AND last_error IS NOT NULL) AS retrying,
                SUM(status = 'failed') AS failed
         FROM job GROUP BY kind ORDER BY kind",
    )
    .fetch_all(&mut *conn)
    .await?;
    let by_kind = rows
        .iter()
        .map(|r| JobKindHealth {
            kind: r.get("kind"),
            pending: r.get::<i64, _>("pending") as u64,
            retrying: r.get::<i64, _>("retrying") as u64,
            failed: r.get::<i64, _>("failed") as u64,
        })
        .filter(|k| k.pending + k.failed > 0)
        .collect();
    let oldest: Option<i64> = sqlx::query_scalar(
        "SELECT MIN(run_at) FROM job WHERE status IN ('pending', 'running') AND run_at <= ?1",
    )
    .bind(now)
    .fetch_one(&mut *conn)
    .await?;
    let rows = sqlx::query(
        "SELECT kind, last_error, last_error_at, status FROM job
         WHERE last_error IS NOT NULL ORDER BY COALESCE(last_error_at, run_at) DESC, id LIMIT 10",
    )
    .fetch_all(conn)
    .await?;
    let recent_failures = rows
        .iter()
        .map(|r| JobFailure {
            kind: r.get("kind"),
            error: cut(r.get::<&str, _>("last_error")),
            at: Timestamp(r.get::<Option<i64>, _>("last_error_at").unwrap_or(0)),
            permanent: r.get::<&str, _>("status") == "failed",
        })
        .collect();
    Ok(JobsHealth {
        by_kind,
        oldest_due_age_seconds: oldest.map_or(0, |t| ((now - t).max(0) / 1000) as u64),
        recent_failures,
    })
}

/// Counts of the send queue.
pub async fn outbox_health(conn: &mut SqliteConnection) -> Result<OutboxHealth> {
    let r = sqlx::query(
        "SELECT
            COALESCE(SUM(state IN ('queued', 'sending') AND scheduled = 0), 0) AS pending,
            COALESCE(SUM(state IN ('queued', 'sending') AND scheduled = 1), 0) AS scheduled,
            COALESCE(SUM(state = 'failed'), 0) AS failed
         FROM outbox WHERE deleted = 0",
    )
    .fetch_one(conn)
    .await?;
    Ok(OutboxHealth {
        pending: r.get::<i64, _>("pending") as u64,
        scheduled: r.get::<i64, _>("scheduled") as u64,
        failed: r.get::<i64, _>("failed") as u64,
    })
}

/// Push delivery per device that has a token.
pub async fn push_devices(
    conn: &mut SqliteConnection,
    user_id: &str,
) -> Result<Vec<PushDeviceHealth>> {
    let rows = sqlx::query(
        "SELECT d.id, d.name, d.platform,
            (SELECT MAX(at) FROM push_event e WHERE e.device_id = d.id AND e.outcome = 'sent') AS ok_at,
            (SELECT MAX(at) FROM push_event e WHERE e.device_id = d.id
                AND e.outcome IN ('failed', 'token_gone')) AS fail_at
         FROM push_token t JOIN device d ON d.id = t.device_id
         WHERE t.user_id = ?1 AND d.revoked_at IS NULL AND d.deleted = 0 ORDER BY d.name, d.id",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for r in &rows {
        let id: String = r.get("id");
        let fail_at: Option<i64> = r.get("fail_at");
        let reason: Option<String> = match fail_at {
            Some(at) => {
                sqlx::query_scalar(
                    "SELECT reason FROM push_event WHERE device_id = ?1 AND at = ?2
                     AND outcome IN ('failed', 'token_gone') ORDER BY id DESC LIMIT 1",
                )
                .bind(&id)
                .bind(at)
                .fetch_optional(&mut *conn)
                .await?
            }
            None => None,
        };
        out.push(PushDeviceHealth {
            device: r.get("name"),
            platform: r.get("platform"),
            last_success_at: r.get::<Option<i64>, _>("ok_at").map(Timestamp),
            last_failure_at: fail_at.map(Timestamp),
            last_failure_reason: reason,
        });
    }
    Ok(out)
}

/// Mails not pushed in the last 24 hours, by reason, most frequent first.
pub async fn push_skips(conn: &mut SqliteConnection, now: i64) -> Result<Vec<PushSkipCount>> {
    let rows = sqlx::query(
        "SELECT reason, COUNT(*) AS n FROM push_event WHERE outcome = 'skipped' AND at >= ?1
         GROUP BY reason ORDER BY n DESC, reason LIMIT 20",
    )
    .bind(now - DAY_MS)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PushSkipCount {
            reason: r.get("reason"),
            count: r.get::<i64, _>("n") as u64,
        })
        .collect())
}

/// Number of stored messages that are not deleted.
pub async fn message_count(conn: &mut SqliteConnection) -> Result<u64> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
        .fetch_one(conn)
        .await?;
    Ok(n as u64)
}

/// Size of the database file (pages × page size).
pub async fn db_bytes(conn: &mut SqliteConnection) -> Result<u64> {
    let n: i64 = sqlx::query_scalar(
        "SELECT (SELECT page_count FROM pragma_page_count) * (SELECT page_size FROM pragma_page_size)",
    )
    .fetch_one(conn)
    .await?;
    Ok(n as u64)
}
