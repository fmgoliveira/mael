//! Per-sender facts used by the Smart Inbox categorizer.

use mael_proto::Category;
use sqlx::SqliteConnection;

use crate::codec::{enum_from_str, enum_to_str};
use crate::Result;

/// `"email":"<addr>"` as it appears in the JSON address columns (lower-cased).
fn needle(email: &str) -> String {
    format!("\"email\":\"{}\"", email.to_ascii_lowercase())
}

/// The category the user chose for a sender, if any.
pub async fn category_override(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<Option<Category>> {
    let v: Option<Option<String>> = sqlx::query_scalar(
        "SELECT category FROM sender_policy WHERE user_id = ?1 AND email = ?2 AND deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .fetch_optional(conn)
    .await?;
    v.flatten().map(|s| enum_from_str(&s)).transpose()
}

/// Remembers (or replaces) the category the user chose for a sender.
pub async fn set_category_override(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    category: Category,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sender_policy (user_id, email, category) VALUES (?1, ?2, ?3)
         ON CONFLICT(user_id, email) DO UPDATE SET category = excluded.category, deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .bind(enum_to_str(&category))
    .execute(conn)
    .await?;
    Ok(())
}

/// Whether the user ever sent mail (to or cc) to this address, judged by their Sent mailboxes.
pub async fn has_written_to(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<bool> {
    let hit: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM message m
         JOIN message_mailbox mm ON mm.message_id = m.id
         JOIN mailbox b ON b.id = mm.mailbox_id
         WHERE m.user_id = ?1 AND m.deleted = 0 AND b.role = 'sent' AND b.deleted = 0
           AND (instr(lower(m.to_addrs), ?2) > 0 OR instr(lower(m.cc_addrs), ?2) > 0)
         LIMIT 1",
    )
    .bind(user_id)
    .bind(needle(email))
    .fetch_optional(conn)
    .await?;
    Ok(hit.is_some())
}

/// The sender's most recent threads (newest first), at most `limit`.
pub async fn threads_from_sender(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    limit: u32,
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT t.id FROM thread t
         WHERE t.user_id = ?1 AND t.deleted = 0 AND EXISTS (
             SELECT 1 FROM message m WHERE m.thread_id = t.id AND m.deleted = 0
               AND instr(lower(m.from_addrs), ?2) > 0)
         ORDER BY t.last_date DESC LIMIT ?3",
    )
    .bind(user_id)
    .bind(needle(email))
    .bind(i64::from(limit))
    .fetch_all(conn)
    .await?)
}
