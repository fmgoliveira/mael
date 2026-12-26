//! Conversation threads.

use mael_proto::{
    AccountId, Address, Bundle, Category, MailboxId, ThreadId, ThreadSummary, Timestamp, WakeReason,
};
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
    /// When the thread last came back from a snooze or a reminder (unix ms, 0 = never).
    pub bumped_at: i64,
    /// Why it came back; shown as a chip until the thread is read.
    pub wake_reason: Option<WakeReason>,
    /// When it returns from a snooze.
    pub snoozed_until: Option<i64>,
    /// When its follow-up reminder fires.
    pub reminder_at: Option<i64>,
    /// Held back by the Gatekeeper.
    pub screened: bool,
    /// Muted by a rule.
    pub muted: bool,
    /// The newest fresh one-time code of the conversation.
    pub code: Option<String>,
    /// Private note on the conversation (never leaves the server).
    pub note: Option<String>,
    /// `receipts`, `deliveries` or `dev`; `None` when the conversation is not bundled.
    pub bundle: Option<Bundle>,
}

impl ThreadRecord {
    /// Where the thread sorts in lists.
    pub fn sort_date(&self) -> i64 {
        self.last_date.max(self.bumped_at)
    }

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
            sort_date: Timestamp(self.sort_date()),
            snoozed_until: self.snoozed_until.map(Timestamp),
            reminder_at: self.reminder_at.map(Timestamp),
            wake_reason: self.wake_reason,
            screened: self.screened,
            muted: self.muted,
            code: self.code.clone(),
            note: self.note.clone(),
            bundle: self.bundle,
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
            bumped_at: r.get("bumped_at"),
            wake_reason: r
                .get::<Option<String>, _>("bump_reason")
                .and_then(|s| enum_from_str(&s).ok()),
            snoozed_until: r.get("snoozed_until"),
            reminder_at: r.get("reminder_at"),
            screened: r.get("screened"),
            muted: r.get("muted"),
            code: r.get("code"),
            note: r.get("note"),
            bundle: r
                .get::<Option<String>, _>("bundle")
                .and_then(|s| enum_from_str(&s).ok()),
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
                             pinned, category, labels, has_attachments, message_count, note)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8, COALESCE((SELECT 1 FROM pin WHERE thread_id = ?1 AND deleted = 0), 0), ?9,?10,?11,?12,
                 (SELECT text FROM thread_note WHERE thread_id = ?1 AND deleted = 0))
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
        "UPDATE thread SET category = ?1, bundle = NULL WHERE id = ?2 AND deleted = 0 AND category IS NOT ?1",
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

