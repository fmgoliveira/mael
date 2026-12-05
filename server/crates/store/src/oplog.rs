//! Idempotency log of client operations: the same `op_id` is never applied twice.

use sqlx::SqliteConnection;

use crate::Result;

/// How long outcomes are remembered, in milliseconds (7 days).
pub const RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The stored outcome (JSON) of an earlier op with this id, if any.
pub async fn get_outcome(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT outcome FROM op_log WHERE id = ?1 AND user_id = ?2")
            .bind(id)
            .bind(user_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Remembers the outcome of an op. A repeated id keeps its first outcome.
pub async fn record_outcome(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    outcome_json: &str,
    now_ms: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO op_log (id, user_id, outcome, created_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO NOTHING",
    )
    .bind(id)
    .bind(user_id)
    .bind(outcome_json)
    .bind(now_ms)
    .execute(conn)
    .await?;
    Ok(())
}

/// Forgets outcomes older than [`RETENTION_MS`]. Returns how many were removed.
pub async fn prune(conn: &mut SqliteConnection, now_ms: i64) -> Result<u64> {
    Ok(sqlx::query("DELETE FROM op_log WHERE created_at < ?1")
        .bind(now_ms - RETENTION_MS)
        .execute(conn)
        .await?
        .rows_affected())
}
