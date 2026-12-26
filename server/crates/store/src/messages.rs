//! Messages, their mailbox placements and cached body references.

use mael_proto::{
    AccountId, Address, MailboxId, Message, MessageFlags, MessageHeaders, MessageId, ThreadId,
    Timestamp,
};
use sqlx::{AssertSqlSafe, Row, SqliteConnection};

use crate::codec::{from_json, to_json};
use crate::{touch, Result, Upsert};

/// A message's presence in one mailbox.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Placement {
    /// Mailbox holding the message.
    pub mailbox_id: String,
    /// Provider id inside that mailbox (IMAP UID as text, Gmail message id, ...).
    pub remote_id: Option<String>,
}

/// Blob-store hashes of cached message content. Server-internal; never part of `changes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyRefs {
    /// Raw RFC 5322 message.
    pub raw: Option<String>,
    /// Sanitized HTML body.
    pub html: Option<String>,
    /// Plain text body.
    pub text: Option<String>,
}

/// A stored message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRecord {
    /// Message id.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Owning account.
    pub account_id: String,
    /// Thread the message belongs to.
    pub thread_id: String,
    /// Parsed headers.
    pub headers: MessageHeaders,
    /// Read/starred/draft/answered flags.
    pub flags: MessageFlags,
    /// Preview text.
    pub snippet: String,
    /// Has attachments.
    pub has_attachments: bool,
    /// Size in bytes.
    pub size: u64,
    /// Mailboxes the message is in.
    pub placements: Vec<Placement>,
    /// Subject with reply/forward prefixes removed, lower-cased (threading fallback key).
    pub subject_norm: String,
    /// The subject carried a reply/forward prefix.
    pub reply_like: bool,
    /// Known trackers in the body; `None` until the body has been analysed.
    pub trackers: Option<Vec<mael_proto::TrackerHit>>,
    /// Phishing hints; `None` until the message has been checked.
    pub warnings: Option<Vec<mael_proto::MessageWarning>>,
    /// One-time code found in the message, while it is still fresh.
    pub code: Option<String>,
}

impl MessageRecord {
    /// The client-facing view.
    pub fn to_proto(&self) -> Message {
        Message {
            id: MessageId::new(&self.id),
            thread_id: ThreadId::new(&self.thread_id),
            account_id: AccountId::new(&self.account_id),
            mailbox_ids: self
                .placements
                .iter()
                .map(|p| MailboxId::new(&p.mailbox_id))
                .collect(),
            headers: self.headers.clone(),
            flags: self.flags,
            snippet: self.snippet.clone(),
            has_attachments: self.has_attachments,
            size: self.size,
            trackers: self.trackers.clone(),
            warnings: self.warnings.clone(),
            code: self.code.clone(),
        }
    }
}

async fn load_placements(conn: &mut SqliteConnection, message_id: &str) -> Result<Vec<Placement>> {
    let rows = sqlx::query(
        "SELECT mailbox_id, remote_id FROM message_mailbox WHERE message_id = ?1 ORDER BY mailbox_id",
    )
    .bind(message_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| Placement {
            mailbox_id: r.get("mailbox_id"),
            remote_id: r.get("remote_id"),
        })
        .collect())
}

fn addrs(r: &sqlx::sqlite::SqliteRow, col: &str) -> Result<Vec<Address>> {
    from_json(r.get::<&str, _>(col))
}

async fn from_row(
    conn: &mut SqliteConnection,
    r: &sqlx::sqlite::SqliteRow,
) -> Result<MessageRecord> {
    let id: String = r.get("id");
    let placements = load_placements(conn, &id).await?;
    Ok(MessageRecord {
        user_id: r.get("user_id"),
        account_id: r.get("account_id"),
        thread_id: r.get("thread_id"),
        headers: MessageHeaders {
            message_id: r.get("msgid_header"),
            subject: r.get("subject"),
            from: addrs(r, "from_addrs")?,
            to: addrs(r, "to_addrs")?,
            cc: addrs(r, "cc_addrs")?,
            bcc: addrs(r, "bcc_addrs")?,
            reply_to: addrs(r, "reply_to_addrs")?,
            date: Timestamp(r.get("date")),
            in_reply_to: r.get("in_reply_to"),
            references: from_json(r.get::<&str, _>("refs"))?,
        },
        flags: MessageFlags {
            seen: r.get("seen"),
            flagged: r.get("flagged"),
            draft: r.get("draft"),
            answered: r.get("answered"),
        },
        snippet: r.get("snippet"),
        has_attachments: r.get("has_attachments"),
        size: r.get::<i64, _>("size") as u64,
        placements,
        subject_norm: r.get("subject_norm"),
        reply_like: r.get("reply_like"),
        trackers: r
            .get::<Option<&str>, _>("trackers")
            .map(from_json)
            .transpose()?,
        warnings: r
            .get::<Option<&str>, _>("warnings")
            .map(from_json)
            .transpose()?,
        code: r.get("code"),
        id,
    })
}

