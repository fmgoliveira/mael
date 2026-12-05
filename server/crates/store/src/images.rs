//! Cache of images fetched by the image proxy.

use sqlx::{Row, SqliteConnection};

use crate::Result;

/// A cached image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedImage {
    /// Blob hash of the bytes.
    pub blob_hash: String,
    /// Media type seen when it was fetched.
    pub content_type: String,
}

/// Looks up an image by the SHA-256 (hex) of its source URL; entries older than `min_fetched_at`
/// (unix ms) count as missing.
pub async fn get_cached(
    conn: &mut SqliteConnection,
    url_hash: &str,
    min_fetched_at: i64,
) -> Result<Option<CachedImage>> {
    let row = sqlx::query(
        "SELECT blob_hash, content_type FROM img_cache WHERE url_hash = ?1 AND fetched_at >= ?2",
    )
    .bind(url_hash)
    .bind(min_fetched_at)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|r| CachedImage {
        blob_hash: r.get("blob_hash"),
        content_type: r.get("content_type"),
    }))
}

/// Remembers an image.
pub async fn put_cached(
    conn: &mut SqliteConnection,
    url_hash: &str,
    image: &CachedImage,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO img_cache (url_hash, blob_hash, content_type, fetched_at) VALUES (?1,?2,?3,?4)
         ON CONFLICT(url_hash) DO UPDATE SET blob_hash = excluded.blob_hash,
             content_type = excluded.content_type, fetched_at = excluded.fetched_at",
    )
    .bind(url_hash)
    .bind(&image.blob_hash)
    .bind(&image.content_type)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Forgets entries fetched before `before` (unix ms). Their blobs are collected by the next GC.
pub async fn prune(conn: &mut SqliteConnection, before: i64) -> Result<u64> {
    Ok(sqlx::query("DELETE FROM img_cache WHERE fetched_at < ?1")
        .bind(before)
        .execute(conn)
        .await?
        .rows_affected())
}
