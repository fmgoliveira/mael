//! Conversation threading.
//!
//! Membership rules (order independent, so inserting messages one at a time gives the same
//! threads as threading all of them at once):
//!
//! 0. A message carrying the provider's conversation id (Gmail `threadId`, Graph
//!    `conversationId`) is in that conversation and nothing else decides it.
//!
//! The other messages (IMAP) follow the JWZ approach:
//!
//! 1. A message is in the same thread as every message whose `Message-ID` it cites in
//!    `References` / `In-Reply-To`, and as every message citing its own `Message-ID`.
//!    Messages citing the same absent ancestor are linked through it. Copies of one message
//!    (same `Message-ID` in Inbox and Sent) share a thread.
//! 2. Subject fallback, only for replies whose client dropped the headers: a message with a
//!    reply/forward prefix that cites nothing joins the messages with the same normalized
//!    subject dated up to [`SUBJECT_WINDOW_MS`] before it. A message that cites anything is
//!    never linked by subject: bounces ("Delivery Status Notification") and yearly mail with
//!    the same subject used to chain whole unrelated conversations together that way.
//!
//! Threads span all mailboxes of an account and never span accounts.

use std::collections::{BTreeMap, HashMap};

use mael_proto::{Address, Category};
use mael_store::messages::{
    find_links_by_header_id, find_links_by_subject, find_links_by_thread_key,
    find_links_referencing, list_thread_messages, reassign_thread, thread_first_date, LinkRow,
    ThreadingRow,
};
use mael_store::sqlx::SqliteConnection;
use mael_store::threads::{delete_thread, get_thread, upsert_thread, ThreadRecord};
use mael_store::{new_id, Result};

/// What threading needs to know about a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadMsg {
    /// Internal message id.
    pub id: String,
    /// `Message-ID` header, without angle brackets.
    pub message_id: Option<String>,
    /// `References` header ids.
    pub references: Vec<String>,
    /// `In-Reply-To` header id.
    pub in_reply_to: Option<String>,
    /// Normalized subject (see [`normalize_subject`]).
    pub subject_norm: String,
    /// The subject had a reply or forward prefix.
    pub reply_like: bool,
    /// Header date, unix ms.
    pub date: i64,
    /// The provider's conversation id, when it has one (rule 0).
    pub thread_key: Option<String>,
}

/// How far back a header-less reply looks for its conversation by subject (30 days).
pub const SUBJECT_WINDOW_MS: i64 = 30 * 86_400_000;

/// Rule 2 between a header-less reply (`date`) and an earlier message of the same subject.
fn subject_link(reply_like: bool, cites: bool, date: i64, other_date: i64) -> bool {
    reply_like && !cites && other_date <= date && date - other_date <= SUBJECT_WINDOW_MS
}

impl ThreadMsg {
    /// Builds the threading view of a subject plus headers.
    pub fn new(
        id: impl Into<String>,
        message_id: Option<String>,
        references: Vec<String>,
        in_reply_to: Option<String>,
        subject: &str,
        date: i64,
    ) -> Self {
        let (subject_norm, reply_like) = normalize_subject(subject);
        Self {
            id: id.into(),
            message_id,
            references,
            in_reply_to,
            subject_norm,
            reply_like,
            date,
            thread_key: None,
        }
    }

    /// The same message with the provider's conversation id.
    pub fn with_thread_key(mut self, key: impl Into<String>) -> Self {
        self.thread_key = Some(key.into()).filter(|k: &String| !k.is_empty());
        self
    }

    /// Whether the message cites any other message.
    fn cites(&self) -> bool {
        !self.cited().is_empty()
    }