/// Inserts or updates a message and replaces its mailbox placements. Cached body references are
/// left untouched. Modseq only moves when a stored value or the placement set differs.
pub async fn upsert_message(conn: &mut SqliteConnection, m: &MessageRecord) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM message WHERE id = ?1")
        .bind(&m.id)
        .fetch_optional(&mut *conn)
        .await?;
    let h = &m.headers;
    let res = sqlx::query(
        "INSERT INTO message (id, user_id, account_id, thread_id, msgid_header, in_reply_to, refs, subject,
                              from_addrs, to_addrs, cc_addrs, bcc_addrs, reply_to_addrs, date,
                              seen, flagged, draft, answered, snippet, has_attachments, size,
                              subject_norm, reply_like)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23)
         ON CONFLICT(id) DO UPDATE SET thread_id = excluded.thread_id, msgid_header = excluded.msgid_header,
             in_reply_to = excluded.in_reply_to, refs = excluded.refs, subject = excluded.subject,
             from_addrs = excluded.from_addrs, to_addrs = excluded.to_addrs, cc_addrs = excluded.cc_addrs,
             bcc_addrs = excluded.bcc_addrs, reply_to_addrs = excluded.reply_to_addrs, date = excluded.date,
             seen = excluded.seen, flagged = excluded.flagged, draft = excluded.draft,
             answered = excluded.answered, snippet = excluded.snippet,
             has_attachments = excluded.has_attachments, size = excluded.size,
             subject_norm = excluded.subject_norm, reply_like = excluded.reply_like
         WHERE message.deleted = 1 OR message.thread_id IS NOT excluded.thread_id
             OR message.msgid_header IS NOT excluded.msgid_header OR message.in_reply_to IS NOT excluded.in_reply_to
             OR message.refs IS NOT excluded.refs OR message.subject IS NOT excluded.subject
             OR message.from_addrs IS NOT excluded.from_addrs OR message.to_addrs IS NOT excluded.to_addrs
             OR message.cc_addrs IS NOT excluded.cc_addrs OR message.bcc_addrs IS NOT excluded.bcc_addrs
             OR message.reply_to_addrs IS NOT excluded.reply_to_addrs OR message.date IS NOT excluded.date
             OR message.seen IS NOT excluded.seen OR message.flagged IS NOT excluded.flagged
             OR message.draft IS NOT excluded.draft OR message.answered IS NOT excluded.answered
             OR message.snippet IS NOT excluded.snippet OR message.has_attachments IS NOT excluded.has_attachments
             OR message.size IS NOT excluded.size OR message.subject_norm IS NOT excluded.subject_norm
             OR message.reply_like IS NOT excluded.reply_like",
    )
    .bind(&m.id)
    .bind(&m.user_id)
    .bind(&m.account_id)
    .bind(&m.thread_id)
    .bind(&h.message_id)
    .bind(&h.in_reply_to)
    .bind(to_json(&h.references))
    .bind(&h.subject)
    .bind(to_json(&h.from))
    .bind(to_json(&h.to))
    .bind(to_json(&h.cc))
    .bind(to_json(&h.bcc))
    .bind(to_json(&h.reply_to))
    .bind(h.date.0)
    .bind(m.flags.seen)
    .bind(m.flags.flagged)
    .bind(m.flags.draft)
    .bind(m.flags.answered)
    .bind(&m.snippet)
    .bind(m.has_attachments)
    .bind(m.size as i64)
    .bind(&m.subject_norm)
    .bind(m.reply_like)
    .execute(&mut *conn)
    .await?;

    let mut changed = res.rows_affected() > 0;
    let mut wanted = m.placements.clone();
    wanted.sort();
    let current = load_placements(conn, &m.id).await?;
    if current != wanted {
        sqlx::query("DELETE FROM message_mailbox WHERE message_id = ?1")
            .bind(&m.id)
            .execute(&mut *conn)
            .await?;
        for p in &wanted {
            sqlx::query("INSERT INTO message_mailbox (message_id, mailbox_id, user_id, remote_id) VALUES (?1,?2,?3,?4)")
                .bind(&m.id)
                .bind(&p.mailbox_id)
                .bind(&m.user_id)
                .bind(&p.remote_id)
                .execute(&mut *conn)
                .await?;
        }
        // A remote-id-only change is bookkeeping, not client-visible; only mailbox membership is.
        let ids = |v: &[Placement]| v.iter().map(|p| p.mailbox_id.clone()).collect::<Vec<_>>();
        if ids(&current) != ids(&wanted) {
            changed = true;
        }
    }
    if !changed {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "message", "message", &m.user_id, &m.id, false).await?;
    Ok(if existed.is_some_and(|d| d == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

/// Loads one live message with its placements.
pub async fn get_message(conn: &mut SqliteConnection, id: &str) -> Result<Option<MessageRecord>> {
    let row = sqlx::query("SELECT * FROM message WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    match row {
        Some(r) => Ok(Some(from_row(conn, &r).await?)),
        None => Ok(None),
    }
}

/// Live messages of a thread, oldest first.
pub async fn list_thread_messages(
    conn: &mut SqliteConnection,
    thread_id: &str,
) -> Result<Vec<MessageRecord>> {
    let rows =
        sqlx::query("SELECT * FROM message WHERE thread_id = ?1 AND deleted = 0 ORDER BY date, id")
            .bind(thread_id)
            .fetch_all(&mut *conn)
            .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(from_row(conn, r).await?);
    }
    Ok(out)
}

/// Live messages of an account (used by the threader to rebuild groupings).
pub async fn list_account_messages(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<Vec<MessageRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM message WHERE account_id = ?1 AND deleted = 0 ORDER BY date, id",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(from_row(conn, r).await?);
    }
    Ok(out)
}

