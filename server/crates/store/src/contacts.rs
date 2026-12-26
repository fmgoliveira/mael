//! Contacts: people you write to and hear from, ranked for autocomplete.
//!
//! The table is a derived cache. [`rebuild`] recomputes it from the mail history (what you sent
//! counts three times what you received) and merges the provider's address book in at a low base
//! score, so the people you actually email always come first.

use std::collections::HashMap;

use mael_proto::{Address, SenderAttachment, SenderSummary, ThreadSummary};
use serde::Deserialize;
use sqlx::{Row, SqliteConnection};

use crate::threads::get_thread;
use crate::{new_id, Result};

#[derive(Deserialize)]
struct StoredAddr {
    name: Option<String>,
    email: String,
}

#[derive(Default)]
struct Acc {
    names: Names,
    provider_name: Option<String>,
    sent: i64,
    recv: i64,
    last: i64,
    from_provider: bool,
}

/// Parameters of the ranking, exposed so tests and docs agree.
pub const SENT_WEIGHT: f64 = 3.0;
/// Most messages from a never-written-to address that count towards its score.
pub const UNREPLIED_CAP: i64 = 4;
/// Days after which the recency factor has halved its distance to the floor.
pub const HALF_LIFE_DAYS: f64 = 180.0;
/// Score of someone who only appears in the provider's address book.
pub const PROVIDER_ONLY_SCORE: f64 = 0.3;

/// Ranking score of a contact: log-scaled interaction count times a recency factor in 0.5..1.
pub fn score(sent: i64, recv: i64, last_ms: i64, now_ms: i64) -> f64 {
    // Mail from someone you have never written to counts for little and is capped, so a
    // chatty newsletter cannot outrank a friend you wrote to once.
    let received = if sent > 0 {
        recv as f64
    } else {
        (recv.min(UNREPLIED_CAP) as f64) * 0.25
    };
    let interactions = SENT_WEIGHT * sent as f64 + received;
    if interactions <= 0.0 {
        return PROVIDER_ONLY_SCORE;
    }
    let age_days = ((now_ms - last_ms).max(0) as f64) / 86_400_000.0;
    (1.0 + interactions).ln() * (0.5 + 0.5 * 0.5f64.powf(age_days / HALF_LIFE_DAYS))
}

fn automated(email: &str) -> bool {
    let local = email.split('@').next().unwrap_or("");
    [
        "noreply",
        "no-reply",
        "donotreply",
        "do-not-reply",
        "mailer-daemon",
    ]
    .iter()
    .any(|p| local.starts_with(p))
}

/// Display names seen for one address, with how often and how recently each was used.
#[derive(Default)]
struct Names(HashMap<String, (String, i64, i64)>);

impl Names {
    fn add(&mut self, name: Option<&str>, date: i64) {
        let n = name.unwrap_or("").trim().trim_matches('"').trim();
        // A name that is just an address says nothing about who it is.
        if n.is_empty() || n.contains('@') {
            return;
        }
        let e = self
            .0
            .entry(n.to_lowercase())
            .or_insert_with(|| (n.to_string(), 0, 0));
        e.1 += 1;
        if date >= e.2 {
            e.0 = n.to_string();
            e.2 = date;
        }
    }

    /// The name people most often use for this address (ties go to the newest). A shared mailbox
    /// that many different people write from has no single owner, so it gets no name.
    fn pick(&self) -> Option<String> {
        let total: i64 = self.0.values().map(|v| v.1).sum();
        let best = self.0.values().max_by_key(|v| (v.1, v.2))?;
        if self.0.len() >= 3 && best.1 * 2 <= total {
            return None;
        }
        Some(best.0.clone())
    }
}

