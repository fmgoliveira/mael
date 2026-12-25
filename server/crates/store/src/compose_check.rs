//! Pre-send checks: the wrong sending account and unusual recipients (#119).
//!
//! Everything is answered from small derived tables (`contact`, `recipient_identity`) and the one
//! conversation being answered, never by scanning the mailbox, so the cost does not grow with the
//! number of messages. Nothing here logs an address.

use std::collections::HashSet;

use mael_proto::{ComposeCheckRequest, ComposeKind, ComposeWarning, ComposeWarningKind, Identity};
use sqlx::SqliteConnection;

use crate::accounts::list_user_identities;
use crate::messages::{get_message, list_thread_messages};
use crate::Result;

/// More than this many people on a reply is "reply all to a crowd".
pub const REPLY_ALL_LIMIT: usize = 10;
/// Known contacts compared against when looking for typos.
const TYPO_POOL: i64 = 5_000;
/// Addresses checked for typos in one call.
const TYPO_MAX_RECIPIENTS: usize = 8;
/// Domains that tell nothing about which account to write from.
const WEBMAIL: &[&str] = &[
    "gmail.com",
    "googlemail.com",
    "outlook.com",
    "hotmail.com",
    "live.com",
    "yahoo.com",
    "icloud.com",
    "me.com",
    "proton.me",
    "protonmail.com",
    "sapo.pt",
];

fn domain(email: &str) -> &str {
    email.rsplit('@').next().unwrap_or("")
}

/// Edit distance between two short strings: insert, delete, replace, and swapping two neighbours
/// (the commonest typo) each cost one.
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut older: Vec<usize> = vec![0; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() {
            let sub = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut d = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(older[j - 2] + 1);
            }
            cur.push(d);
        }
        older = prev;
        prev = cur;
    }
    prev[b.len()]
}

/// The largest distance that still counts as a typo for an address of this length.
fn typo_limit(len: usize) -> usize {
    if len < 10 {
        1
    } else {
        2
    }
}

/// Stops warning about this address.
pub async fn trust(conn: &mut SqliteConnection, user_id: &str, email: &str) -> Result<()> {
    sqlx::query("INSERT OR IGNORE INTO trusted_recipient (user_id, email) VALUES (?1, ?2)")
        .bind(user_id)
        .bind(email.trim().to_lowercase())
        .execute(conn)
        .await?;
    Ok(())
}

fn lower_all(list: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    list.iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| s.contains('@') && seen.insert(s.clone()))
        .collect()
}

/// Runs the checks the request asks for. Unknown identity or message ids simply yield no warnings.
pub async fn check(
    conn: &mut SqliteConnection,
    user_id: &str,
    req: &ComposeCheckRequest,
) -> Result<Vec<ComposeWarning>> {
    let identities = list_user_identities(conn, user_id).await?;
    let Some(chosen): Option<&Identity> = identities
        .iter()
        .find(|i| i.id.as_str() == req.identity_id.as_str())
    else {
        return Ok(Vec::new());
    };
    let me = chosen.email.to_lowercase();
    let mine: HashSet<String> = identities.iter().map(|i| i.email.to_lowercase()).collect();
    let my_domains: HashSet<&str> = mine.iter().map(|e| domain(e)).collect();
    let recipients: Vec<String> =
        lower_all(&[req.to.clone(), req.cc.clone(), req.bcc.clone()].concat())
            .into_iter()
            .filter(|e| !mine.contains(e))
            .collect();
    let source = match &req.source {
        Some(id) => get_message(conn, id.as_str())
            .await?
            .filter(|m| m.user_id == user_id),
        None => None,
    };
    let mut out = Vec::new();

    if req.check_account {
        account_checks(
            conn,
            user_id,
            req,
            &me,
            &mine,
            &recipients,
            source.as_ref(),
            &mut out,
        )
        .await?;
    }
    if req.check_recipients && !recipients.is_empty() {
        let trusted: HashSet<String> =
            sqlx::query_scalar("SELECT email FROM trusted_recipient WHERE user_id = ?1")
                .bind(user_id)
                .fetch_all(&mut *conn)
                .await?
                .into_iter()
                .collect();
        let mut known: HashSet<String> = HashSet::new();
        if let Some(m) = &source {
            for a in m
                .headers
                .from
                .iter()
                .chain(&m.headers.to)
                .chain(&m.headers.cc)
                .chain(&m.headers.reply_to)
            {
                known.insert(a.email.to_lowercase());
            }
        }
        let candidates: Vec<&String> = recipients
            .iter()
            .filter(|r| !trusted.contains(*r) && !known.contains(*r))
            .collect();

        // (a) a never-seen address that is a typo of a known one.
        let unseen = unseen_addresses(conn, user_id, &candidates).await?;
        if !unseen.is_empty() {
            let pool: Vec<String> = sqlx::query_scalar(
                "SELECT email FROM contact
                 WHERE user_id = ?1 AND deleted = 0 AND sent_count + recv_count > 0
                 ORDER BY score DESC LIMIT ?2",
            )
            .bind(user_id)
            .bind(TYPO_POOL)
            .fetch_all(&mut *conn)
            .await?;
            for r in unseen.iter().take(TYPO_MAX_RECIPIENTS) {
                let limit = typo_limit(r.len());
                let best = pool
                    .iter()
                    .filter(|k| k.as_str() != r.as_str() && k.len().abs_diff(r.len()) <= limit)
                    .map(|k| (distance(r, k), k))
                    .filter(|(d, _)| *d <= limit)
                    .min_by_key(|(d, _)| *d);
                if let Some((_, k)) = best {
                    out.push(ComposeWarning {
                        kind: ComposeWarningKind::RecipientTypo,
                        recipient: Some(r.clone()),
                        other: Some(k.clone()),
                        count: None,
                    });
                }
            }
        }

        // (b) a reply that grows to a domain the conversation never had.
        if req.kind == ComposeKind::Reply {
            if let Some(m) = &source {
                let msgs = list_thread_messages(conn, &m.thread_id).await?;
                let mut domains: HashSet<String> = HashSet::new();
                for x in &msgs {
                    for a in x
                        .headers
                        .from
                        .iter()
                        .chain(&x.headers.to)
                        .chain(&x.headers.cc)
                    {
                        let d = domain(&a.email.to_lowercase()).to_owned();
                        if !my_domains.contains(d.as_str()) && !d.is_empty() {
                            domains.insert(d);
                        }
                    }
                }
                if domains.len() == 1 {
                    let only = domains.into_iter().next().unwrap_or_default();
                    for r in &candidates {
                        let d = domain(r);
                        if d != only && !my_domains.contains(d) {
                            out.push(ComposeWarning {
                                kind: ComposeWarningKind::RecipientNewDomain,
                                recipient: Some((*r).clone()),
                                other: Some(only.clone()),
                                count: None,
                            });
                        }
                    }
                }
            }
        }
    }
    // (c) reply to a crowd.
    if req.check_recipients && req.kind == ComposeKind::Reply {
        let n = recipients.len();
        if n > REPLY_ALL_LIMIT {
            out.push(ComposeWarning {
                kind: ComposeWarningKind::RecipientReplyAll,
                recipient: None,
                other: None,
                count: Some(u32::try_from(n).unwrap_or(u32::MAX)),
            });
        }
    }
    Ok(out)
}