/// Finds the message with provider id `remote_id` in a mailbox.
pub async fn find_by_remote_id(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
    remote_id: &str,
) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT mm.message_id FROM message_mailbox mm JOIN message m ON m.id = mm.message_id
         WHERE mm.mailbox_id = ?1 AND mm.remote_id = ?2 AND m.deleted = 0",
    )
    .bind(mailbox_id)
    .bind(remote_id)
    .fetch_optional(conn)
    .await?)
}

/// All `(remote id, message id)` pairs known in a mailbox.
pub async fn list_remote_ids(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
) -> Result<Vec<(String, String)>> {
    let rows = sqlx::query(
        "SELECT mm.remote_id, mm.message_id FROM message_mailbox mm JOIN message m ON m.id = mm.message_id
         WHERE mm.mailbox_id = ?1 AND mm.remote_id IS NOT NULL AND m.deleted = 0",
    )
    .bind(mailbox_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| (r.get("remote_id"), r.get("message_id")))
        .collect())
}

/// `(remote id, flags)` of every message placed in a mailbox, for providers that diff against
/// the server state.
pub async fn list_known_flags(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
) -> Result<Vec<(String, MessageFlags)>> {
    let rows = sqlx::query(
        "SELECT mm.remote_id, m.seen, m.flagged, m.draft, m.answered FROM message_mailbox mm
         JOIN message m ON m.id = mm.message_id
         WHERE mm.mailbox_id = ?1 AND mm.remote_id IS NOT NULL AND m.deleted = 0",
    )
    .bind(mailbox_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| {
            (
                r.get("remote_id"),
                MessageFlags {
                    seen: r.get("seen"),
                    flagged: r.get("flagged"),
                    draft: r.get("draft"),
                    answered: r.get("answered"),
                },
            )
        })
        .collect())
}

/// Finds messages of an account by RFC 5322 `Message-ID` header.
pub async fn find_by_header_id(
    conn: &mut SqliteConnection,
    account_id: &str,
    header_id: &str,
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM message WHERE account_id = ?1 AND msgid_header = ?2 AND deleted = 0",
    )
    .bind(account_id)
    .bind(header_id)
    .fetch_all(conn)
    .await?)
}

