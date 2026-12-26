//! Files shared by link (#120). The token is never stored, only its SHA-256.

use sha2::{Digest, Sha256};
use sqlx::{Row, SqliteConnection};

use crate::{new_id, Result};

/// A shared file as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFile {
    /// Share id (not the token).
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Blob holding the content.
    pub blob_hash: String,
    /// File name offered to the downloader.
    pub filename: String,
    /// Media type the uploader gave (never used for serving).
    pub mime: String,
    /// Size in bytes.
    pub size: u64,
    /// Creation time, unix ms.
    pub created_at: i64,
    /// Expiry, unix ms.
    pub expires_at: i64,
    /// Revocation time, unix ms.
    pub revoked_at: Option<i64>,
    /// Completed starts of a download.
    pub downloads: i64,
    /// Draft the link was made for.
    pub draft_id: Option<String>,
}

impl SharedFile {
    /// Whether the link still works at `now`.
    pub fn live(&self, now: i64) -> bool {
        self.revoked_at.is_none() && self.expires_at > now
    }
}

/// Lower-case hex SHA-256 of a token, the form kept in the database.
pub fn token_hash(token: &str) -> String {
    let d = Sha256::digest(token.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> SharedFile {
    SharedFile {
        id: r.get("id"),
        user_id: r.get("user_id"),
        blob_hash: r.get("blob_hash"),
        filename: r.get("filename"),
        mime: r.get("mime"),
        size: r.get::<i64, _>("size") as u64,
        created_at: r.get("created_at"),
        expires_at: r.get("expires_at"),
        revoked_at: r.get("revoked_at"),
        downloads: r.get("downloads"),
        draft_id: r.get("draft_id"),
    }
}

/// Bytes hosted by links that still work.
pub async fn used_bytes(conn: &mut SqliteConnection, user_id: &str, now: i64) -> Result<u64> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(size), 0) FROM shared_file
         WHERE user_id = ?1 AND revoked_at IS NULL AND expires_at > ?2",
    )
    .bind(user_id)
    .bind(now)
    .fetch_one(conn)
    .await?;
    Ok(n as u64)
}

/// Records a new share. The caller checked the cap and made `token_hash` from a fresh token.
pub async fn insert(conn: &mut SqliteConnection, s: &SharedFile, token_hash: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO shared_file (id, user_id, token_hash, blob_hash, filename, mime, size,
                                  created_at, expires_at, draft_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )
    .bind(&s.id)
    .bind(&s.user_id)
    .bind(token_hash)
    .bind(&s.blob_hash)
    .bind(&s.filename)
    .bind(&s.mime)
    .bind(s.size as i64)
    .bind(s.created_at)
    .bind(s.expires_at)
    .bind(&s.draft_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The share behind a token hash, whatever its state.
pub async fn by_token_hash(conn: &mut SqliteConnection, hash: &str) -> Result<Option<SharedFile>> {
    let row = sqlx::query("SELECT * FROM shared_file WHERE token_hash = ?1")
        .bind(hash)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(from_row))
}

/// One of the user's shares.
pub async fn get(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> Result<Option<SharedFile>> {
    let row = sqlx::query("SELECT * FROM shared_file WHERE id = ?1 AND user_id = ?2")
        .bind(id)
        .bind(user_id)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(from_row))
}

/// The user's shares, newest first.
pub async fn list(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<SharedFile>> {
    let rows = sqlx::query("SELECT * FROM shared_file WHERE user_id = ?1 ORDER BY created_at DESC")
        .bind(user_id)
        .fetch_all(conn)
        .await?;
    Ok(rows.iter().map(from_row).collect())
}

/// Counts a download.
pub async fn count_download(conn: &mut SqliteConnection, id: &str) -> Result<()> {
    sqlx::query("UPDATE shared_file SET downloads = downloads + 1 WHERE id = ?1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Stops the link from working. Returns whether it was live.
pub async fn revoke(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    now: i64,
) -> Result<bool> {
    let r = sqlx::query(
        "UPDATE shared_file SET revoked_at = ?3 WHERE id = ?1 AND user_id = ?2 AND revoked_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// Revokes the links made for a draft that was never sent. Returns how many.
pub async fn revoke_unsent_for_draft(
    conn: &mut SqliteConnection,
    user_id: &str,
    draft_id: &str,
    now: i64,
) -> Result<u64> {
    let r = sqlx::query(
        "UPDATE shared_file SET revoked_at = ?3
         WHERE user_id = ?1 AND draft_id = ?2 AND sent_at IS NULL AND revoked_at IS NULL",
    )
    .bind(user_id)
    .bind(draft_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(r.rows_affected())
}

/// The draft was queued for sending: its links are in the mail now and stay.
pub async fn mark_sent(
    conn: &mut SqliteConnection,
    user_id: &str,
    draft_id: &str,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE shared_file SET sent_at = ?3 WHERE user_id = ?1 AND draft_id = ?2 AND sent_at IS NULL",
    )
    .bind(user_id)
    .bind(draft_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes shares that expired or were revoked more than `grace_ms` ago and returns their blob
/// hashes. The caller removes a blob only if [`Store::blob_in_use`](crate::Store::blob_in_use) says no row is left.
pub async fn sweep(conn: &mut SqliteConnection, now: i64, grace_ms: i64) -> Result<Vec<String>> {
    let cutoff = now - grace_ms;
    let hashes: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT blob_hash FROM shared_file
         WHERE expires_at <= ?1 OR (revoked_at IS NOT NULL AND revoked_at <= ?1)",
    )
    .bind(cutoff)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM shared_file WHERE expires_at <= ?1 OR (revoked_at IS NOT NULL AND revoked_at <= ?1)",
    )
    .bind(cutoff)
    .execute(&mut *conn)
    .await?;
    Ok(hashes)
}

/// A fresh id for a share.
pub fn new_share_id() -> String {
    new_id()
}