    /// Header ids this message is related to (citations).
    fn cited(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.references.iter().map(String::as_str).collect();
        if let Some(irt) = &self.in_reply_to {
            v.push(irt);
        }
        v.retain(|s| !s.is_empty());
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Reply/forward markers in many languages, compared lower-case and without trailing punctuation.
const PREFIXES: &[&str] = &[
    "re", "fw", "fwd", "aw", "wg", "sv", "vs", "antw", "res", "rv", "tr", "enc", "odp", "ynt",
    "ref", "rép", "réf", "rif", "r", "fs", "vl", "doorst", "trans", "pd", "ilt",
];

/// Strips reply/forward prefixes (`Re:`, `Fwd:`, `AW:`, `RES:`, `Re[2]:`, `RE: RE:`), a leading
/// `[list-tag]`, and a trailing `(fwd)`; lower-cases and collapses whitespace.
/// Returns the normalized subject and whether any reply/forward prefix was present.
pub fn normalize_subject(subject: &str) -> (String, bool) {
    let mut s = subject.trim();
    let mut replied = false;
    loop {
        let before = s;
        // "[list-tag] Re: x" and "Re: [list-tag] x"
        if let Some(rest) = s.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                if end <= 40 && !rest[..end].chars().all(|c| c.is_ascii_digit()) {
                    s = rest[end + 1..].trim_start();
                }
            }
        }
        // "prefix:" or "prefix[n]:" or "prefix(n):"
        if let Some(colon) = s.find([':', '：']) {
            let head = &s[..colon];
            let mut word = head.trim();
            // Drop a counter suffix such as "[2]" or "(2)".
            if let Some(open) = word.find(['[', '(']) {
                let tail = &word[open + 1..];
                if tail
                    .trim_end_matches([']', ')'])
                    .chars()
                    .all(|c| c.is_ascii_digit())
                {
                    word = word[..open].trim();
                }
            }
            if !word.is_empty()
                && word.chars().count() <= 6
                && PREFIXES.contains(&word.to_lowercase().as_str())
            {
                replied = true;
                s = s[colon + s[colon..].chars().next().map_or(1, char::len_utf8)..].trim_start();
            }
        }
        if s == before {
            break;
        }
    }
    let mut lower = s.to_lowercase();
    for suffix in ["(fwd)", "(fw)"] {
        if let Some(stripped) = lower.strip_suffix(suffix) {
            lower = stripped.trim_end().to_owned();
            replied = true;
        }
    }
    (
        lower.split_whitespace().collect::<Vec<_>>().join(" "),
        replied,
    )
}

// --- batch threading ------------------------------------------------------------------------

struct Dsu {
    parent: Vec<usize>,
}

impl Dsu {
    fn new() -> Self {
        Self { parent: Vec::new() }
    }
    fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[rb.max(ra)] = ra.min(rb);
        }
    }
}