/// Removes a message from one mailbox; tombstones it when no placement remains.
/// Returns true when the message itself was deleted.
pub async fn remove_placement(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    mailbox_id: &str,
) -> Result<bool> {
    sqlx::query("DELETE FROM message_mailbox WHERE message_id = ?1 AND mailbox_id = ?2")
        .bind(message_id)
        .bind(mailbox_id)
        .execute(&mut *conn)
        .await?;
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM message_mailbox WHERE message_id = ?1")
            .bind(message_id)
            .fetch_one(&mut *conn)
            .await?;
    touch(conn, "message", "message", user_id, message_id, left == 0).await?;
    Ok(left == 0)
}

/// Tombstones a message and drops its placements.
pub async fn delete_message(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM message WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    sqlx::query("DELETE FROM message_mailbox WHERE message_id = ?1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    touch(conn, "message", "message", user_id, id, true).await?;
    Ok(true)
}

/// Records blob hashes of cached content. Server-internal, so modseq is not bumped.
pub async fn set_body_refs(conn: &mut SqliteConnection, id: &str, refs: &BodyRefs) -> Result<()> {
    sqlx::query(
        "UPDATE message SET raw_blob = COALESCE(?1, raw_blob), html_blob = COALESCE(?2, html_blob),
                            text_blob = COALESCE(?3, text_blob) WHERE id = ?4",
    )
    .bind(&refs.raw)
    .bind(&refs.html)
    .bind(&refs.text)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Reads blob hashes of cached content.
pub async fn get_body_refs(conn: &mut SqliteConnection, id: &str) -> Result<BodyRefs> {
    let row = sqlx::query("SELECT raw_blob, html_blob, text_blob FROM message WHERE id = ?1")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(crate::StoreError::NotFound)?;
    Ok(BodyRefs {
        raw: row.get("raw_blob"),
        html: row.get("html_blob"),
        text: row.get("text_blob"),
    })
}

/// Minimal facts about a message used to link it into threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRow {
    /// Message id.
    pub id: String,
    /// Thread it currently belongs to.
    pub thread_id: String,
    /// Header date (unix ms).
    pub date: i64,
    /// Whether its subject had a reply/forward prefix.
    pub reply_like: bool,
    /// It cites other messages (`In-Reply-To` or `References`).
    pub cites: bool,
    /// It carries the provider's conversation id, which alone decides its conversation.
    pub keyed: bool,
}

/// Columns [`link_rows`] reads.
const LINK_COLS: &str = "id, thread_id, date, reply_like, \
     (in_reply_to IS NOT NULL AND in_reply_to <> '') OR refs <> '[]' AS cites, \
     thread_key IS NOT NULL AS keyed";

fn link_rows(rows: &[sqlx::sqlite::SqliteRow]) -> Vec<LinkRow> {
    rows.iter()
        .map(|r| LinkRow {
            id: r.get("id"),
            thread_id: r.get("thread_id"),
            date: r.get("date"),
            reply_like: r.get("reply_like"),
            cites: r.get("cites"),
            keyed: r.get("keyed"),
        })
        .collect()
}

/// Live messages of an account whose `Message-ID` header equals `header_id`.
pub async fn find_links_by_header_id(
    conn: &mut SqliteConnection,
    account_id: &str,
    header_id: &str,
) -> Result<Vec<LinkRow>> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "SELECT {LINK_COLS} FROM message WHERE account_id = ?1 AND msgid_header = ?2 AND deleted = 0"
    )))
    .bind(account_id)
    .bind(header_id)
    .fetch_all(conn)
    .await?;
    Ok(link_rows(&rows))
}

/// Live messages of an account that cite `header_id` in `References` or `In-Reply-To`.
pub async fn find_links_referencing(
    conn: &mut SqliteConnection,
    account_id: &str,
    header_id: &str,
) -> Result<Vec<LinkRow>> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "SELECT {LINK_COLS} FROM message
         WHERE account_id = ?1 AND deleted = 0 AND (in_reply_to = ?2 OR instr(refs, '\"' || ?2 || '\"') > 0)"
    )))
    .bind(account_id)
    .bind(header_id)
    .fetch_all(conn)
    .await?;
    Ok(link_rows(&rows))
}

/// Live messages of an account with the given normalized subject.
pub async fn find_links_by_subject(
    conn: &mut SqliteConnection,
    account_id: &str,
    subject_norm: &str,
) -> Result<Vec<LinkRow>> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "SELECT {LINK_COLS} FROM message WHERE account_id = ?1 AND subject_norm = ?2 AND deleted = 0"
    )))
    .bind(account_id)
    .bind(subject_norm)
    .fetch_all(conn)
    .await?;
    Ok(link_rows(&rows))
}

