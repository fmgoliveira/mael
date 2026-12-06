//! Cache of sender pictures.

use sqlx::{Row, SqliteConnection};

use crate::Result;

/// What the cache knows about an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cached {
    /// A picture.
    Photo {
        /// Media type.
        content_type: String,
        /// Image bytes.
        bytes: Vec<u8>,
    },
    /// Providers were asked and have none.
    None,
}

/// Looks an address up; rows fetched before `min_fetched_at` (unix ms) count as missing.
pub async fn get(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    min_fetched_at: i64,
) -> Result<Option<Cached>> {
    let row = sqlx::query(
        "SELECT content_type, bytes FROM avatar WHERE user_id = ?1 AND email = ?2 AND fetched_at >= ?3",
    )
    .bind(user_id)
    .bind(email)
    .bind(min_fetched_at)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|r| {
        match (
            r.get::<Option<String>, _>("content_type"),
            r.get::<Option<Vec<u8>>, _>("bytes"),
        ) {
            (Some(content_type), Some(bytes)) => Cached::Photo {
                content_type,
                bytes,
            },
            _ => Cached::None,
        }
    }))
}

/// Remembers a picture, or that there is none (`photo` is `None`).
pub async fn put(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    photo: Option<(&str, &[u8])>,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO avatar (user_id, email, content_type, bytes, fetched_at) VALUES (?1,?2,?3,?4,?5)
         ON CONFLICT(user_id, email) DO UPDATE SET content_type = excluded.content_type,
             bytes = excluded.bytes, fetched_at = excluded.fetched_at",
    )
    .bind(user_id)
    .bind(email)
    .bind(photo.map(|p| p.0))
    .bind(photo.map(|p| p.1))
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}