/// Of these addresses, the ones nobody has ever written to or received from.
async fn unseen_addresses(
    conn: &mut SqliteConnection,
    user_id: &str,
    addrs: &[&String],
) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for a in addrs {
        let seen: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM contact WHERE user_id = ?1 AND email = ?2 AND deleted = 0
               AND sent_count + recv_count > 0",
        )
        .bind(user_id)
        .bind(a.as_str())
        .fetch_optional(&mut *conn)
        .await?;
        if seen.is_none() {
            out.push((*a).clone());
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
async fn account_checks(
    conn: &mut SqliteConnection,
    user_id: &str,
    req: &ComposeCheckRequest,
    me: &str,
    mine: &HashSet<String>,
    recipients: &[String],
    source: Option<&crate::messages::MessageRecord>,
    out: &mut Vec<ComposeWarning>,
) -> Result<()> {
    // (a) answering from an address the original was not sent to.
    if let (Some(m), true) = (source, req.kind != ComposeKind::New) {
        let from_me = m
            .headers
            .from
            .iter()
            .any(|a| mine.contains(&a.email.to_lowercase()));
        if !from_me {
            let addressed: Vec<String> = m
                .headers
                .to
                .iter()
                .chain(&m.headers.cc)
                .chain(&m.headers.bcc)
                .map(|a| a.email.to_lowercase())
                .collect();
            if !addressed.iter().any(|a| a == me) {
                if let Some(other) = addressed.iter().find(|a| mine.contains(*a)) {
                    out.push(ComposeWarning {
                        kind: ComposeWarningKind::AccountNotAddressed,
                        recipient: None,
                        other: Some(other.clone()),
                        count: None,
                    });
                }
            }
        }
        return Ok(());
    }
    // (b) a new mail to someone who has only ever heard from another of my addresses.
    for r in recipients {
        let mut rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT identity_email, last_sent FROM recipient_identity
             WHERE user_id = ?1 AND recipient = ?2 ORDER BY last_sent DESC",
        )
        .bind(user_id)
        .bind(r)
        .fetch_all(&mut *conn)
        .await?;
        if rows.is_empty() && !WEBMAIL.contains(&domain(r)) {
            rows = sqlx::query_as(
                "SELECT identity_email, MAX(last_sent) AS l FROM recipient_identity
                 WHERE user_id = ?1 AND domain = ?2 GROUP BY identity_email ORDER BY l DESC",
            )
            .bind(user_id)
            .bind(domain(r))
            .fetch_all(&mut *conn)
            .await?;
        }
        if let Some((latest, _)) = rows.first() {
            if !rows.iter().any(|(e, _)| e == me) {
                out.push(ComposeWarning {
                    kind: ComposeWarningKind::AccountUsualOther,
                    recipient: Some(r.clone()),
                    other: Some(latest.clone()),
                    count: None,
                });
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_counts_edits() {
        assert_eq!(distance("gmail.com", "gmial.com"), 1);
        assert_eq!(distance("john@x.com", "jhon@x.com"), 1);
        assert_eq!(distance("a@b.c", "a@b.c"), 0);
        assert_eq!(distance("jon@x.com", "john@x.com"), 1);
        assert_eq!(distance("", "abc"), 3);
    }

    #[test]
    fn short_addresses_need_an_exact_neighbour() {
        assert_eq!(typo_limit(8), 1);
        assert_eq!(typo_limit(20), 2);
    }
}
