//! Synced user settings: a key/value store that every device sees.

use mael_proto::Setting;
use sqlx::{Row, SqliteConnection};

use crate::codec::{from_json, to_json};
use crate::{touch, Result, Upsert};

fn row_id(user_id: &str, key: &str) -> String {
    format!("{user_id}:{key}")
}

/// Sets a setting. Does nothing (no modseq bump) when the value is unchanged.
pub async fn set_setting(
    conn: &mut SqliteConnection,
    user_id: &str,
    key: &str,
    value: &serde_json::Value,
    now_ms: i64,
) -> Result<Upsert> {
    let id = row_id(user_id, key);
    let json = to_json(value);
    let current: Option<(String, i64)> =
        sqlx::query_as("SELECT value, deleted FROM setting WHERE id = ?1")
            .bind(&id)
            .fetch_optional(&mut *conn)
            .await?;
    if matches!(&current, Some((v, 0)) if *v == json) {
        return Ok(Upsert::Unchanged);
    }
    sqlx::query(
        "INSERT INTO setting (id, user_id, key, value, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(&id)
    .bind(user_id)
    .bind(key)
    .bind(&json)
    .bind(now_ms)
    .execute(&mut *conn)
    .await?;
    touch(conn, "setting", "setting", user_id, &id, false).await?;
    Ok(if current.is_some() {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

/// Removes a setting (clients fall back to their default).
pub async fn clear_setting(conn: &mut SqliteConnection, user_id: &str, key: &str) -> Result<bool> {
    let id = row_id(user_id, key);
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM setting WHERE id = ?1 AND deleted = 0")
            .bind(&id)
            .fetch_optional(&mut *conn)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    touch(conn, "setting", "setting", user_id, &id, true).await?;
    Ok(true)
}

/// Loads one live setting by row id (used by the changes feed).
pub(crate) async fn get_by_id(conn: &mut SqliteConnection, id: &str) -> Result<Option<Setting>> {
    let row = sqlx::query("SELECT key, value FROM setting WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.map(|r| {
        Ok(Setting {
            key: r.get("key"),
            value: from_json(r.get::<&str, _>("value"))?,
        })
    })
    .transpose()
}

/// Every live setting of a user.
pub async fn list_settings(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<Setting>> {
    let rows = sqlx::query(
        "SELECT key, value FROM setting WHERE user_id = ?1 AND deleted = 0 ORDER BY key",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(Setting {
                key: r.get("key"),
                value: from_json(r.get::<&str, _>("value"))?,
            })
        })
        .collect()
}

/// One live setting's value, if set.
pub async fn get_value(
    conn: &mut SqliteConnection,
    user_id: &str,
    key: &str,
) -> Result<Option<serde_json::Value>> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT value FROM setting WHERE id = ?1 AND deleted = 0")
            .bind(row_id(user_id, key))
            .fetch_optional(conn)
            .await?;
    raw.map(|r| from_json(&r)).transpose()
}