/// Threads a set of messages at once. Returns groups of message ids; each group is sorted by
/// date then id and groups are ordered by their oldest message.
pub fn thread_batch(msgs: &[ThreadMsg]) -> Vec<Vec<String>> {
    let mut dsu = Dsu::new();
    let mut keys: HashMap<String, usize> = HashMap::new();
    let mut node =
        |dsu: &mut Dsu, key: &str| *keys.entry(key.to_owned()).or_insert_with(|| dsu.add());

    let mut msg_nodes = Vec::with_capacity(msgs.len());
    for m in msgs {
        if let Some(key) = m.thread_key.as_deref().filter(|k| !k.is_empty()) {
            // Rule 0: the provider's conversation, in a key space of its own.
            msg_nodes.push(node(&mut dsu, &format!("\u{0}key:{key}")));
            continue;
        }
        let own = match &m.message_id {
            Some(id) if !id.is_empty() => node(&mut dsu, id),
            _ => node(&mut dsu, &format!("\u{0}internal:{}", m.id)),
        };
        for cited in m.cited() {
            let c = node(&mut dsu, cited);
            dsu.union(own, c);
        }
        msg_nodes.push(own);
    }
    // Subject fallback (rule 2), among messages without a provider conversation.
    let mut by_subject: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, m) in msgs.iter().enumerate() {
        if !m.subject_norm.is_empty() && m.thread_key.is_none() {
            by_subject.entry(&m.subject_norm).or_default().push(i);
        }
    }
    for members in by_subject.values_mut() {
        members.sort_by_key(|&i| msgs[i].date);
        for &r in members.iter() {
            let reply = &msgs[r];
            if !reply.reply_like || reply.cites() {
                continue;
            }
            // Earlier (or same-time) messages within the window; members are sorted by date.
            let from = members.partition_point(|&i| msgs[i].date < reply.date - SUBJECT_WINDOW_MS);
            let to = members.partition_point(|&i| msgs[i].date <= reply.date);
            for &x in &members[from..to] {
                if x != r {
                    dsu.union(msg_nodes[r], msg_nodes[x]);
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<&ThreadMsg>> = BTreeMap::new();
    for (i, m) in msgs.iter().enumerate() {
        let root = dsu.find(msg_nodes[i]);
        groups.entry(root).or_default().push(m);
    }
    let mut out: Vec<Vec<&ThreadMsg>> = groups.into_values().collect();
    for g in &mut out {
        g.sort_by(|a, b| (a.date, &a.id).cmp(&(b.date, &b.id)));
    }
    out.sort_by(|a, b| (a[0].date, &a[0].id).cmp(&(b[0].date, &b[0].id)));
    out.into_iter()
        .map(|g| g.into_iter().map(|m| m.id.clone()).collect())
        .collect()
}

// --- incremental threading ------------------------------------------------------------------

/// Result of placing one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// Thread the message belongs to.
    pub thread_id: String,
    /// The thread did not exist before.
    pub is_new: bool,
    /// Existing threads that were merged into `thread_id` (now tombstoned).
    pub merged: Vec<String>,
}

fn push_rows(into: &mut Vec<LinkRow>, rows: Vec<LinkRow>) {
    for r in rows {
        if !into.iter().any(|x| x.id == r.id) {
            into.push(r);
        }
    }
}

/// Finds or creates the thread for `m` within `account_id`, merging existing threads that the
/// new message ties together. The message row itself is not written; the caller upserts it with
/// the returned `thread_id` and then calls [`recompute_thread`] on it.
///
/// Only threads touched by the new message are read or changed.
pub async fn assign_thread(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    m: &ThreadMsg,
) -> Result<Assignment> {
    let mut linked: Vec<LinkRow> = Vec::new();
    if let Some(key) = m.thread_key.as_deref().filter(|k| !k.is_empty()) {
        // Rule 0: the provider's conversation decides alone.
        push_rows(
            &mut linked,
            find_links_by_thread_key(conn, account_id, key).await?,
        );
        linked.retain(|r| r.id != m.id);
        return place(conn, user_id, linked).await;
    }
    for cited in m.cited() {
        push_rows(
            &mut linked,
            find_links_by_header_id(conn, account_id, cited).await?,
        );
        push_rows(
            &mut linked,
            find_links_referencing(conn, account_id, cited).await?,
        );
    }
    if let Some(own) = m.message_id.as_deref().filter(|s| !s.is_empty()) {
        push_rows(
            &mut linked,
            find_links_by_header_id(conn, account_id, own).await?,
        );
        push_rows(
            &mut linked,
            find_links_referencing(conn, account_id, own).await?,
        );
    }
    if !m.subject_norm.is_empty() {
        let cites = m.cites();
        let same: Vec<LinkRow> = find_links_by_subject(conn, account_id, &m.subject_norm)
            .await?
            .into_iter()
            .filter(|r| {
                subject_link(m.reply_like, cites, m.date, r.date)
                    || subject_link(r.reply_like, r.cites, r.date, m.date)
            })
            .collect();
        push_rows(&mut linked, same);
    }
    // Messages in a provider conversation are placed by rule 0 only.
    linked.retain(|r| r.id != m.id && !r.keyed);
    place(conn, user_id, linked).await
}

/// Puts a message into the conversation of `linked`, merging them when there are several, or
/// into a new conversation when `linked` is empty.
async fn place(
    conn: &mut SqliteConnection,
    user_id: &str,
    linked: Vec<LinkRow>,
) -> Result<Assignment> {
    let mut thread_ids: Vec<String> = linked.iter().map(|r| r.thread_id.clone()).collect();
    thread_ids.sort();
    thread_ids.dedup();
    // A message re-delivered with a changed thread keeps its place in its own thread too.
    if thread_ids.is_empty() {
        return Ok(Assignment {
            thread_id: new_id(),
            is_new: true,
            merged: vec![],
        });
    }
    // Target: the thread with the oldest message (stable ids as conversations grow).
    let mut best: Option<(i64, String)> = None;
    for t in &thread_ids {
        let first = thread_first_date(conn, t).await?.unwrap_or(i64::MAX);
        if best.as_ref().is_none_or(|(d, id)| (first, t) < (*d, id)) {
            best = Some((first, t.clone()));
        }
    }
    let target = best.map(|(_, t)| t).unwrap_or_else(new_id);
    let mut merged = Vec::new();
    for t in thread_ids.into_iter().filter(|t| *t != target) {
        reassign_thread(conn, user_id, &t, &target).await?;
        // The merged conversation's private note goes with it.
        mael_store::notes::merge_note(conn, user_id, &t, &target, now_ms()).await?;
        delete_thread(conn, user_id, &t).await?;
        merged.push(t);
    }
    Ok(Assignment {
        thread_id: target,
        is_new: false,
        merged,
    })
}

/// Recomputes a thread's derived summary (participants, unread, last date, snippet, labels,
/// counts) from its messages. Category and pin state of an existing thread are preserved.
/// A thread without messages is tombstoned. Returns the stored summary, if any.
pub async fn recompute_thread(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
) -> Result<Option<ThreadRecord>> {
    let messages = list_thread_messages(conn, thread_id).await?;
    if messages.is_empty() {
        delete_thread(conn, user_id, thread_id).await?;
        return Ok(None);
    }
    let existing = get_thread(conn, thread_id).await?;
    let first = &messages[0];
    let last = messages.last().unwrap_or(first);
    // Most recently active people first, unique by address.
    let mut participants: Vec<Address> = Vec::new();
    for m in messages.iter().rev() {
        for a in m.headers.from.iter().chain(m.headers.to.iter()) {
            if participants.len() < 8
                && !participants
                    .iter()
                    .any(|p| p.email.eq_ignore_ascii_case(&a.email))
            {
                participants.push(a.clone());
            }
        }
    }
    let mut labels: Vec<String> = messages
        .iter()
        .flat_map(|m| m.placements.iter().map(|p| p.mailbox_id.clone()))
        .collect();
    labels.sort();
    labels.dedup();
    // The newest message that is not a draft provides the preview and the date.
    let shown = messages
        .iter()
        .rev()
        .find(|m| !m.flags.draft)
        .unwrap_or(last);
    let record = ThreadRecord {
        id: thread_id.to_owned(),
        user_id: user_id.to_owned(),
        account_id: first.account_id.clone(),
        subject: first.headers.subject.clone(),
        participants,
        snippet: shown.snippet.clone(),
        last_date: shown.headers.date.0,
        unread: messages.iter().any(|m| !m.flags.seen && !m.flags.draft),
        pinned: existing.as_ref().is_some_and(|t| t.pinned),
        category: existing.as_ref().map_or(Category::People, |t| t.category),
        labels,
        has_attachments: messages.iter().any(|m| m.has_attachments),
        message_count: messages.len() as u32,
        bumped_at: existing.as_ref().map_or(0, |t| t.bumped_at),
        wake_reason: existing.as_ref().and_then(|t| t.wake_reason),
        snoozed_until: existing.as_ref().and_then(|t| t.snoozed_until),
        reminder_at: existing.as_ref().and_then(|t| t.reminder_at),
        screened: existing.as_ref().is_some_and(|t| t.screened),
        muted: existing.as_ref().is_some_and(|t| t.muted),
        code: existing.as_ref().and_then(|t| t.code.clone()),
        note: existing.as_ref().and_then(|t| t.note.clone()),
        bundle: existing.as_ref().and_then(|t| t.bundle),
    };
    upsert_thread(conn, &record).await?;
    Ok(Some(record))
}

/// Converts a stored message into its threading view.
pub fn thread_msg_of(m: &ThreadingRow) -> ThreadMsg {
    ThreadMsg {
        id: m.id.clone(),
        message_id: m.message_id.clone(),
        references: m.references.clone(),
        in_reply_to: m.in_reply_to.clone(),
        subject_norm: m.subject_norm.clone(),
        reply_like: m.reply_like,
        date: m.date,
        thread_key: m.thread_key.clone().filter(|k| !k.is_empty()),
    }
}

// --- re-threading ---------------------------------------------------------------------------

/// Version of the threading rules. Accounts whose stored conversations were built with an older
/// version are re-threaded once with [`rethread_account`].
pub const THREADING_VERSION: i64 = 1;

/// What [`rethread_account`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RethreadReport {
    /// Messages moved to another conversation.
    pub moved: usize,
    /// Conversations created by splitting wrongly merged ones.
    pub created: usize,
}

/// Rebuilds every conversation of an account from its stored messages with the current rules,
/// moving only the messages whose conversation changes. A conversation that splits keeps its id
/// (and pin, snooze, reminder) for the part holding most of its messages; the other parts
/// become new conversations in the same category. Call inside one transaction.
pub async fn rethread_account(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
) -> Result<RethreadReport> {
    let rows = mael_store::messages::list_threading_rows(conn, account_id).await?;
    let current: HashMap<&str, &str> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.thread_id.as_str()))
        .collect();
    let msgs: Vec<ThreadMsg> = rows.iter().map(thread_msg_of).collect();
    let mut groups = thread_batch(&msgs);
    // Biggest groups choose first, so a split leaves the old id with its largest part.
    groups.sort_by_key(|g| std::cmp::Reverse(g.len()));

    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut report = RethreadReport::default();
    let mut affected: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for group in &groups {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for id in group {
            if let Some(t) = current.get(id.as_str()) {
                *counts.entry(t).or_default() += 1;
            }
        }
        let mut candidates: Vec<(&str, usize)> = counts.into_iter().collect();
        // Most messages first, then the smallest id, for a deterministic choice.
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let target = match candidates.iter().find(|(t, _)| !used.contains(*t)) {
            Some((t, _)) => (*t).to_owned(),
            None => {
                // Split off: a new conversation that keeps the category of where it came from.
                let id = new_id();
                if let Some((from, _)) = candidates.first() {
                    if let Some(mut seed) = get_thread(conn, from).await? {
                        seed.id = id.clone();
                        seed.pinned = false;
                        upsert_thread(conn, &seed).await?;
                    }
                }
                report.created += 1;
                id
            }
        };
        used.insert(target.clone());
        for id in group {
            let from = current.get(id.as_str()).copied().unwrap_or_default();
            if from != target {
                mael_store::messages::set_message_thread(conn, user_id, id, &target).await?;
                affected.insert(from.to_owned());
                affected.insert(target.clone());
                report.moved += 1;
            }
        }
    }
    for t in &affected {
        recompute_thread(conn, user_id, t).await?;
    }
    Ok(report)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
