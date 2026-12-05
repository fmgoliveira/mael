//! Files uploaded for drafts. The bytes live in the blob store.

use sqlx::{Row, SqliteConnection};

use crate::Result;

/// A stored upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadRecord {
    /// Upload id.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// File name.
    pub filename: String,
    /// Media type.
    pub mime: String,
    /// Size in bytes.
    pub size: u64,
    /// Blob hash of the content.
    pub blob_hash: String,
    /// Upload time, unix ms.
    pub created_at: i64,
}

/// Records an upload.
pub async fn insert_upload(conn: &mut SqliteConnection, u: &UploadRecord) -> Result<()> {
    sqlx::query(
        "INSERT INTO upload (id, user_id, filename, mime, size, blob_hash, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
    )
    .bind(&u.id)
    .bind(&u.user_id)
    .bind(&u.filename)
    .bind(&u.mime)
    .bind(u.size as i64)
    .bind(&u.blob_hash)
    .bind(u.created_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Loads an upload.
pub async fn get_upload(conn: &mut SqliteConnection, id: &str) -> Result<Option<UploadRecord>> {
    let row = sqlx::query("SELECT * FROM upload WHERE id = ?1")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(row.map(|r| UploadRecord {
        id: r.get("id"),
        user_id: r.get("user_id"),
        filename: r.get("filename"),
        mime: r.get("mime"),
        size: r.get::<i64, _>("size") as u64,
        blob_hash: r.get("blob_hash"),
        created_at: r.get("created_at"),
    }))
}

/// Deletes uploads older than `before` that no live draft references. Returns how many.
pub async fn prune_uploads(conn: &mut SqliteConnection, before: i64) -> Result<u64> {
    let res = sqlx::query(
        "DELETE FROM upload WHERE created_at < ?1
           AND NOT EXISTS (SELECT 1 FROM draft d WHERE d.deleted = 0 AND instr(d.data, upload.id) > 0)",
    )
    .bind(before)
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}
