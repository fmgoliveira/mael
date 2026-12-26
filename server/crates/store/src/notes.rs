//! Private notes on conversations.
//!
//! A note is plain text of at most [`MAX_NOTE_CHARS`] characters, kept in `thread_note` and
//! mirrored onto `thread.note` (the same arrangement as pins). It never leaves the server: no
//! provider call and no outgoing mail reads it. Note text is never logged.

use sqlx::SqliteConnection;

use crate::{touch, Result};

/// Longest note, in characters.
pub const MAX_NOTE_CHARS: usize = 10_000;

/// Cuts a note to [`MAX_NOTE_CHARS`] characters and trims it. Empty means "no note".
pub fn clean_note(text: &str) -> String {
    text.trim().chars().take(MAX_NOTE_CHARS).collect()
}

/// Sets a conversation's note; empty text removes it. Returns whether anything changed.
pub async fn set_note(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    text: &str,
    now_ms: i64,
) -> Result<bool> {
    let text = clean_note(text);
    let current: Option<Option<String>> = sqlx::query_scalar(
        "SELECT note FROM thread WHERE id = ?1 AND user_id = ?2 AND deleted = 0",
    )
    .bind(thread_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(current) = current else {
        return Ok(false);
    };
    if current.unwrap_or_default() == text {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO thread_note (thread_id, user_id, text, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(thread_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at,
                                              deleted = excluded.deleted",
    )
    .bind(thread_id)
    .bind(user_id)
    .bind(&text)
    .bind(now_ms)
    .bind(text.is_empty())
    .execute(&mut *conn)
    .await?;
    let mirror = (!text.is_empty()).then_some(text);
    sqlx::query("UPDATE thread SET note = ?1 WHERE id = ?2")
        .bind(mirror)
        .bind(thread_id)
        .execute(&mut *conn)
        .await?;
    touch(conn, "thread", "thread", user_id, thread_id, false).await?;
    Ok(true)
}

/// A conversation was merged into another: its note is appended to the other's (blank line
/// between) and removed from the merged one. Does nothing when `from` has no note.
pub async fn merge_note(
    conn: &mut SqliteConnection,
    user_id: &str,
    from: &str,
    into: &str,
    now_ms: i64,
) -> Result<()> {
    let note: Option<String> = sqlx::query_scalar(
        "SELECT text FROM thread_note WHERE thread_id = ?1 AND user_id = ?2 AND deleted = 0",
    )
    .bind(from)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(note) = note.filter(|n| !n.is_empty()) else {
        return Ok(());
    };
    let kept: Option<String> = sqlx::query_scalar(
        "SELECT text FROM thread_note WHERE thread_id = ?1 AND user_id = ?2 AND deleted = 0",
    )
    .bind(into)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let merged = match kept.filter(|k| !k.is_empty()) {
        Some(k) => format!("{k}\n\n{note}"),
        None => note,
    };
    // The target may have been tombstoned or is about to be rebuilt: write the mirror directly.
    sqlx::query(
        "INSERT INTO thread_note (thread_id, user_id, text, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, 0)
         ON CONFLICT(thread_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at, deleted = 0",
    )
    .bind(into)
    .bind(user_id)
    .bind(clean_note(&merged))
    .bind(now_ms)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE thread SET note = ?1 WHERE id = ?2")
        .bind(clean_note(&merged))
        .bind(into)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE thread_note SET deleted = 1, updated_at = ?2 WHERE thread_id = ?1")
        .bind(from)
        .bind(now_ms)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE thread SET note = NULL WHERE id = ?1")
        .bind(from)
        .execute(&mut *conn)
        .await?;
    touch(conn, "thread", "thread", user_id, into, false).await?;
    Ok(())
}