/// Stores the bundle of a conversation (`None` = evaluated, no bundle). Bumps the modseq only
/// when what clients see changes. Returns whether it did.
pub async fn set_bundle(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    bundle: Option<Bundle>,
) -> Result<bool> {
    let value = bundle.map(|b| enum_to_str(&b)).unwrap_or_default();
    let before: Option<Option<String>> =
        sqlx::query_scalar("SELECT bundle FROM thread WHERE id = ?1 AND deleted = 0")
            .bind(thread_id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some(before) = before else {
        return Ok(false);
    };
    sqlx::query("UPDATE thread SET bundle = ?1 WHERE id = ?2")
        .bind(&value)
        .bind(thread_id)
        .execute(&mut *conn)
        .await?;
    // NULL and '' both mean "not bundled" to clients.
    if before.unwrap_or_default() == value {
        return Ok(false);
    }
    touch(conn, "thread", "thread", user_id, thread_id, false).await?;
    Ok(true)
}

/// Forgets the bundle of a conversation so it is worked out again.
pub async fn reset_bundle(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
) -> Result<()> {
    let had: Option<String> = sqlx::query_scalar(
        "SELECT bundle FROM thread WHERE id = ?1 AND deleted = 0 AND bundle IS NOT NULL",
    )
    .bind(thread_id)
    .fetch_optional(&mut *conn)
    .await?;
    sqlx::query("UPDATE thread SET bundle = NULL WHERE id = ?1")
        .bind(thread_id)
        .execute(&mut *conn)
        .await?;
    if had.is_some_and(|b| !b.is_empty()) {
        touch(conn, "thread", "thread", user_id, thread_id, false).await?;
    }
    Ok(())
}

/// Notification conversations whose bundle has not been worked out yet, with the sender and
/// subject of their first message: `(thread id, user id, from_addrs JSON, subject)`.
pub async fn list_unbundled(
    conn: &mut SqliteConnection,
    limit: i64,
) -> Result<Vec<(String, String, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.user_id,
                COALESCE((SELECT m.from_addrs FROM message m WHERE m.thread_id = t.id AND m.deleted = 0
                          ORDER BY m.date LIMIT 1), '[]'),
                t.subject
         FROM thread t WHERE t.bundle IS NULL AND t.category = 'notifications' AND t.deleted = 0
         ORDER BY t.id LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Changes one Mael-only column of a thread and bumps its modseq when the value changed.
async fn set_state_column(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    set: &'static str,
    unchanged: &'static str,
    binds: &[Option<i64>],
    reason: Option<&str>,
) -> Result<Upsert> {
    // `set` and `unchanged` are compile-time constants of this module.
    let sql =
        format!("UPDATE thread SET {set} WHERE id = ?1 AND deleted = 0 AND NOT ({unchanged})");
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(thread_id);
    for b in binds {
        q = q.bind(*b);
    }
    if let Some(r) = reason {
        q = q.bind(r.to_owned());
    }
    let res = q.execute(&mut *conn).await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "thread", "thread", user_id, thread_id, false).await?;
    Ok(Upsert::Updated)
}

/// Marks a thread as snoozed until `until`, or clears the snooze.
pub async fn set_snoozed_until(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    until: Option<i64>,
) -> Result<Upsert> {
    set_state_column(
        conn,
        user_id,
        thread_id,
        "snoozed_until = ?2",
        "snoozed_until IS ?2",
        &[until],
        None,
    )
    .await
}

/// Sets or clears the time a follow-up reminder fires.
pub async fn set_reminder_at(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    at: Option<i64>,
) -> Result<Upsert> {
    set_state_column(
        conn,
        user_id,
        thread_id,
        "reminder_at = ?2",
        "reminder_at IS ?2",
        &[at],
        None,
    )
    .await
}

/// Brings a thread to the top of lists as of `at`, remembering why (shown as a chip).
pub async fn bump_thread(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    at: i64,
    reason: WakeReason,
) -> Result<Upsert> {
    set_state_column(
        conn,
        user_id,
        thread_id,
        "bumped_at = ?2, bump_reason = ?3",
        "bumped_at = ?2 AND bump_reason IS ?3",
        &[Some(at)],
        Some(&enum_to_str(&reason)),
    )
    .await
}

/// Removes the "came back" chip of a thread (it was read, dealt with, or answered).
pub async fn clear_wake(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
) -> Result<Upsert> {
    set_state_column(
        conn,
        user_id,
        thread_id,
        "bump_reason = NULL",
        "bump_reason IS NULL",
        &[],
        None,
    )
    .await
}

/// Holds a thread back in "New senders", or releases it.
pub async fn set_screened(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    screened: bool,
) -> Result<Upsert> {
    set_state_column(
        conn,
        user_id,
        thread_id,
        "screened = ?2",
        "screened = ?2",
        &[Some(i64::from(screened))],
        None,
    )
    .await
}

/// Mutes or unmutes notifications of a thread.
pub async fn set_muted(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    muted: bool,
) -> Result<Upsert> {
    set_state_column(
        conn,
        user_id,
        thread_id,
        "muted = ?2",
        "muted = ?2",
        &[Some(i64::from(muted))],
        None,
    )
    .await
}

/// Which threads a list shows (`GET /threads?view=`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    /// Inbox of every account.
    AllInboxes,
    /// Everything of one account.
    Account(String),
    /// Threads with a message in one mailbox.
    Mailbox(String),
    /// Pinned threads.
    Pinned,
    /// Threads with a message in a Drafts mailbox.
    Drafts,
    /// Threads with a message in a Sent mailbox.
    Sent,
    /// Archived ("Done") threads.
    Done,
    /// Threads with a message in a Spam mailbox.
    Spam,
    /// Threads with a message in a Trash mailbox.
    Trash,
    /// Inbox threads of one Smart Inbox category.
    Category(Category),
    /// Snoozed threads.
    Snoozed,
    /// Threads the Gatekeeper holds back.
    NewSenders,
}