/// Live messages of an account in the provider conversation `thread_key`.
pub async fn find_links_by_thread_key(
    conn: &mut SqliteConnection,
    account_id: &str,
    thread_key: &str,
) -> Result<Vec<LinkRow>> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "SELECT {LINK_COLS} FROM message WHERE account_id = ?1 AND thread_key = ?2 AND deleted = 0"
    )))
    .bind(account_id)
    .bind(thread_key)
    .fetch_all(conn)
    .await?;
    Ok(link_rows(&rows))
}

/// Records the provider's conversation id of a message. Returns whether it changed.
pub async fn set_thread_key(
    conn: &mut SqliteConnection,
    message_id: &str,
    thread_key: Option<&str>,
) -> Result<bool> {
    let res =
        sqlx::query("UPDATE message SET thread_key = ?2 WHERE id = ?1 AND thread_key IS NOT ?2")
            .bind(message_id)
            .bind(thread_key)
            .execute(conn)
            .await?;
    Ok(res.rows_affected() > 0)
}

/// Records provider conversation ids by provider message id (`(remote id, conversation id)`,
/// any mailbox of the account). Returns how many messages changed.
pub async fn set_thread_keys_by_remote(
    conn: &mut SqliteConnection,
    account_id: &str,
    keys: &[(String, String)],
) -> Result<u64> {
    let mut n = 0;
    for (remote_id, key) in keys {
        n += sqlx::query(
            "UPDATE message SET thread_key = ?3
             WHERE thread_key IS NOT ?3 AND id IN (
                 SELECT mm.message_id FROM message_mailbox mm JOIN mailbox b ON b.id = mm.mailbox_id
                 WHERE b.account_id = ?1 AND mm.remote_id = ?2)",
        )
        .bind(account_id)
        .bind(remote_id)
        .bind(key)
        .execute(&mut *conn)
        .await?
        .rows_affected();
    }
    Ok(n)
}

/// What re-threading needs of a stored message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadingRow {
    /// Message id.
    pub id: String,
    /// Thread it currently belongs to.
    pub thread_id: String,
    /// `Message-ID` header.
    pub message_id: Option<String>,
    /// `In-Reply-To` header.
    pub in_reply_to: Option<String>,
    /// `References` header ids.
    pub references: Vec<String>,
    /// Normalized subject.
    pub subject_norm: String,
    /// The subject had a reply/forward prefix.
    pub reply_like: bool,
    /// Header date (unix ms).
    pub date: i64,
    /// Provider conversation id.
    pub thread_key: Option<String>,
}

/// Every live message of an account, for re-threading.
pub async fn list_threading_rows(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<Vec<ThreadingRow>> {
    let rows = sqlx::query(
        "SELECT id, thread_id, msgid_header, in_reply_to, refs, subject_norm, reply_like, date, thread_key
         FROM message WHERE account_id = ?1 AND deleted = 0",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(ThreadingRow {
                id: r.get("id"),
                thread_id: r.get("thread_id"),
                message_id: r.get("msgid_header"),
                in_reply_to: r.get("in_reply_to"),
                references: from_json(r.get::<&str, _>("refs"))?,
                subject_norm: r.get("subject_norm"),
                reply_like: r.get("reply_like"),
                date: r.get("date"),
                thread_key: r.get("thread_key"),
            })
        })
        .collect()
}

/// Moves one message to another thread (no-op when it is already there).
pub async fn set_message_thread(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    thread_id: &str,
) -> Result<bool> {
    let res = sqlx::query("UPDATE message SET thread_id = ?2 WHERE id = ?1 AND thread_id <> ?2")
        .bind(message_id)
        .bind(thread_id)
        .execute(&mut *conn)
        .await?;
    if res.rows_affected() == 0 {
        return Ok(false);
    }
    touch(conn, "message", "message", user_id, message_id, false).await?;
    Ok(true)
}

/// Date of the oldest live message in a thread.
pub async fn thread_first_date(
    conn: &mut SqliteConnection,
    thread_id: &str,
) -> Result<Option<i64>> {
    Ok(
        sqlx::query_scalar("SELECT MIN(date) FROM message WHERE thread_id = ?1 AND deleted = 0")
            .bind(thread_id)
            .fetch_one(conn)
            .await?,
    )
}

