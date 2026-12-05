//! Pending OAuth sign-ins (the `state` round trip).

use sqlx::SqliteConnection;

use crate::Result;

/// A started sign-in waiting for the provider's redirect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingOAuth {
    /// Owner who started it.
    pub user_id: String,
    /// `google` or `microsoft`.
    pub provider: String,
    /// PKCE code verifier.
    pub verifier: String,
    /// Account being reconnected, if any.
    pub account_id: Option<String>,
}

/// How long a started sign-in stays valid.
pub const OAUTH_STATE_TTL_MS: i64 = 10 * 60 * 1000;

/// Remembers a started sign-in.
pub async fn insert_pending(
    conn: &mut SqliteConnection,
    state: &str,
    p: &PendingOAuth,
    now_ms: i64,
) -> Result<()> {
    // Old attempts are garbage.
    sqlx::query("DELETE FROM oauth_state WHERE created_at < ?1")
        .bind(now_ms - OAUTH_STATE_TTL_MS)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO oauth_state (state, user_id, provider, verifier, account_id, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
    )
    .bind(state)
    .bind(&p.user_id)
    .bind(&p.provider)
    .bind(&p.verifier)
    .bind(&p.account_id)
    .bind(now_ms)
    .execute(conn)
    .await?;
    Ok(())
}

/// Consumes a sign-in: returns it once, and only while it is fresh.
pub async fn take_pending(
    conn: &mut SqliteConnection,
    state: &str,
    now_ms: i64,
) -> Result<Option<PendingOAuth>> {
    let row: Option<(String, String, String, Option<String>, i64)> = sqlx::query_as(
        "DELETE FROM oauth_state WHERE state = ?1 RETURNING user_id, provider, verifier, account_id, created_at",
    )
    .bind(state)
    .fetch_optional(conn)
    .await?;
    Ok(
        row.and_then(|(user_id, provider, verifier, account_id, created_at)| {
            (now_ms - created_at <= OAUTH_STATE_TTL_MS).then_some(PendingOAuth {
                user_id,
                provider,
                verifier,
                account_id,
            })
        }),
    )
}
