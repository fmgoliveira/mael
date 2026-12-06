//! Drafts, stored on the server so every device sees them.

use mael_proto::Draft;
use sqlx::{Row, SqliteConnection};

use crate::codec::{from_json, to_json};
use crate::{touch, Result, Upsert};

/// A stored draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRecord {
    /// Owner.
    pub user_id: String,
    /// Account the draft is sent from.
    pub account_id: String,
    /// The draft itself.
    pub draft: Draft,
    /// Last edit, unix ms.
    pub updated_at: i64,
}

/// Creates or replaces a draft.
pub async fn upsert_draft(conn: &mut SqliteConnection, d: &DraftRecord) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM draft WHERE id = ?1")
        .bind(d.draft.id.as_str())
        .fetch_optional(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO draft (id, user_id, account_id, identity_id, data, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET account_id = excluded.account_id,
             identity_id = excluded.identity_id, data = excluded.data,
             updated_at = excluded.updated_at, deleted = 0",
    )
    .bind(d.draft.id.as_str())
    .bind(&d.user_id)
    .bind(&d.account_id)
    .bind(d.draft.identity_id.as_str())
    .bind(to_json(&d.draft))
    .bind(d.updated_at)
    .execute(&mut *conn)
    .await?;
    touch(
        conn,
        "draft",
        "draft",
        &d.user_id,
        d.draft.id.as_str(),
        false,
    )
    .await?;
    Ok(if existed.is_some_and(|x| x == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<DraftRecord> {
    Ok(DraftRecord {
        user_id: r.get("user_id"),
        account_id: r.get("account_id"),
        draft: from_json(r.get::<&str, _>("data"))?,
        updated_at: r.get("updated_at"),
    })
}

/// Loads one live draft.
pub async fn get_draft(conn: &mut SqliteConnection, id: &str) -> Result<Option<DraftRecord>> {
    let row = sqlx::query("SELECT * FROM draft WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(from_row).transpose()
}

/// A user's live drafts, most recently edited first. Drafts waiting in the outbox are not
/// listed: they are on their way out until the send is cancelled.
pub async fn list_drafts(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<DraftRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM draft WHERE user_id = ?1 AND deleted = 0
           AND NOT EXISTS (SELECT 1 FROM outbox o WHERE o.draft_id = draft.id AND o.deleted = 0)
         ORDER BY updated_at DESC, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(from_row).collect()
}

/// Deletes a draft (tombstone). Returns false when it did not exist.
pub async fn delete_draft(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM draft WHERE id = ?1 AND user_id = ?2 AND deleted = 0")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    touch(conn, "draft", "draft", user_id, id, true).await?;
    Ok(true)
}