/// Moves every live message of `from` into `to`. Returns how many moved.
pub async fn reassign_thread(
    conn: &mut SqliteConnection,
    user_id: &str,
    from: &str,
    to: &str,
) -> Result<u64> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM message WHERE thread_id = ?1 AND deleted = 0")
            .bind(from)
            .fetch_all(&mut *conn)
            .await?;
    for id in &ids {
        sqlx::query("UPDATE message SET thread_id = ?1 WHERE id = ?2")
            .bind(to)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        touch(conn, "message", "message", user_id, id, false).await?;
    }
    Ok(ids.len() as u64)
}

/// A message whose body has not been downloaded yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingBody {
    /// Message id.
    pub message_id: String,
    /// Local mailbox id holding it.
    pub mailbox_id: String,
    /// Provider id inside that mailbox.
    pub remote_id: String,
}

/// Newest messages of an account (dated `since` or later) whose raw body is not cached.
pub async fn list_missing_bodies(
    conn: &mut SqliteConnection,
    account_id: &str,
    since: i64,
    limit: u32,
) -> Result<Vec<MissingBody>> {
    let rows = sqlx::query(
        "SELECT m.id, mm.mailbox_id, mm.remote_id FROM message m JOIN message_mailbox mm ON mm.message_id = m.id
         WHERE m.account_id = ?1 AND m.deleted = 0 AND m.raw_blob IS NULL AND m.date >= ?2 AND mm.remote_id IS NOT NULL
         GROUP BY m.id ORDER BY m.date DESC LIMIT ?3",
    )
    .bind(account_id)
    .bind(since)
    .bind(i64::from(limit))
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| MissingBody {
            message_id: r.get("id"),
            mailbox_id: r.get("mailbox_id"),
            remote_id: r.get("remote_id"),
        })
        .collect())
}

/// Condition (on `message m`) for a message stored without any header: no subject, sender,
/// recipients or Message-ID. Matches the partial index `message_headerless`.
const HEADERLESS: &str = "m.deleted = 0 AND m.subject = '' AND m.from_addrs = '[]' \
     AND m.to_addrs = '[]' AND m.msgid_header IS NULL";

/// Messages of an account stored without headers and without a cached body, newest placement
/// first. Fetching their body restores the headers (see `mael_sync::ingest::store_body`).
pub async fn list_headerless(
    conn: &mut SqliteConnection,
    account_id: &str,
    limit: u32,
) -> Result<Vec<MissingBody>> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "SELECT m.id, mm.mailbox_id, mm.remote_id FROM message m
         JOIN message_mailbox mm ON mm.message_id = m.id
         WHERE m.account_id = ?1 AND {HEADERLESS} AND m.raw_blob IS NULL
             AND mm.remote_id IS NOT NULL
         GROUP BY m.id ORDER BY m.id LIMIT ?2"
    )))
    .bind(account_id)
    .bind(i64::from(limit))
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| MissingBody {
            message_id: r.get("id"),
            mailbox_id: r.get("mailbox_id"),
            remote_id: r.get("remote_id"),
        })
        .collect())
}

/// Messages stored without headers whose full message is cached: `(message id, raw blob)`.
pub async fn list_headerless_with_body(
    conn: &mut SqliteConnection,
) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "SELECT m.id, m.raw_blob FROM message m WHERE {HEADERLESS} AND m.raw_blob IS NOT NULL"
    )))
    .fetch_all(conn)
    .await?)
}

/// How many messages of an account (dated `since` or later) still lack a cached body.
pub async fn count_missing_bodies(
    conn: &mut SqliteConnection,
    account_id: &str,
    since: i64,
) -> Result<u64> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM message m WHERE m.account_id = ?1 AND m.deleted = 0 AND m.raw_blob IS NULL AND m.date >= ?2
         AND EXISTS (SELECT 1 FROM message_mailbox mm WHERE mm.message_id = m.id AND mm.remote_id IS NOT NULL)",
    )
    .bind(account_id)
    .bind(since)
    .fetch_one(conn)
    .await?;
    Ok(n as u64)
}