impl View {
    /// Parses the `view` query value: `all_inboxes`, `account:<id>`, `mailbox:<id>`, `pinned`,
    /// `drafts`, `sent`, `done`, `spam`, `trash`, `snoozed`, `new_senders` or `category:<people|invitations|notifications|newsletters>`.
    pub fn parse(s: &str) -> Option<View> {
        let (head, arg) = match s.split_once(':') {
            Some((h, a)) if !a.is_empty() => (h, Some(a)),
            Some(_) => return None,
            None => (s, None),
        };
        Some(match (head, arg) {
            ("all_inboxes", None) => View::AllInboxes,
            ("pinned", None) => View::Pinned,
            ("drafts", None) => View::Drafts,
            ("sent", None) => View::Sent,
            ("done", None) => View::Done,
            ("spam", None) => View::Spam,
            ("trash", None) => View::Trash,
            ("snoozed", None) => View::Snoozed,
            ("new_senders", None) => View::NewSenders,
            ("account", Some(a)) => View::Account(a.to_owned()),
            ("mailbox", Some(a)) => View::Mailbox(a.to_owned()),
            ("category", Some(a)) => View::Category(enum_from_str(a).ok()?),
            _ => return None,
        })
    }
}

/// Position after the last row of a page: `(sort_date, id)`.
pub type PageCursor = (i64, String);

/// Inbox threads: something sits in an inbox, or a follow-up reminder brought the thread back
/// (its mail is in Sent, but it is waiting for you here).
fn inbox_clause() -> String {
    format!(
        "({} OR thread.bump_reason = 'reminder')",
        role_clause("inbox")
    )
}

fn role_clause(role: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM json_each(thread.labels) j JOIN mailbox m ON m.id = j.value \
         WHERE m.role = '{role}' AND m.deleted = 0)"
    )
}

/// One page of threads of a view, newest first, ties broken by id. Returns `limit` rows at most;
/// ask for one more than you show to learn whether another page exists.
pub async fn list_page(
    conn: &mut SqliteConnection,
    user_id: &str,
    view: &View,
    after: Option<&PageCursor>,
    limit: u32,
) -> Result<Vec<ThreadRecord>> {
    let (clause, arg): (String, Option<String>) = match view {
        View::AllInboxes => (format!("{} AND thread.screened = 0", inbox_clause()), None),
        View::Account(a) => ("thread.account_id = ?4".to_owned(), Some(a.clone())),
        View::Mailbox(m) => (
            "EXISTS (SELECT 1 FROM json_each(thread.labels) j WHERE j.value = ?4)".to_owned(),
            Some(m.clone()),
        ),
        View::Pinned => ("thread.pinned = 1".to_owned(), None),
        View::Drafts => (role_clause("drafts"), None),
        View::Sent => (role_clause("sent"), None),
        View::Spam => (role_clause("spam"), None),
        View::Trash => (role_clause("trash"), None),
        // Done = filed away (archive, or moved into a folder of its own) and nothing left in the
        // inbox (Gmail keeps archived mail in All Mail together with inbox mail, so the archive
        // alone is not enough). Spam and Trash have their own views.
        View::Done => (
            format!(
                "({} OR {}) AND NOT {} AND NOT {} AND NOT {} AND thread.snoozed_until IS NULL",
                role_clause("archive"),
                role_clause("custom"),
                role_clause("inbox"),
                role_clause("spam"),
                role_clause("trash")
            ),
            None,
        ),
        View::Category(c) => (
            format!(
                "thread.category = ?4 AND thread.screened = 0 AND {}",
                inbox_clause()
            ),
            Some(enum_to_str(c)),
        ),
        View::Snoozed => ("thread.snoozed_until IS NOT NULL".to_owned(), None),
        View::NewSenders => (
            format!("thread.screened = 1 AND {}", role_clause("inbox")),
            None,
        ),
    };
    let sql = format!(
        "SELECT * FROM thread WHERE user_id = ?1 AND deleted = 0 AND {clause}
           AND (?2 IS NULL OR MAX(last_date, bumped_at) < ?2
                OR (MAX(last_date, bumped_at) = ?2 AND id < ?3))
         ORDER BY MAX(last_date, bumped_at) DESC, id DESC LIMIT ?5"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(after.map(|c| c.0))
        .bind(after.map(|c| c.1.clone()))
        .bind(arg)
        .bind(i64::from(limit))
        .fetch_all(conn)
        .await?;
    rows.iter().map(ThreadRecord::from_row).collect()
}