fn parse(json: &str) -> Vec<StoredAddr> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Recomputes a user's contacts. Returns how many there are.
pub async fn rebuild(conn: &mut SqliteConnection, user_id: &str, now_ms: i64) -> Result<usize> {
    let mine: std::collections::HashSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT lower(email) FROM identity WHERE user_id = ?1 AND deleted = 0",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let mut acc: HashMap<String, Acc> = HashMap::new();
    // (recipient, identity) → (last sent, count), for the pre-send "wrong account" check.
    let mut via: HashMap<(String, String), (i64, i64)> = HashMap::new();
    let rows = sqlx::query(
        "SELECT from_addrs, to_addrs, cc_addrs, date FROM message
         WHERE user_id = ?1 AND deleted = 0 AND draft = 0",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    for r in &rows {
        let date: i64 = r.get("date");
        let from = parse(r.get::<&str, _>("from_addrs"));
        let outgoing = from.iter().any(|a| mine.contains(&a.email.to_lowercase()));
        if outgoing {
            let sender = from
                .iter()
                .map(|a| a.email.to_lowercase())
                .find(|e| mine.contains(e));
            for a in parse(r.get::<&str, _>("to_addrs"))
                .into_iter()
                .chain(parse(r.get::<&str, _>("cc_addrs")))
            {
                let e = a.email.to_lowercase();
                if mine.contains(&e) {
                    continue;
                }
                if let (Some(s), true) = (&sender, e.contains('@')) {
                    let v = via.entry((e.clone(), s.clone())).or_insert((0, 0));
                    v.0 = v.0.max(date);
                    v.1 += 1;
                }
                let c = acc.entry(e).or_default();
                c.sent += 1;
                c.last = c.last.max(date);
                c.names.add(a.name.as_deref(), date);
            }
        } else {
            for a in from {
                let e = a.email.to_lowercase();
                if e.is_empty() {
                    continue;
                }
                let c = acc.entry(e).or_default();
                c.recv += 1;
                c.last = c.last.max(date);
                c.names.add(a.name.as_deref(), date);
            }
        }
    }
    let provider: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT email, name FROM contact_provider WHERE user_id = ?1")
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?;
    for (email, name) in provider {
        let e = email.to_lowercase();
        if mine.contains(&e) {
            continue;
        }
        let c = acc.entry(e).or_default();
        c.from_provider = true;
        c.provider_name = name.filter(|n| !n.trim().is_empty());
    }
    sqlx::query("DELETE FROM recipient_identity WHERE user_id = ?1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    for ((recipient, identity), (last, count)) in via {
        let domain = recipient.rsplit('@').next().unwrap_or("").to_owned();
        sqlx::query(
            "INSERT INTO recipient_identity (user_id, recipient, domain, identity_email, last_sent, sent_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .bind(user_id)
        .bind(&recipient)
        .bind(&domain)
        .bind(&identity)
        .bind(last)
        .bind(count)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query("DELETE FROM contact WHERE user_id = ?1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    let mut n = 0;
    for (email, c) in acc {
        // Pure automated senders are noise in autocomplete unless you wrote to them.
        if automated(&email) && c.sent == 0 {
            continue;
        }
        // The address book's spelling of a name is the one the user chose.
        let name = c.provider_name.clone().or(c.names.pick());
        let source = match (c.from_provider, c.sent + c.recv > 0) {
            (true, true) => "both",
            (true, false) => "provider",
            _ => "history",
        };
        sqlx::query(
            "INSERT INTO contact (id, user_id, email, name, last_used, use_count, source,
                                  sent_count, recv_count, score)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(new_id())
        .bind(user_id)
        .bind(&email)
        .bind(&name)
        .bind(c.last)
        .bind(c.sent + c.recv)
        .bind(source)
        .bind(c.sent)
        .bind(c.recv)
        .bind(score(c.sent, c.recv, c.last, now_ms))
        .execute(&mut *conn)
        .await?;
        n += 1;
    }
    Ok(n)
}

/// Replaces the address-book entries of one account.
pub async fn replace_provider_contacts(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    contacts: &[(String, Option<String>)],
) -> Result<()> {
    sqlx::query("DELETE FROM contact_provider WHERE account_id = ?1")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    for (email, name) in contacts {
        sqlx::query(
            "INSERT OR REPLACE INTO contact_provider (user_id, account_id, email, name)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(user_id)
        .bind(account_id)
        .bind(email.to_lowercase())
        .bind(name)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Best matches for what the user has typed. Prefix matches on the address or on any word of the
/// name rank above everything else; within a tier the stored score decides.
pub async fn suggest(
    conn: &mut SqliteConnection,
    user_id: &str,
    q: &str,
    limit: i64,
) -> Result<Vec<(String, Option<String>)>> {
    let q = q.trim().to_lowercase();
    let esc = like_escape(&q);
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT email, name FROM contact
         WHERE user_id = ?1 AND deleted = 0
           AND (?2 = '' OR email LIKE ?3 ESCAPE '\\' OR lower(name) LIKE ?3 ESCAPE '\\'
                OR lower(name) LIKE ?4 ESCAPE '\\')
         ORDER BY score DESC, email
         LIMIT ?5",
    )
    .bind(user_id)
    .bind(&q)
    .bind(format!("{esc}%"))
    .bind(format!("% {esc}%"))
    .bind(limit.clamp(1, 20))
    .fetch_all(conn)
    .await?;
    Ok(rows)
}

/// Whether `s` is safe to embed in a quoted JSON-substring match.
fn plain_address(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 254
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "@.+-_'!#$&*/=?^`{|}~".contains(c))
}

/// The sender sidebar: counts, recent threads and recent attachments for one address.
/// Returns `None` for something that is not a plain address.
pub async fn summary(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    limit: i64,
) -> Result<Option<SenderSummary>> {
    let email = email.trim().to_lowercase();
    if !plain_address(&email) {
        return Ok(None);
    }
    let needle = format!("%\"email\":\"{}\"%", like_escape(&email));
    let row: Option<(Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT name, sent_count, recv_count FROM contact WHERE user_id = ?1 AND email = ?2",
    )
    .bind(user_id)
    .bind(&email)
    .fetch_optional(&mut *conn)
    .await?;
    let (name, sent, received) = row.unwrap_or((None, 0, 0));
    let thread_ids: Vec<String> = sqlx::query_scalar(
        "SELECT thread_id FROM message
         WHERE user_id = ?1 AND deleted = 0
           AND (lower(from_addrs) LIKE ?2 ESCAPE '\\' OR lower(to_addrs) LIKE ?2 ESCAPE '\\'
                OR lower(cc_addrs) LIKE ?2 ESCAPE '\\')
         GROUP BY thread_id ORDER BY MAX(date) DESC LIMIT ?3",
    )
    .bind(user_id)
    .bind(&needle)
    .bind(limit.clamp(1, 50))
    .fetch_all(&mut *conn)
    .await?;
    let mut threads: Vec<ThreadSummary> = Vec::new();
    for id in thread_ids {
        if let Some(t) = get_thread(conn, &id).await? {
            threads.push(t.to_proto());
        }
    }
    let atts = sqlx::query(
        "SELECT a.id, a.message_id, a.filename, a.mime, a.size, m.date FROM attachment a
         JOIN message m ON m.id = a.message_id
         WHERE m.user_id = ?1 AND m.deleted = 0 AND a.inline = 0
           AND lower(m.from_addrs) LIKE ?2 ESCAPE '\\'
         ORDER BY m.date DESC LIMIT ?3",
    )
    .bind(user_id)
    .bind(&needle)
    .bind(limit.clamp(1, 50))
    .fetch_all(&mut *conn)
    .await?;
    let attachments = atts
        .iter()
        .map(|r| SenderAttachment {
            message_id: mael_proto::MessageId::new(r.get::<String, _>("message_id")),
            attachment_id: r.get("id"),
            filename: r
                .get::<Option<String>, _>("filename")
                .unwrap_or_else(|| "file".into()),
            mime: r.get("mime"),
            size: r.get::<i64, _>("size").max(0) as u64,
            date: r.get("date"),
        })
        .collect();
    Ok(Some(SenderSummary {
        address: Address { name, email },
        received,
        sent,
        threads,
        attachments,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;

    #[test]
    fn people_you_write_to_outrank_people_who_write_to_you() {
        let now = 1_000 * DAY;
        let mate = score(10, 8, now - DAY, now);
        let newsletter = score(0, 400, now - DAY, now);
        assert!(mate > newsletter, "{mate} vs {newsletter}");
        // Even one reply beats any amount of one-way mail.
        let once = score(1, 0, now - 300 * DAY, now);
        assert!(once > newsletter, "{once} vs {newsletter}");
        // But someone who writes to you still beats nobody.
        assert!(score(0, 3, now - DAY, now) > PROVIDER_ONLY_SCORE);
    }

    #[test]
    fn recency_breaks_ties_but_never_beats_a_lot_more_contact() {
        let now = 1_000 * DAY;
        let old_often = score(30, 30, now - 400 * DAY, now);
        let new_once = score(1, 0, now - DAY, now);
        assert!(old_often > new_once);
        let new = score(5, 5, now - DAY, now);
        let old = score(5, 5, now - 400 * DAY, now);
        assert!(new > old);
    }

    #[test]
    fn address_book_only_contacts_rank_last() {
        let now = 1_000 * DAY;
        assert_eq!(score(0, 0, 0, now), PROVIDER_ONLY_SCORE);
        assert!(score(1, 0, now - 900 * DAY, now) > PROVIDER_ONLY_SCORE);
    }

    #[test]
    fn the_most_used_name_wins_not_the_newest() {
        let mut n = Names::default();
        for d in 0..5 {
            n.add(Some("Finance Office"), d);
        }
        n.add(Some("Sam Roe"), 10);
        assert_eq!(n.pick().as_deref(), Some("Finance Office"));
        // Ties go to the newest, and address-like names are ignored.
        let mut t = Names::default();
        t.add(Some("Old Name"), 1);
        t.add(Some("New Name"), 2);
        t.add(Some("x@y.test"), 3);
        assert_eq!(t.pick().as_deref(), Some("New Name"));
    }

    #[test]
    fn shared_mailboxes_with_many_names_get_none() {
        let mut n = Names::default();
        for (i, name) in ["Ana A", "Bo B", "Cy C", "Di D"].iter().enumerate() {
            n.add(Some(name), i as i64);
        }
        assert_eq!(n.pick(), None);
        assert_eq!(Names::default().pick(), None);
    }

    #[test]
    fn automated_senders_are_recognised() {
        assert!(automated("noreply@x.test") && automated("no-reply+a@x.test"));
        assert!(!automated("anna@x.test"));
    }

    #[test]
    fn only_plain_addresses_reach_the_sql_pattern() {
        assert!(plain_address("a.b+c@x.test"));
        assert!(!plain_address("a\"b@x.test") && !plain_address("a b@x.test"));
    }
}
