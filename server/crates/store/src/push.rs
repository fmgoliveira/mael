//! Push registration tokens of signed-in devices.

use sqlx::SqliteConnection;

use crate::Result;

/// Stores (or replaces) the push token of a device. A token registered by another device is
/// released first: FCM tokens are unique to one app install.
pub async fn set_push_token(
    conn: &mut SqliteConnection,
    user_id: &str,
    device_id: &str,
    token: &str,
    now_ms: i64,
) -> Result<()> {
    sqlx::query("DELETE FROM push_token WHERE token = ?1 AND device_id <> ?2")
        .bind(token)
        .bind(device_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO push_token (device_id, user_id, token, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(device_id) DO UPDATE SET token = excluded.token,
             user_id = excluded.user_id, updated_at = excluded.updated_at",
    )
    .bind(device_id)
    .bind(user_id)
    .bind(token)
    .bind(now_ms)
    .execute(conn)
    .await?;
    Ok(())
}

/// Forgets the push token of a device. Returns whether one existed.
pub async fn clear_push_token(conn: &mut SqliteConnection, device_id: &str) -> Result<bool> {
    let r = sqlx::query("DELETE FROM push_token WHERE device_id = ?1")
        .bind(device_id)
        .execute(conn)
        .await?;
    Ok(r.rows_affected() > 0)
}

/// Removes a token FCM reported as no longer valid.
pub async fn drop_push_token(conn: &mut SqliteConnection, token: &str) -> Result<()> {
    sqlx::query("DELETE FROM push_token WHERE token = ?1")
        .bind(token)
        .execute(conn)
        .await?;
    Ok(())
}

/// Tokens of the user's devices that are still signed in.
pub async fn list_push_tokens(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT t.token FROM push_token t JOIN device d ON d.id = t.device_id
         WHERE t.user_id = ?1 AND d.revoked_at IS NULL AND d.deleted = 0 ORDER BY t.device_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Whether the device has registered a token.
pub async fn has_push_token(conn: &mut SqliteConnection, device_id: &str) -> Result<bool> {
    let v: Option<i64> = sqlx::query_scalar("SELECT 1 FROM push_token WHERE device_id = ?1")
        .bind(device_id)
        .fetch_optional(conn)
        .await?;
    Ok(v.is_some())
}

/// `(device id, token)` of the user's devices that are still signed in.
pub async fn list_push_targets(
    conn: &mut SqliteConnection,
    user_id: &str,
) -> Result<Vec<(String, String)>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT t.device_id, t.token FROM push_token t JOIN device d ON d.id = t.device_id
         WHERE t.user_id = ?1 AND d.revoked_at IS NULL AND d.deleted = 0 ORDER BY t.device_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows)
}
