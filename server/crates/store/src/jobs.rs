//! Persisted timed work for the scheduler (`job` table).
//!
//! A job is identified by `(kind, key)`: scheduling the same pair again replaces the earlier
//! one. A job is claimed by flipping `pending` to `running` with a lease, in one statement, so
//! two schedulers on the same database can never both run it.

use sqlx::{Row, SqliteConnection};

use crate::Result;

/// A job as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRecord {
    /// Row id.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Which handler runs it (`send`, `unsnooze`, `reminder`, …).
    pub kind: String,
    /// Identity within the kind (an outbox id, a thread id).
    pub key: String,
    /// When it is due, unix ms.
    pub run_at: i64,
    /// Handler arguments as JSON.
    pub payload: String,
    /// Times it was started.
    pub attempts: u32,
    /// Last error reported by a handler.
    pub last_error: Option<String>,
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> JobRecord {
    JobRecord {
        id: r.get("id"),
        user_id: r.get("user_id"),
        kind: r.get("kind"),
        key: r.get("key"),
        run_at: r.get("run_at"),
        payload: r.get("payload"),
        attempts: r.get::<i64, _>("attempts") as u32,
        last_error: r.get("last_error"),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Creates a job, or replaces the one with the same `(kind, key)` (new time and payload, fresh
/// attempt count).
pub async fn put_job(
    conn: &mut SqliteConnection,
    user_id: &str,
    kind: &str,
    key: &str,
    run_at: i64,
    payload: &str,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO job (id, user_id, kind, key, run_at, payload, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(kind, key) DO UPDATE SET run_at = excluded.run_at, payload = excluded.payload,
             user_id = excluded.user_id, attempts = 0, status = 'pending', locked_until = 0,
             last_error = NULL, last_error_at = NULL",
    )
    .bind(crate::new_id())
    .bind(user_id)
    .bind(kind)
    .bind(key)
    .bind(run_at)
    .bind(payload)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes a job. Returns whether there was one.
pub async fn cancel_job(conn: &mut SqliteConnection, kind: &str, key: &str) -> Result<bool> {
    let res = sqlx::query("DELETE FROM job WHERE kind = ?1 AND key = ?2")
        .bind(kind)
        .bind(key)
        .execute(conn)
        .await?;
    Ok(res.rows_affected() > 0)
}

/// The job with this identity, if it exists.
pub async fn get_job(
    conn: &mut SqliteConnection,
    kind: &str,
    key: &str,
) -> Result<Option<JobRecord>> {
    let row = sqlx::query("SELECT * FROM job WHERE kind = ?1 AND key = ?2")
        .bind(kind)
        .bind(key)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(from_row))
}

/// Jobs that are due at `now` and not leased by a running handler, oldest first.
pub async fn due_jobs(conn: &mut SqliteConnection, now: i64, limit: u32) -> Result<Vec<JobRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM job WHERE status IN ('pending', 'running') AND run_at <= ?1
           AND (status = 'pending' OR locked_until < ?1)
         ORDER BY run_at, id LIMIT ?2",
    )
    .bind(now)
    .bind(i64::from(limit))
    .fetch_all(conn)
    .await?;
    Ok(rows.iter().map(from_row).collect())
}

/// The time the next job is due (leased jobs count from their lease end), if any.
pub async fn next_due(conn: &mut SqliteConnection) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT MIN(CASE WHEN status = 'running' THEN MAX(run_at, locked_until + 1) ELSE run_at END)
         FROM job WHERE status IN ('pending', 'running')",
    )
    .fetch_one(conn)
    .await?)
}

/// Tries to start a job: succeeds for exactly one caller. `lease_ms` bounds how long a crashed
/// handler keeps the job from being retried.
pub async fn claim_job(
    conn: &mut SqliteConnection,
    id: &str,
    now: i64,
    lease_ms: i64,
) -> Result<Option<JobRecord>> {
    let res = sqlx::query(
        "UPDATE job SET status = 'running', locked_until = ?2, attempts = attempts + 1
         WHERE id = ?1 AND run_at <= ?3 AND (status = 'pending' OR (status = 'running' AND locked_until < ?3))",
    )
    .bind(id)
    .bind(now + lease_ms)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    let row = sqlx::query("SELECT * FROM job WHERE id = ?1")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(from_row))
}

/// Deletes a finished job.
pub async fn finish_job(conn: &mut SqliteConnection, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM job WHERE id = ?1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Puts a job back to `pending` for a later attempt.
pub async fn retry_job(
    conn: &mut SqliteConnection,
    id: &str,
    run_at: i64,
    error: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE job SET status = 'pending', run_at = ?2, locked_until = 0, last_error = ?3,
             last_error_at = ?4 WHERE id = ?1",
    )
    .bind(id)
    .bind(run_at)
    .bind(error)
    .bind(now_ms())
    .execute(conn)
    .await?;
    Ok(())
}

/// Marks a job as failed for good; it is kept for inspection and never runs again.
pub async fn fail_job(conn: &mut SqliteConnection, id: &str, error: &str) -> Result<()> {
    sqlx::query(
        "UPDATE job SET status = 'failed', locked_until = 0, last_error = ?2, last_error_at = ?3
         WHERE id = ?1",
    )
    .bind(id)
    .bind(error)
    .bind(now_ms())
    .execute(conn)
    .await?;
    Ok(())
}

/// Number of jobs waiting or running (for logs and tests).
pub async fn pending_count(conn: &mut SqliteConnection) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM job WHERE status IN ('pending', 'running')")
            .fetch_one(conn)
            .await?,
    )
}