/// Sets a message's flags. `Unchanged` when they already match.
pub async fn set_message_flags(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    flags: MessageFlags,
) -> Result<Upsert> {
    let res = sqlx::query(
        "UPDATE message SET seen = ?1, flagged = ?2, draft = ?3, answered = ?4
         WHERE id = ?5 AND deleted = 0
           AND (seen IS NOT ?1 OR flagged IS NOT ?2 OR draft IS NOT ?3 OR answered IS NOT ?4)",
    )
    .bind(flags.seen)
    .bind(flags.flagged)
    .bind(flags.draft)
    .bind(flags.answered)
    .bind(message_id)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "message", "message", user_id, message_id, false).await?;
    Ok(Upsert::Updated)
}

/// Moves a message's placement from one mailbox to another, optimistically. The new placement
/// has no remote id until the next sync of the destination adopts the provider's copy.
pub async fn move_placement(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    from_mailbox: &str,
    to_mailbox: &str,
) -> Result<()> {
    sqlx::query("DELETE FROM message_mailbox WHERE message_id = ?1 AND mailbox_id = ?2")
        .bind(message_id)
        .bind(from_mailbox)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO message_mailbox (message_id, mailbox_id, user_id, remote_id)
         VALUES (?1, ?2, ?3, NULL) ON CONFLICT(message_id, mailbox_id) DO NOTHING",
    )
    .bind(message_id)
    .bind(to_mailbox)
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    touch(conn, "message", "message", user_id, message_id, false).await?;
    Ok(())
}

/// Undoes [`move_placement`] after the provider refused the move.
pub async fn restore_placement(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    from_mailbox: &str,
    from_remote_id: Option<&str>,
    to_mailbox: &str,
) -> Result<()> {
    sqlx::query("DELETE FROM message_mailbox WHERE message_id = ?1 AND mailbox_id = ?2")
        .bind(message_id)
        .bind(to_mailbox)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO message_mailbox (message_id, mailbox_id, user_id, remote_id)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(message_id, mailbox_id) DO UPDATE SET remote_id = excluded.remote_id",
    )
    .bind(message_id)
    .bind(from_mailbox)
    .bind(user_id)
    .bind(from_remote_id)
    .execute(&mut *conn)
    .await?;
    touch(conn, "message", "message", user_id, message_id, false).await?;
    Ok(())
}

/// A message placed optimistically in `mailbox_id` (no remote id yet) whose `Message-ID` header
/// is `header_id`: the provider's copy that a sync just found.
pub async fn find_pending_placement(
    conn: &mut SqliteConnection,
    account_id: &str,
    mailbox_id: &str,
    header_id: &str,
) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT m.id FROM message m JOIN message_mailbox mm ON mm.message_id = m.id
         WHERE m.account_id = ?1 AND mm.mailbox_id = ?2 AND mm.remote_id IS NULL
           AND m.msgid_header = ?3 AND m.deleted = 0 LIMIT 1",
    )
    .bind(account_id)
    .bind(mailbox_id)
    .bind(header_id)
    .fetch_optional(conn)
    .await?)
}

/// Adds a message to a mailbox it was not in (a label or a copy). `remote_id` is `None` until the
/// next sync of that mailbox reports it.
pub async fn add_placement(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    mailbox_id: &str,
    remote_id: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO message_mailbox (message_id, mailbox_id, user_id, remote_id)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(message_id, mailbox_id) DO UPDATE SET remote_id = COALESCE(excluded.remote_id, remote_id)",
    )
    .bind(message_id)
    .bind(mailbox_id)
    .bind(user_id)
    .bind(remote_id)
    .execute(&mut *conn)
    .await?;
    touch(conn, "message", "message", user_id, message_id, false).await?;
    Ok(())
}

/// Stores the trackers found in a message body. Messages in a Sent mailbox and drafts are stored
/// as "none" whatever was found, so no chip is shown on mail Francisco wrote. Clients are only
/// told (modseq bump) when a message gains or changes hits.
pub async fn set_trackers(
    conn: &mut SqliteConnection,
    id: &str,
    hits: &[mael_proto::TrackerHit],
) -> Result<()> {
    let own = is_own_message(conn, id).await?;
    let hits = if own { &[][..] } else { hits };
    let json = to_json(&hits);
    let before: Option<(Option<String>, String)> =
        sqlx::query_as("SELECT trackers, user_id FROM message WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some((before, user_id)) = before else {
        return Ok(());
    };
    if before.as_deref() == Some(json.as_str()) {
        return Ok(());
    }
    sqlx::query("UPDATE message SET trackers = ?1 WHERE id = ?2")
        .bind(&json)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    if !hits.is_empty() {
        touch(conn, "message", "message", &user_id, id, false).await?;
    }
    Ok(())
}

