//! Conversation threads.

use mael_proto::{AccountId, Address, Category, MailboxId, ThreadId, ThreadSummary, Timestamp};
use sqlx::{Row, SqliteConnection};

use crate::codec::{enum_from_str, enum_to_str, from_json, to_json};
use crate::{touch, Result, Upsert};

/// A stored thread. `pinned` is Mael-only state and is never written by [`upsert_thread`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRecord {
    /// Thread id.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Owning account.
    pub account_id: String,
    /// Subject of the thread.
    pub subject: String,
    /// People in the thread, most recent first.
    pub participants: Vec<Address>,
    /// Preview of the newest message.
    pub snippet: String,
    /// Date of the newest message (unix ms).
    pub last_date: i64,
    /// Any unread message.
    pub unread: bool,
    /// Pinned by the user.
    pub pinned: bool,
    /// Smart Inbox category.
    pub category: Category,
    /// Mailboxes holding at least one message of the thread.
    pub labels: Vec<String>,
    /// Any attachment present.
    pub has_attachments: bool,
    /// Number of messages.
    pub message_count: u32,
}

impl ThreadRecord {
    /// The client-facing summary.
    pub fn to_proto(&self) -> ThreadSummary {
        ThreadSummary {
            id: ThreadId::new(&self.id),
            account_id: AccountId::new(&self.account_id),
            subject: self.subject.clone(),
            participants: self.participants.clone(),
            snippet: self.snippet.clone(),
            last_date: Timestamp(self.last_date),
            unread: self.unread,
            pinned: self.pinned,
            category: self.category,
            labels: self.labels.iter().map(MailboxId::new).collect(),
            has_attachments: self.has_attachments,
            message_count: self.message_count,
        }
    }

    pub(crate) fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<Self> {
        Ok(Self {
            id: r.get("id"),
            user_id: r.get("user_id"),
            account_id: r.get("account_id"),
            subject: r.get("subject"),
            participants: from_json(r.get::<&str, _>("participants"))?,
            snippet: r.get("snippet"),
            last_date: r.get("last_date"),
            unread: r.get("unread"),
            pinned: r.get("pinned"),
            category: enum_from_str(r.get::<&str, _>("category"))?,
            labels: from_json(r.get::<&str, _>("labels"))?,
            has_attachments: r.get("has_attachments"),
            message_count: r.get::<i64, _>("message_count") as u32,
        })
    }
}

/// Inserts or updates a thread's derived fields. Leaves `pinned` alone.
pub async fn upsert_thread(conn: &mut SqliteConnection, t: &ThreadRecord) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM thread WHERE id = ?1")
        .bind(&t.id)
        .fetch_optional(&mut *conn)
        .await?;
    let res = sqlx::query(
        "INSERT INTO thread (id, user_id, account_id, subject, participants, snippet, last_date, unread,
                             pinned, category, labels, has_attachments, message_count)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8, COALESCE((SELECT 1 FROM pin WHERE thread_id = ?1 AND deleted = 0), 0), ?9,?10,?11,?12)
         ON CONFLICT(id) DO UPDATE SET account_id = excluded.account_id, subject = excluded.subject,
             participants = excluded.participants, snippet = excluded.snippet, last_date = excluded.last_date,
             unread = excluded.unread, category = excluded.category, labels = excluded.labels,
             has_attachments = excluded.has_attachments, message_count = excluded.message_count
         WHERE thread.deleted = 1 OR thread.account_id IS NOT excluded.account_id
             OR thread.subject IS NOT excluded.subject OR thread.participants IS NOT excluded.participants
             OR thread.snippet IS NOT excluded.snippet OR thread.last_date IS NOT excluded.last_date
             OR thread.unread IS NOT excluded.unread OR thread.category IS NOT excluded.category
             OR thread.labels IS NOT excluded.labels OR thread.has_attachments IS NOT excluded.has_attachments
             OR thread.message_count IS NOT excluded.message_count",
    )
    .bind(&t.id)
    .bind(&t.user_id)
    .bind(&t.account_id)
    .bind(&t.subject)
    .bind(to_json(&t.participants))
    .bind(&t.snippet)
    .bind(t.last_date)
    .bind(t.unread)
    .bind(enum_to_str(&t.category))
    .bind(to_json(&t.labels))
    .bind(t.has_attachments)
    .bind(i64::from(t.message_count))
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "thread", "thread", &t.user_id, &t.id, false).await?;
    Ok(if existed.is_some_and(|d| d == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

/// Loads one live thread.
pub async fn get_thread(conn: &mut SqliteConnection, id: &str) -> Result<Option<ThreadRecord>> {
    let row = sqlx::query("SELECT * FROM thread WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(ThreadRecord::from_row).transpose()
}

/// Tombstones a thread (for example after its last message disappeared).
pub async fn delete_thread(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM thread WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    touch(conn, "thread", "thread", user_id, id, true).await?;
    Ok(true)
}

/// Pins or unpins a thread. Mael-only state: it lives in the `pin` table, so it survives
/// provider resyncs, and is mirrored onto `thread.pinned` for list queries.
pub async fn set_pinned(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    pinned: bool,
    now: i64,
) -> Result<Upsert> {
    let current: Option<bool> =
        sqlx::query_scalar("SELECT pinned FROM thread WHERE id = ?1 AND deleted = 0")
            .bind(thread_id)
            .fetch_optional(&mut *conn)
            .await?;
    match current {
        None => return Ok(Upsert::Unchanged),
        Some(p) if p == pinned => return Ok(Upsert::Unchanged),
        Some(_) => {}
    }
    sqlx::query(
        "INSERT INTO pin (thread_id, user_id, pinned_at, deleted) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(thread_id) DO UPDATE SET pinned_at = excluded.pinned_at, deleted = excluded.deleted",
    )
    .bind(thread_id)
    .bind(user_id)
    .bind(now)
    .bind(!pinned)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE thread SET pinned = ?1 WHERE id = ?2")
        .bind(pinned)
        .bind(thread_id)
        .execute(&mut *conn)
        .await?;
    touch(conn, "thread", "thread", user_id, thread_id, false).await?;
    Ok(Upsert::Updated)
}

/// Sets the category of a thread (Smart Inbox).
pub async fn set_category(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    category: Category,
) -> Result<Upsert> {
    let res = sqlx::query(
        "UPDATE thread SET category = ?1 WHERE id = ?2 AND deleted = 0 AND category IS NOT ?1",
    )
    .bind(enum_to_str(&category))
    .bind(thread_id)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "thread", "thread", user_id, thread_id, false).await?;
    Ok(Upsert::Updated)
}
