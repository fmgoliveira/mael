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

/// How the user wants a sender bundled: `none` (never), a bundle name, or `None` (automatic).
pub async fn bundle_override(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<Option<String>> {
    Ok(sqlx::query_scalar::<_, Option<String>>(
        "SELECT bundle FROM sender_policy WHERE user_id = ?1 AND email = ?2 AND deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .fetch_optional(conn)
    .await?
    .flatten())
}

/// Remembers how a sender is bundled (`None` forgets the choice).
pub async fn set_bundle_override(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    choice: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sender_policy (user_id, email, bundle) VALUES (?1, ?2, ?3)
         ON CONFLICT(user_id, email) DO UPDATE SET bundle = excluded.bundle, deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .bind(choice)
    .execute(conn)
    .await?;
    Ok(())
}

/// Forgets the category the user chose for a sender.
pub async fn clear_category_override(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<()> {
    sqlx::query("UPDATE sender_policy SET category = NULL WHERE user_id = ?1 AND email = ?2")
        .bind(user_id)
        .bind(email.to_ascii_lowercase())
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

/// What the user decided about a sender in the Gatekeeper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SenderPolicy {
    /// No decision.
    None,
    /// Accepted: mail goes to the inbox.
    Allow,
    /// Blocked: mail is moved out of the way.
    Block,
}

/// The Gatekeeper decision for a sender.
pub async fn sender_policy(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<SenderPolicy> {
    let p: Option<String> = sqlx::query_scalar(
        "SELECT policy FROM sender_policy WHERE user_id = ?1 AND email = ?2 AND deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .fetch_optional(conn)
    .await?;
    Ok(match p.as_deref() {
        Some("allow") => SenderPolicy::Allow,
        Some("block") => SenderPolicy::Block,
        _ => SenderPolicy::None,
    })
}

/// Records a Gatekeeper decision (keeps a category override the sender may also have).
pub async fn set_sender_policy(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    policy: SenderPolicy,
) -> Result<()> {
    let text = match policy {
        SenderPolicy::None => "none",
        SenderPolicy::Allow => "allow",
        SenderPolicy::Block => "block",
    };
    sqlx::query(
        "INSERT INTO sender_policy (user_id, email, policy) VALUES (?1, ?2, ?3)
         ON CONFLICT(user_id, email) DO UPDATE SET policy = excluded.policy, deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .bind(text)
    .execute(conn)
    .await?;
    Ok(())
}

/// Whether the user has dealt with this address before: it wrote to them in a conversation
/// that was let in, they wrote to it, or it is a person from their address book. Conversations
/// the Gatekeeper still holds back do not count, or a second mail would sneak past it.
pub async fn is_known_sender(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    except_thread: &str,
) -> Result<bool> {
    let email = email.to_ascii_lowercase();
    let seen: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM message m JOIN thread t ON t.id = m.thread_id AND t.deleted = 0
         WHERE m.user_id = ?1 AND m.deleted = 0 AND m.thread_id != ?3 AND t.screened = 0
           AND (instr(lower(m.from_addrs), ?2) > 0 OR instr(lower(m.to_addrs), ?2) > 0
                OR instr(lower(m.cc_addrs), ?2) > 0)
         LIMIT 1",
    )
    .bind(user_id)
    .bind(needle(&email))
    .bind(except_thread)
    .fetch_optional(&mut *conn)
    .await?;
    if seen.is_some() {
        return Ok(true);
    }
    let contact: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM contact WHERE user_id = ?1 AND lower(email) = ?2 AND deleted = 0
           AND (sent_count > 0 OR source != 'history') LIMIT 1",
    )
    .bind(user_id)
    .bind(&email)
    .fetch_optional(conn)
    .await?;
    Ok(contact.is_some())
}

/// Threads the Gatekeeper holds back whose first message came from `email`.
pub async fn screened_threads_from(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT t.id FROM thread t
         WHERE t.user_id = ?1 AND t.deleted = 0 AND t.screened = 1 AND EXISTS (
             SELECT 1 FROM message m WHERE m.thread_id = t.id AND m.deleted = 0
               AND instr(lower(m.from_addrs), ?2) > 0)
         ORDER BY t.last_date DESC",
    )
    .bind(user_id)
    .bind(needle(email))
    .fetch_all(conn)
    .await?)
}

/// Whether the user trusts this sender: it never gets phishing hints.
pub async fn is_trusted_sender(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<bool> {
    let t: Option<i64> = sqlx::query_scalar(
        "SELECT trusted FROM sender_policy WHERE user_id = ?1 AND email = ?2 AND deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .fetch_optional(conn)
    .await?;
    Ok(t.unwrap_or(0) != 0)
}

/// Marks a sender as trusted (keeps any Gatekeeper decision or category override it has).
pub async fn set_trusted_sender(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sender_policy (user_id, email, policy, trusted) VALUES (?1, ?2, 'none', 1)
         ON CONFLICT(user_id, email) DO UPDATE SET trusted = 1, deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .execute(conn)
    .await?;
    Ok(())
}

/// Most domains of known correspondents handed to the phishing check.
pub const KNOWN_DOMAINS_MAX: usize = 500;

/// Domains of the people the user has written to, most recent first (at most
/// [`KNOWN_DOMAINS_MAX`]), lower-case host names.
pub async fn known_domains(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<String>> {
    let emails: Vec<String> = sqlx::query_scalar(
        "SELECT lower(email) FROM contact WHERE user_id = ?1 AND deleted = 0 AND sent_count > 0
         ORDER BY last_used DESC LIMIT ?2",
    )
    .bind(user_id)
    .bind((KNOWN_DOMAINS_MAX * 3) as i64)
    .fetch_all(conn)
    .await?;
    let mut out: Vec<String> = Vec::new();
    for e in emails {
        if let Some((_, d)) = e.rsplit_once('@') {
            if !out.iter().any(|x| x == d) {
                out.push(d.to_owned());
            }
        }
        if out.len() >= KNOWN_DOMAINS_MAX {
            break;
        }
    }
    Ok(out)
}

// ---- newsletter cleanup ----

/// What the newsletter aggregate counts.
#[derive(Debug, Clone, Default)]
pub struct NewsletterQuery {
    /// Only messages at or after this time (epoch ms); `None` is all time.
    pub since: Option<i64>,
    /// Only one account.
    pub account_id: Option<String>,
    /// Keep people the user has written to in the list.
    pub include_people: bool,
    /// The user's own addresses (never listed).
    pub own: Vec<String>,
}

/// One sender of the aggregate, unsorted.
#[derive(Debug, Clone)]
pub struct NewsletterRow {
    /// Lower-case address.
    pub email: String,
    /// Most recent display name.
    pub name: Option<String>,
    /// Messages received.
    pub received: i64,
    /// Messages marked read.
    pub read: i64,
    /// Newest message time.
    pub last_received: i64,
    /// Oldest message time in the window.
    pub first_received: i64,
    /// Conversations not in Trash or Spam yet (what a move to Trash would touch).
    pub conversations: i64,
    /// When Mael unsubscribed.
    pub unsubscribed_at: Option<i64>,
}

/// `(email, name, received, read, last, first, conversations)` of one aggregate row.
type AggregateRow = (String, Option<String>, i64, i64, i64, i64, i64);

/// Volume and open counts per sender over conversations Mael filed as newsletters (the
/// categorizer decides that from `List-Unsubscribe` and `List-Id`). Senders are grouped by
/// address. Own addresses are left out, and so are people the user has written to unless
/// `include_people` is set.
pub async fn newsletter_senders(
    conn: &mut SqliteConnection,
    user_id: &str,
    q: &NewsletterQuery,
) -> Result<Vec<NewsletterRow>> {
    let rows: Vec<AggregateRow> = sqlx::query_as(
        "SELECT lower(json_extract(m.from_addrs, '$[0].email')) AS email,
                (SELECT json_extract(x.from_addrs, '$[0].name') FROM message x
                  WHERE x.thread_id = m.thread_id AND x.deleted = 0 ORDER BY x.date DESC LIMIT 1),
                COUNT(*), COALESCE(SUM(m.seen), 0), MAX(m.date), MIN(m.date),
                COUNT(DISTINCT CASE WHEN NOT EXISTS (
                    SELECT 1 FROM mailbox b WHERE b.role IN ('trash', 'spam') AND b.deleted = 0
                      AND instr(t.labels, '\"' || b.id || '\"') > 0) THEN m.thread_id END)
         FROM message m JOIN thread t ON t.id = m.thread_id
         WHERE t.user_id = ?1 AND t.deleted = 0 AND t.category = 'newsletters'
           AND m.deleted = 0 AND m.draft = 0
           AND (?2 IS NULL OR m.date >= ?2) AND (?3 IS NULL OR m.account_id = ?3)
           AND json_extract(m.from_addrs, '$[0].email') IS NOT NULL
         GROUP BY email",
    )
    .bind(user_id)
    .bind(q.since)
    .bind(q.account_id.as_deref())
    .fetch_all(&mut *conn)
    .await?;
    // `conversations` is what a move to Trash touches, whatever the window: count it over all time.
    let all_time: std::collections::HashMap<String, i64> = if q.since.is_some() {
        sqlx::query_as::<_, (String, i64)>(
            "SELECT lower(json_extract(m.from_addrs, '$[0].email')) AS email,
                    COUNT(DISTINCT CASE WHEN NOT EXISTS (
                        SELECT 1 FROM mailbox b WHERE b.role IN ('trash', 'spam') AND b.deleted = 0
                          AND instr(t.labels, '\"' || b.id || '\"') > 0) THEN m.thread_id END)
             FROM message m JOIN thread t ON t.id = m.thread_id
             WHERE t.user_id = ?1 AND t.deleted = 0 AND t.category = 'newsletters'
               AND m.deleted = 0 AND m.draft = 0 AND (?2 IS NULL OR m.account_id = ?2)
               AND json_extract(m.from_addrs, '$[0].email') IS NOT NULL
             GROUP BY email",
        )
        .bind(user_id)
        .bind(q.account_id.as_deref())
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect()
    } else {
        Default::default()
    };
    let written: std::collections::HashSet<String> = if q.include_people {
        Default::default()
    } else {
        sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT lower(json_extract(j.value, '$.email'))
             FROM message m
             JOIN message_mailbox mm ON mm.message_id = m.id
             JOIN mailbox b ON b.id = mm.mailbox_id AND b.role = 'sent' AND b.deleted = 0,
             json_each(CASE WHEN json_valid(m.to_addrs) THEN m.to_addrs ELSE '[]' END) j
             WHERE m.user_id = ?1 AND m.deleted = 0",
        )
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect()
    };
    let policies: std::collections::HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT email, unsubscribed_at FROM sender_policy
         WHERE user_id = ?1 AND deleted = 0 AND unsubscribed_at IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    Ok(rows
        .into_iter()
        .filter(|(email, ..)| {
            !email.is_empty()
                && !q.own.iter().any(|o| o.eq_ignore_ascii_case(email))
                && !written.contains(email)
        })
        .map(
            |(email, name, received, read, last_received, first_received, conversations)| {
                NewsletterRow {
                    unsubscribed_at: policies.get(&email).copied(),
                    conversations: all_time.get(&email).copied().unwrap_or(conversations),
                    email,
                    name: name.filter(|n| !n.trim().is_empty()),
                    received,
                    read,
                    last_received,
                    first_received,
                }
            },
        )
        .collect())
}

/// Conversations from a sender that are not in Trash or Spam yet, newest first, with the
/// labels they have (a JSON array of mailbox ids).
pub async fn trashable_threads_from_sender(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    limit: u32,
) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.labels FROM thread t
         WHERE t.user_id = ?1 AND t.deleted = 0
           AND EXISTS (SELECT 1 FROM message m WHERE m.thread_id = t.id AND m.deleted = 0
                         AND instr(lower(m.from_addrs), ?2) > 0)
           AND NOT EXISTS (SELECT 1 FROM mailbox b WHERE b.role IN ('trash', 'spam') AND b.deleted = 0
                             AND instr(t.labels, '\"' || b.id || '\"') > 0)
         ORDER BY t.last_date DESC LIMIT ?3",
    )
    .bind(user_id)
    .bind(needle(email))
    .bind(i64::from(limit))
    .fetch_all(conn)
    .await?)
}

/// When Mael unsubscribed from a sender, if it did.
pub async fn unsubscribed_at(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar::<_, Option<i64>>(
        "SELECT unsubscribed_at FROM sender_policy WHERE user_id = ?1 AND email = ?2 AND deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .fetch_optional(conn)
    .await?
    .flatten())
}

/// Records that Mael unsubscribed from a sender.
pub async fn set_unsubscribed(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sender_policy (user_id, email, unsubscribed_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(user_id, email) DO UPDATE SET unsubscribed_at = excluded.unsubscribed_at, deleted = 0",
    )
    .bind(user_id)
    .bind(email.to_ascii_lowercase())
    .bind(at)
    .execute(conn)
    .await?;
    Ok(())
}