/// Messages with a cached HTML body that has not been analysed for trackers yet, as
/// `(message id, sanitized html blob)`, at most `limit`.
pub async fn list_unanalysed(
    conn: &mut SqliteConnection,
    limit: i64,
) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, html_blob FROM message WHERE trackers IS NULL AND html_blob IS NOT NULL AND deleted = 0
         ORDER BY id LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Stores the phishing hints of a message. Clients are told (modseq bump) when the list changes
/// to or from non-empty.
pub async fn set_warnings(
    conn: &mut SqliteConnection,
    id: &str,
    warnings: &[mael_proto::MessageWarning],
) -> Result<()> {
    let json = to_json(&warnings);
    let before: Option<(Option<String>, String)> =
        sqlx::query_as("SELECT warnings, user_id FROM message WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some((before, user_id)) = before else {
        return Ok(());
    };
    if before.as_deref() == Some(json.as_str()) {
        return Ok(());
    }
    let had = before.as_deref().is_some_and(|b| b != "[]");
    sqlx::query("UPDATE message SET warnings = ?1 WHERE id = ?2")
        .bind(&json)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    if had || !warnings.is_empty() {
        touch(conn, "message", "message", &user_id, id, false).await?;
    }
    Ok(())
}

/// Messages with a cached raw body that have not been checked for phishing hints yet, as
/// `(message id, raw blob)`, at most `limit`.
pub async fn list_unwarned(
    conn: &mut SqliteConnection,
    limit: i64,
) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, raw_blob FROM message WHERE warnings IS NULL AND raw_blob IS NOT NULL AND deleted = 0
         ORDER BY id LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Whether a message is one the user wrote: a draft or in a Sent mailbox.
pub async fn is_own_message(conn: &mut SqliteConnection, id: &str) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT m.draft OR EXISTS (SELECT 1 FROM message_mailbox mm JOIN mailbox b ON b.id = mm.mailbox_id
                                   WHERE mm.message_id = m.id AND b.role = 'sent')
         FROM message m WHERE m.id = ?1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .unwrap_or(false))
}

/// Clears the phishing hints of every message from `email` (the sender was trusted).
pub async fn clear_warnings_from(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<()> {
    let needle = format!("\"email\":\"{}\"", email.to_ascii_lowercase());
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM message WHERE user_id = ?1 AND deleted = 0 AND warnings IS NOT NULL AND warnings != '[]'
           AND instr(lower(from_addrs), ?2) > 0",
    )
    .bind(user_id)
    .bind(needle)
    .fetch_all(&mut *conn)
    .await?;
    for id in ids {
        set_warnings(conn, &id, &[]).await?;
    }
    Ok(())
}

/// Sets or clears the one-time code of a message; clients are told when it changes.
pub async fn set_code(conn: &mut SqliteConnection, id: &str, code: Option<&str>) -> Result<bool> {
    let before: Option<(Option<String>, String)> =
        sqlx::query_as("SELECT code, user_id FROM message WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some((before, user_id)) = before else {
        return Ok(false);
    };
    if before.as_deref() == code {
        return Ok(false);
    }
    sqlx::query("UPDATE message SET code = ?1 WHERE id = ?2")
        .bind(code)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    touch(conn, "message", "message", &user_id, id, false).await?;
    // The conversation shows the newest fresh code of its messages.
    let thread: Option<String> = sqlx::query_scalar("SELECT thread_id FROM message WHERE id = ?1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    if let Some(thread) = thread {
        let newest: Option<String> = sqlx::query_scalar(
            "SELECT code FROM message WHERE thread_id = ?1 AND deleted = 0 AND code IS NOT NULL
             ORDER BY date DESC, id LIMIT 1",
        )
        .bind(&thread)
        .fetch_optional(&mut *conn)
        .await?;
        let res = sqlx::query("UPDATE thread SET code = ?1 WHERE id = ?2 AND code IS NOT ?1")
            .bind(&newest)
            .bind(&thread)
            .execute(&mut *conn)
            .await?;
        if res.rows_affected() > 0 {
            touch(conn, "thread", "thread", &user_id, &thread, false).await?;
        }
    }
    Ok(true)
}
