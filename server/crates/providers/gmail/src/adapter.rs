//! [`GmailAdapter`]: the Gmail API behind the provider interface.
//!
//! Mapping (PLAN §4.1): every Gmail label that behaves like a folder becomes a mailbox
//! (`INBOX`, `SENT`, `DRAFT`, `TRASH`, `SPAM`, user labels). Gmail has no archive folder, so a
//! virtual mailbox `ALL_MAIL` stands for it: a message in All Mail but not in the Inbox is
//! "Done". Moving mail is label arithmetic; one Gmail message keeps one id in every mailbox.
//! The cursor of a mailbox is a Gmail `historyId`.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::stream::{self, StreamExt};
use mael_proto::{MailboxRole, MessageFlags};
use mael_sync::adapter::*;
use serde::Deserialize;
use serde_json::json;

use crate::api::{Client, Cost};

/// Remote id of the virtual "All Mail" mailbox (Gmail has no such label).
pub const ALL_MAIL: &str = "ALL_MAIL";

/// Headers requested for envelope sync, in the casing Mael hands to the parser.
const HEADERS: &[&str] = &[
    "From",
    "To",
    "Cc",
    "Bcc",
    "Reply-To",
    "Subject",
    "Date",
    "Message-ID",
    "In-Reply-To",
    "References",
    "List-Unsubscribe",
    "List-Id",
    "Precedence",
    "Auto-Submitted",
    "Content-Type",
];

/// Labels Gmail uses to mark its tabs; they feed the Smart Inbox categorizer.
const BULK_LABELS: &[&str] = &[
    "CATEGORY_UPDATES",
    "CATEGORY_PROMOTIONS",
    "CATEGORY_SOCIAL",
    "CATEGORY_FORUMS",
];

/// Labels that are flags or tabs, never mailboxes.
const NOT_MAILBOXES: &[&str] = &[
    "UNREAD",
    "STARRED",
    "IMPORTANT",
    "CHAT",
    "SCHEDULED",
    "CATEGORY_PERSONAL",
    "CATEGORY_SOCIAL",
    "CATEGORY_PROMOTIONS",
    "CATEGORY_UPDATES",
    "CATEGORY_FORUMS",
];

/// How often to poll for changes (the issue's 35 s budget leaves room for the sync itself).
const POLL: Duration = Duration::from_secs(30);

/// How many metadata requests run at once.
const FETCH_PARALLEL: usize = 8;

/// Messages kept for a short while so a message that sits in several labels is fetched once.
const CACHE_TTL: Duration = Duration::from_secs(900);
const CACHE_MAX: usize = 12000;

#[derive(Deserialize)]
struct Profile {
    #[serde(rename = "historyId")]
    history_id: String,
}

#[derive(Deserialize)]
struct LabelList {
    #[serde(default)]
    labels: Vec<Label>,
}

#[derive(Deserialize)]
struct Label {
    id: String,
    name: String,
    #[serde(rename = "type", default)]
    kind: String,
}

#[derive(Deserialize)]
struct IdList {
    #[serde(default)]
    messages: Vec<IdRef>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Deserialize, Clone)]
struct IdRef {
    id: String,
    #[serde(rename = "threadId", default)]
    thread_id: Option<String>,
    #[serde(rename = "labelIds", default)]
    label_ids: Vec<String>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

#[derive(Deserialize, Default)]
struct Payload {
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    #[serde(default)]
    headers: Vec<Header>,
}

#[derive(Deserialize)]
struct GMessage {
    id: String,
    #[serde(rename = "threadId", default)]
    thread_id: Option<String>,
    #[serde(rename = "labelIds", default)]
    label_ids: Vec<String>,
    #[serde(rename = "internalDate")]
    internal_date: Option<String>,
    #[serde(rename = "sizeEstimate", default)]
    size: u64,
    #[serde(default)]
    payload: Payload,
    raw: Option<String>,
}

#[derive(Deserialize)]
struct HistoryPage {
    #[serde(default)]
    history: Vec<HistoryRecord>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
    #[serde(rename = "historyId")]
    history_id: Option<String>,
}

#[derive(Deserialize, Default)]
struct HistoryRecord {
    #[serde(rename = "messagesAdded", default)]
    added: Vec<Wrapped>,
    #[serde(rename = "messagesDeleted", default)]
    deleted: Vec<Wrapped>,
    #[serde(rename = "labelsAdded", default)]
    labels_added: Vec<LabelChange>,
    #[serde(rename = "labelsRemoved", default)]
    labels_removed: Vec<LabelChange>,
}

#[derive(Deserialize)]
struct Wrapped {
    message: IdRef,
}

#[derive(Deserialize)]
struct LabelChange {
    message: IdRef,
    #[serde(rename = "labelIds", default)]
    changed: Vec<String>,
}

/// Everything Mael keeps of a Gmail message while syncing.
#[derive(Clone)]
struct Meta {
    labels: Vec<String>,
    remote: RemoteMessage,
}

/// The Gmail adapter.
pub struct GmailAdapter {
    pub(crate) client: Client,
    cache: HashMap<String, (Instant, Option<Meta>)>,
}

impl GmailAdapter {
    /// One message in raw (RFC 822) form, spending `cost` from the account's budget.
    /// The Gmail conversation holding the mail with this `Message-ID`, if it can be found.
    /// A failed lookup only means the reply may start its own conversation, so it never
    /// blocks the send.
    async fn thread_of(&self, message_id: &str) -> Option<String> {
        let q = vec![
            ("q", format!("rfc822msgid:{message_id}")),
            ("maxResults", "1".to_owned()),
        ];
        let page: IdList = self
            .client
            .get("/messages", &q, Cost::Interactive)
            .await
            .ok()?;
        page.messages.into_iter().next().and_then(|m| m.thread_id)
    }

    async fn raw_message(&self, remote_id: &str, cost: Cost) -> ProviderResult<Vec<u8>> {
        let m: GMessage = self
            .client
            .get(
                &format!("/messages/{remote_id}"),
                &[("format", "raw".to_owned())],
                cost,
            )
            .await?;
        decode_raw(
            m.raw
                .as_deref()
                .ok_or_else(|| ProviderError::Protocol("no raw body".into()))?,
        )
    }
    /// Wraps an API client.
    pub fn new(client: Client) -> Self {
        Self {
            client,
            cache: HashMap::new(),
        }
    }

    async fn history_id(&self) -> ProviderResult<String> {
        let p: Profile = self.client.get("/profile", &[], Cost::Light).await?;
        Ok(p.history_id)
    }

    fn evict(&mut self) {
        let now = Instant::now();
        self.cache
            .retain(|_, (t, _)| now.duration_since(*t) < CACHE_TTL);
        if self.cache.len() > CACHE_MAX {
            self.cache.clear();
        }
    }

    /// Current metadata of messages, from the cache or the API. `None` marks a message that no
    /// longer exists.
    async fn metas(
        &mut self,
        ids: &[String],
        use_cache: bool,
    ) -> ProviderResult<Vec<(String, Option<Meta>)>> {
        self.evict();
        let mut out: Vec<(String, Option<Meta>)> = Vec::with_capacity(ids.len());
        let mut missing = Vec::new();
        for id in ids {
            // Only the first sync may reuse an earlier answer: after a change notice the cached
            // copy is exactly what is out of date.
            match self.cache.get(id).filter(|_| use_cache) {
                Some((_, m)) => out.push((id.clone(), m.clone())),
                None => missing.push(id.clone()),
            }
        }
        let client = &self.client;
        let fetched: Vec<(String, ProviderResult<Option<Meta>>)> = stream::iter(missing)
            .map(|id| async move {
                let r = fetch_meta(client, &id).await;
                (id, r)
            })
            .buffered(FETCH_PARALLEL)
            .collect()
            .await;
        for (id, r) in fetched {
            let m = r?;
            self.cache.insert(id.clone(), (Instant::now(), m.clone()));
            out.push((id, m));
        }
        Ok(out)
    }
}

async fn fetch_meta(client: &Client, id: &str) -> ProviderResult<Option<Meta>> {
    let mut query: Vec<(&str, String)> = vec![("format", "metadata".into())];
    query.extend(HEADERS.iter().map(|h| ("metadataHeaders", (*h).to_owned())));
    match client
        .get::<GMessage>(&format!("/messages/{id}"), &query, Cost::Normal)
        .await
    {
        Ok(m) => Ok(Some(to_meta(m))),
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn canonical(name: &str) -> Option<&'static str> {
    HEADERS
        .iter()
        .find(|h| h.eq_ignore_ascii_case(name))
        .copied()
}

fn to_meta(m: GMessage) -> Meta {
    let mut block = String::new();
    let mut have_precedence = false;
    let mut have_content_type = false;
    for h in &m.payload.headers {
        let Some(name) = canonical(&h.name) else {
            continue;
        };
        have_precedence |= name == "Precedence";
        have_content_type |= name == "Content-Type";
        let value: String = h
            .value
            .chars()
            .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
            .collect();
        block.push_str(&format!("{name}: {value}\r\n"));
    }
    if !have_content_type {
        if let Some(ct) = &m.payload.mime_type {
            block.push_str(&format!("Content-Type: {ct}\r\n"));
        }
    }
    // Gmail's own tabs are the best bulk signal there is; the categorizer reads `Precedence`.
    if !have_precedence
        && m.label_ids
            .iter()
            .any(|l| BULK_LABELS.contains(&l.as_str()))
    {
        block.push_str("Precedence: bulk\r\n");
    }
    block.push_str("\r\n");
    let has = |l: &str| m.label_ids.iter().any(|x| x == l);
    let flags = MessageFlags {
        seen: !has("UNREAD"),
        flagged: has("STARRED"),
        draft: has("DRAFT"),
        answered: false,
    };
    Meta {
        remote: RemoteMessage {
            remote_id: m.id,
            flags,
            internal_date: m.internal_date.and_then(|d| d.parse().ok()).unwrap_or(0),
            size: m.size,
            raw: RawContent::Headers(block.into_bytes()),
            thread_key: m.thread_id,
            scheduled: has("SCHEDULED"),
        },
        labels: m.label_ids,
    }
}

/// Whether a message belongs to a mailbox.
fn member(labels: &[String], mailbox: &str) -> bool {
    let has = |l: &str| labels.iter().any(|x| x == l);
    if mailbox == ALL_MAIL {
        // Everything that is not deleted, spam or something you wrote.
        return !(has("TRASH") || has("SPAM") || has("SENT") || has("DRAFT") || has("SCHEDULED"));
    }
    has(mailbox)
}

/// Gmail's search syntax for a [`RemoteSearch`].
fn gmail_query(q: &RemoteSearch) -> String {
    let quote = |v: &str| format!("\"{}\"", v.replace('"', ""));
    let mut parts: Vec<String> = Vec::new();
    parts.extend(q.from.iter().map(|v| format!("from:{}", quote(v))));
    parts.extend(q.to.iter().map(|v| format!("to:{}", quote(v))));
    parts.extend(q.subject.iter().map(|v| format!("subject:{}", quote(v))));
    parts.extend(q.text.iter().map(|v| quote(v)));
    if q.has_attachment {
        parts.push("has:attachment".into());
    }
    if q.unread {
        parts.push("is:unread".into());
    }
    if q.starred {
        parts.push("is:starred".into());
    }
    if let Some(ms) = q.after_ms {
        let (y, m, d) = civil_day(ms);
        parts.push(format!("after:{y}/{m}/{d}"));
    }
    if let Some(ms) = q.before_ms {
        let (y, m, d) = civil_day(ms);
        parts.push(format!("before:{y}/{m}/{d}"));
    }
    parts.join(" ")
}

fn parse_cursor(c: &str) -> ProviderResult<u64> {
    c.parse::<u64>().map_err(|_| ProviderError::CursorInvalid)
}

/// The `In-Reply-To` id (no brackets) in the header block of a raw message.
fn reply_target(mime: &[u8]) -> Option<String> {
    let end = mime
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(mime.len());
    let head = String::from_utf8_lossy(&mime[..end]);
    head.lines().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        if !name.eq_ignore_ascii_case("in-reply-to") {
            return None;
        }
        let id = value.trim().trim_start_matches('<');
        let id = id.split('>').next()?.trim();
        (!id.is_empty()).then(|| id.to_owned())
    })
}

fn decode_raw(raw: &str) -> ProviderResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(raw.trim_end_matches('='))
        .map_err(|_| ProviderError::Protocol("message body is not valid base64".into()))
}

fn real_label(mailbox: &str) -> Option<&str> {
    (mailbox != ALL_MAIL).then_some(mailbox)
}

#[async_trait]
impl ProviderAdapter for GmailAdapter {
    async fn connect(&mut self) -> ProviderResult<Capabilities> {
        self.client.check_token().await?;
        // A cheap call that proves the token carries the Gmail scope.
        self.history_id().await?;
        Ok(Capabilities {
            push: false,
            native_move: true,
        })
    }

    async fn list_mailboxes(&mut self) -> ProviderResult<Vec<RemoteMailbox>> {
        let list: LabelList = self.client.get("/labels", &[], Cost::Normal).await?;
        let system = [
            ("INBOX", "Inbox", MailboxRole::Inbox),
            ("SENT", "Sent", MailboxRole::Sent),
            ("DRAFT", "Drafts", MailboxRole::Drafts),
        ];
        let mut out = Vec::new();
        for (id, name, role) in system {
            if list.labels.iter().any(|l| l.id == id) {
                out.push(RemoteMailbox {
                    remote_id: id.into(),
                    name: name.into(),
                    role_hint: Some(role),
                    parent: None,
                    selectable: true,
                });
            }
        }
        let user: Vec<&Label> = list
            .labels
            .iter()
            .filter(|l| l.kind == "user" && !NOT_MAILBOXES.contains(&l.id.as_str()))
            .collect();
        let by_name: HashMap<&str, &str> = user
            .iter()
            .map(|l| (l.name.as_str(), l.id.as_str()))
            .collect();
        for l in &user {
            // "Clients/Acme" is the child of the label "Clients".
            let (parent, short) = match l.name.rsplit_once('/') {
                Some((p, s)) => (by_name.get(p).map(|id| (*id).to_owned()), s),
                None => (None, l.name.as_str()),
            };
            out.push(RemoteMailbox {
                remote_id: l.id.clone(),
                name: short.to_owned(),
                role_hint: Some(if l.name == mael_sync::adapter::SNOOZED_MAILBOX {
                    MailboxRole::Snoozed
                } else {
                    MailboxRole::Custom
                }),
                parent,
                selectable: true,
            });
        }
        for (id, name, role) in [
            ("TRASH", "Trash", MailboxRole::Trash),
            ("SPAM", "Spam", MailboxRole::Spam),
        ] {
            if list.labels.iter().any(|l| l.id == id) {
                out.push(RemoteMailbox {
                    remote_id: id.into(),
                    name: name.into(),
                    role_hint: Some(role),
                    parent: None,
                    selectable: true,
                });
            }
        }
        out.push(RemoteMailbox {
            remote_id: ALL_MAIL.into(),
            name: "All Mail".into(),
            role_hint: Some(MailboxRole::Archive),
            parent: None,
            selectable: true,
        });
        Ok(out)
    }

    async fn thread_keys(&mut self) -> ProviderResult<Option<Vec<(String, String)>>> {
        // The id list carries each message's thread: 500 messages a call, no metadata fetch.
        let mut out = Vec::new();
        let mut page_token: Option<String> = None;
        loop {
            let mut q: Vec<(&str, String)> = vec![
                ("maxResults", "500".into()),
                ("includeSpamTrash", "true".into()),
            ];
            if let Some(t) = &page_token {
                q.push(("pageToken", t.clone()));
            }
            let page: IdList = self.client.get("/messages", &q, Cost::Normal).await?;
            out.extend(
                page.messages
                    .into_iter()
                    .filter_map(|m| Some((m.id, m.thread_id.filter(|t| !t.is_empty())?))),
            );
            page_token = page.next;
            if page_token.is_none() {
                return Ok(Some(out));
            }
        }
    }

    async fn initial_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        policy: &SyncPolicy,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        // Taken before listing: anything that changes while we list shows up in the history.
        let cursor = self.history_id().await?;
        let mut page_token: Option<String> = None;
        let mut pending: Vec<String> = Vec::new();
        loop {
            let mut q: Vec<(&str, String)> = vec![("maxResults", "500".into())];
            if let Some(l) = real_label(&mailbox.remote_id) {
                q.push(("labelIds", l.to_owned()));
                if l == "TRASH" || l == "SPAM" {
                    q.push(("includeSpamTrash", "true".into()));
                }
            }
            if let Some(t) = &page_token {
                q.push(("pageToken", t.clone()));
            }
            let page: IdList = self.client.get("/messages", &q, Cost::Normal).await?;
            pending.extend(page.messages.into_iter().map(|m| m.id));
            page_token = page.next;
            let last = page_token.is_none();
            while pending.len() >= policy.batch_size || (last && !pending.is_empty()) {
                let take = pending.len().min(policy.batch_size.max(1));
                let ids: Vec<String> = pending.drain(..take).collect();
                let mut upserts = Vec::new();
                for (_, m) in self.metas(&ids, true).await? {
                    if let Some(m) = m {
                        if member(&m.labels, &mailbox.remote_id) {
                            upserts.push(m.remote);
                        }
                    }
                }
                if !upserts.is_empty() {
                    sink.deliver(MailboxDelta {
                        upserts,
                        removed: vec![],
                    })
                    .await?;
                }
            }
            if last {
                break;
            }
        }
        Ok(cursor)
    }

    async fn incremental_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        cursor: &str,
        _known: &dyn KnownState,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        parse_cursor(cursor)?;
        let mut candidates: BTreeSet<String> = BTreeSet::new();
        let mut deleted: BTreeSet<String> = BTreeSet::new();
        let mut newest = cursor.to_owned();
        let mut page_token: Option<String> = None;
        loop {
            let mut q: Vec<(&str, String)> = vec![
                ("startHistoryId", cursor.to_owned()),
                ("maxResults", "500".into()),
                ("historyTypes", "messageAdded".into()),
                ("historyTypes", "messageDeleted".into()),
                ("historyTypes", "labelAdded".into()),
                ("historyTypes", "labelRemoved".into()),
            ];
            if let Some(t) = &page_token {
                q.push(("pageToken", t.clone()));
            }
            let page: HistoryPage = match self.client.get("/history", &q, Cost::Light).await {
                Ok(p) => p,
                // Gmail answers 404 once the start id is older than its history window.
                Err(ProviderError::NotFound(_)) => return Err(ProviderError::CursorInvalid),
                Err(e) => return Err(e),
            };
            let relevant = |labels: &[String], changed: &[String]| {
                mailbox.remote_id == ALL_MAIL
                    || labels
                        .iter()
                        .chain(changed)
                        .any(|l| *l == mailbox.remote_id)
            };
            for rec in &page.history {
                for w in &rec.added {
                    if relevant(&w.message.label_ids, &[]) {
                        candidates.insert(w.message.id.clone());
                    }
                }
                for c in rec.labels_added.iter().chain(&rec.labels_removed) {
                    if relevant(&c.message.label_ids, &c.changed) {
                        candidates.insert(c.message.id.clone());
                    }
                }
                for w in &rec.deleted {
                    deleted.insert(w.message.id.clone());
                }
            }
            if let Some(h) = page.history_id {
                newest = h;
            }
            page_token = page.next;
            if page_token.is_none() {
                break;
            }
        }
        for d in &deleted {
            candidates.remove(d);
        }
        let ids: Vec<String> = candidates.into_iter().collect();
        let mut upserts = Vec::new();
        let mut removed: Vec<String> = deleted.into_iter().collect();
        for chunk in ids.chunks(100) {
            for (id, m) in self.metas(chunk, false).await? {
                match m {
                    Some(m) if member(&m.labels, &mailbox.remote_id) => upserts.push(m.remote),
                    // Left this label, or deleted since the history entry.
                    _ => removed.push(id),
                }
            }
        }
        if !upserts.is_empty() || !removed.is_empty() {
            sink.deliver(MailboxDelta { upserts, removed }).await?;
        }
        // Never move the cursor backwards.
        Ok(match (parse_cursor(&newest), parse_cursor(cursor)) {
            (Ok(n), Ok(c)) if n >= c => newest,
            _ => cursor.to_owned(),
        })
    }

    async fn fetch_body(
        &mut self,
        _mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>> {
        self.raw_message(remote_id, Cost::Interactive).await
    }

    async fn fetch_body_background(
        &mut self,
        _mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>> {
        // Waits for the account's budget and its cooldown after a quota hit, like the rest of
        // sync: only a message the person opens may jump the queue.
        self.raw_message(remote_id, Cost::Normal).await
    }

    async fn apply(&mut self, op: &ProviderOp) -> ProviderResult<ApplyOutcome> {
        match op {
            ProviderOp::SetFlags {
                remote_id,
                seen,
                flagged,
                ..
            } => {
                let mut add: Vec<&str> = vec![];
                let mut remove: Vec<&str> = vec![];
                match seen {
                    Some(true) => remove.push("UNREAD"),
                    Some(false) => add.push("UNREAD"),
                    None => {}
                }
                match flagged {
                    Some(true) => add.push("STARRED"),
                    Some(false) => remove.push("STARRED"),
                    None => {}
                }
                self.modify(remote_id, &add, &remove).await?;
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Move {
                from,
                to,
                remote_id,
            } => {
                if to == "TRASH" {
                    self.client
                        .post::<serde_json::Value>(
                            &format!("/messages/{remote_id}/trash"),
                            &json!({}),
                            Cost::Interactive,
                        )
                        .await?;
                    return Ok(ApplyOutcome::default());
                }
                if from == "TRASH" {
                    self.client
                        .post::<serde_json::Value>(
                            &format!("/messages/{remote_id}/untrash"),
                            &json!({}),
                            Cost::Interactive,
                        )
                        .await?;
                }
                let add: Vec<&str> = real_label(to).into_iter().collect();
                let remove: Vec<&str> = real_label(from)
                    .filter(|f| *f != "TRASH" && Some(*f) != real_label(to))
                    .into_iter()
                    .collect();
                if !add.is_empty() || !remove.is_empty() {
                    self.modify(remote_id, &add, &remove).await?;
                }
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Copy { to, remote_id, .. } => {
                if let Some(l) = real_label(to) {
                    self.modify(remote_id, &[l], &[]).await?;
                }
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Delete { mailbox, remote_id } => {
                match mailbox.as_str() {
                    // Deleting from the trash is the permanent delete.
                    "TRASH" => {
                        self.client
                            .delete(&format!("/messages/{remote_id}"))
                            .await?
                    }
                    // "Remove from All Mail" can only mean trashing it.
                    ALL_MAIL => {
                        self.client
                            .post::<serde_json::Value>(
                                &format!("/messages/{remote_id}/trash"),
                                &json!({}),
                                Cost::Interactive,
                            )
                            .await?;
                    }
                    label => self.modify(remote_id, &[], &[label]).await?,
                }
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Purge { remote_id, .. } => {
                self.client
                    .delete(&format!("/messages/{remote_id}"))
                    .await?;
                Ok(ApplyOutcome::default())
            }
            ProviderOp::CreateMailbox { name } => {
                let l: IdRef = self
                    .client
                    .post(
                        "/labels",
                        &json!({
                            "name": name,
                            "labelListVisibility": "labelShow",
                            "messageListVisibility": "show",
                        }),
                        Cost::Interactive,
                    )
                    .await?;
                Ok(ApplyOutcome {
                    new_remote_id: Some(l.id),
                })
            }
            ProviderOp::Append {
                mailbox,
                raw,
                seen,
                draft,
            } => {
                let encoded = URL_SAFE_NO_PAD.encode(raw);
                if *draft {
                    #[derive(Deserialize)]
                    struct Created {
                        message: IdRef,
                    }
                    let c: Created = self
                        .client
                        .post(
                            "/drafts",
                            &json!({"message": {"raw": encoded}}),
                            Cost::Interactive,
                        )
                        .await?;
                    return Ok(ApplyOutcome {
                        new_remote_id: Some(c.message.id),
                    });
                }
                let mut labels: Vec<&str> = real_label(mailbox).into_iter().collect();
                if !*seen {
                    labels.push("UNREAD");
                }
                let m: IdRef = self
                    .client
                    .post(
                        "/messages",
                        &json!({"raw": encoded, "labelIds": labels}),
                        Cost::Interactive,
                    )
                    .await?;
                Ok(ApplyOutcome {
                    new_remote_id: Some(m.id),
                })
            }
        }
    }

    async fn send(&mut self, mime: &[u8], _identity: &IdentityInfo) -> ProviderResult<SendOutcome> {
        // Gmail only files a reply into the conversation of the mail it answers when the
        // request names that conversation; the headers alone make API sends start a new one.
        let thread_id = match reply_target(mime) {
            Some(mid) => self.thread_of(&mid).await,
            None => None,
        };
        let _: serde_json::Value = self
            .client
            .upload_message("/messages/send", mime, thread_id.as_deref())
            .await?;
        // Gmail files the sent message under Sent itself.
        Ok(SendOutcome {
            saved_to_sent: true,
        })
    }

    async fn search(
        &mut self,
        query: &RemoteSearch,
        within: &[RemoteMailbox],
        limit: usize,
    ) -> ProviderResult<Vec<(String, RemoteMessage)>> {
        let q = vec![
            ("q", gmail_query(query)),
            ("maxResults", limit.clamp(1, 100).to_string()),
        ];
        let page: IdList = self.client.get("/messages", &q, Cost::Normal).await?;
        let ids: Vec<String> = page.messages.into_iter().map(|m| m.id).collect();
        let mut out = Vec::new();
        for (_, meta) in self.metas(&ids, false).await? {
            let Some(m) = meta else { continue };
            for mb in within {
                if member(&m.labels, &mb.remote_id) {
                    out.push((mb.remote_id.clone(), m.remote.clone()));
                }
            }
        }
        Ok(out)
    }

    async fn identities(&mut self) -> ProviderResult<Vec<RemoteIdentity>> {
        #[derive(Deserialize)]
        struct SendAs {
            #[serde(rename = "sendAsEmail")]
            email: String,
            #[serde(rename = "displayName", default)]
            name: String,
            #[serde(default)]
            signature: Option<String>,
            #[serde(rename = "isPrimary", default)]
            primary: bool,
            #[serde(rename = "verificationStatus")]
            verification: Option<String>,
        }
        #[derive(Deserialize)]
        struct List {
            #[serde(rename = "sendAs", default)]
            send_as: Vec<SendAs>,
        }
        let l: List = self
            .client
            .get("/settings/sendAs", &[], Cost::Light)
            .await?;
        Ok(l.send_as
            .into_iter()
            // An address Google has not verified cannot be sent from yet.
            .filter(|s| s.primary || matches!(s.verification.as_deref(), None | Some("accepted")))
            .map(|s| RemoteIdentity {
                email: s.email,
                name: s.name,
                signature_html: s.signature.filter(|h| !h.trim().is_empty()),
                primary: s.primary,
            })
            .collect())
    }

    async fn photo(&mut self, email: &str) -> ProviderResult<Option<RemotePhoto>> {
        #[derive(Deserialize)]
        struct Photo {
            url: Option<String>,
            #[serde(default)]
            default: bool,
        }
        #[derive(Deserialize)]
        struct Email {
            value: Option<String>,
        }
        #[derive(Deserialize)]
        struct Person {
            #[serde(default)]
            photos: Vec<Photo>,
            #[serde(rename = "emailAddresses", default)]
            emails: Vec<Email>,
        }
        #[derive(Deserialize)]
        struct Hit {
            person: Person,
        }
        #[derive(Deserialize)]
        struct Res {
            #[serde(default)]
            results: Vec<Hit>,
        }
        let q = [
            ("query", email.to_owned()),
            ("readMask", "photos,emailAddresses".into()),
            ("pageSize", "10".into()),
        ];
        let res: Res = match self
            .client
            .get("people:/people:searchContacts", &q, Cost::Light)
            .await
        {
            Ok(r) => r,
            // No contacts permission, or nothing found: no picture.
            Err(
                ProviderError::Auth(_) | ProviderError::Rejected(_) | ProviderError::NotFound(_),
            ) => return Ok(None),
            Err(e) => return Err(e),
        };
        let url = res
            .results
            .into_iter()
            .filter(|h| {
                h.person.emails.iter().any(|e| {
                    e.value
                        .as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case(email))
                })
            })
            .flat_map(|h| h.person.photos)
            .find(|p| !p.default)
            .and_then(|p| p.url);
        let Some(url) = url else { return Ok(None) };
        match self.client.fetch_photo(&url).await {
            Ok(bytes) => Ok(RemotePhoto::sniff(bytes)),
            Err(ProviderError::NotFound(_) | ProviderError::Rejected(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn contacts(&mut self) -> ProviderResult<Vec<RemoteContact>> {
        #[derive(Deserialize)]
        struct Person {
            #[serde(default)]
            names: Vec<Name>,
            #[serde(rename = "emailAddresses", default)]
            emails: Vec<Email>,
        }
        #[derive(Deserialize)]
        struct Name {
            #[serde(rename = "displayName")]
            display: Option<String>,
        }
        #[derive(Deserialize)]
        struct Email {
            value: Option<String>,
        }
        #[derive(Deserialize)]
        struct Page {
            #[serde(default)]
            connections: Vec<Person>,
            #[serde(rename = "nextPageToken")]
            next: Option<String>,
        }
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        // Bounded: 20 pages of 1000 is far more than a personal address book.
        for _ in 0..20 {
            let mut q: Vec<(&str, String)> = vec![
                ("personFields", "names,emailAddresses".into()),
                ("pageSize", "1000".into()),
            ];
            if let Some(t) = &token {
                q.push(("pageToken", t.clone()));
            }
            let page: Page = match self
                .client
                .get("people:/people/me/connections", &q, Cost::Light)
                .await
            {
                Ok(p) => p,
                // The contacts scope was not granted: no address book, not an error.
                Err(ProviderError::Auth(_)) | Err(ProviderError::Rejected(_)) => return Ok(out),
                Err(e) => return Err(e),
            };
            for p in page.connections {
                let name = p.names.into_iter().find_map(|n| n.display);
                for e in p.emails {
                    if let Some(email) = e.value.filter(|v| v.contains('@')) {
                        out.push(RemoteContact {
                            email,
                            name: name.clone(),
                        });
                    }
                }
            }
            token = page.next;
            if token.is_none() {
                break;
            }
        }
        Ok(out)
    }

    fn calendar(&mut self) -> Option<&mut dyn CalendarSource> {
        Some(self)
    }

    async fn wait_for_changes(&mut self, timeout: Duration) -> ProviderResult<bool> {
        tokio::time::sleep(timeout.min(POLL)).await;
        Ok(true)
    }
}

impl GmailAdapter {
    async fn modify(&mut self, id: &str, add: &[&str], remove: &[&str]) -> ProviderResult<()> {
        let _: serde_json::Value = self
            .client
            .post(
                &format!("/messages/{id}/modify"),
                &json!({"addLabelIds": add, "removeLabelIds": remove}),
                Cost::Interactive,
            )
            .await?;
        // The cached copy is stale now.
        self.cache.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn gmail_query_uses_gmail_operators() {
        let q = {
            use mael_sync::adapter::RemoteSearch;
            RemoteSearch {
                from: vec!["ann".into()],
                subject: vec!["q1 plan".into()],
                text: vec!["budget".into()],
                has_attachment: true,
                after_ms: Some(1_733_011_200_000), // 2024-12-01
                ..Default::default()
            }
        };
        assert_eq!(
            gmail_query(&q),
            "from:\"ann\" subject:\"q1 plan\" \"budget\" has:attachment after:2024/12/1"
        );
    }
    use super::*;

    fn labels(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn all_mail_excludes_trash_spam_and_own_mail() {
        assert!(member(&labels(&["INBOX", "UNREAD"]), ALL_MAIL));
        assert!(member(&labels(&["Label_1"]), ALL_MAIL), "archived mail");
        assert!(member(&labels(&[]), ALL_MAIL), "archived with no labels");
        for l in ["TRASH", "SPAM", "SENT", "DRAFT"] {
            assert!(!member(&labels(&[l]), ALL_MAIL), "{l}");
        }
        assert!(member(&labels(&["INBOX"]), "INBOX"));
        assert!(!member(&labels(&["Label_1"]), "INBOX"));
    }

    #[test]
    fn metadata_becomes_a_header_block_with_flags_and_bulk_hint() {
        let m = to_meta(GMessage {
            id: "m1".into(),
            thread_id: Some("t1".into()),
            label_ids: labels(&["INBOX", "UNREAD", "STARRED", "CATEGORY_PROMOTIONS"]),
            internal_date: Some("1733220000000".into()),
            size: 1234,
            payload: Payload {
                mime_type: Some("multipart/mixed".into()),
                headers: vec![
                    Header {
                        name: "message-id".into(),
                        value: "<a@b>".into(),
                    },
                    Header {
                        name: "Subject".into(),
                        value: "Hi\r\n there".into(),
                    },
                    Header {
                        name: "X-Evil".into(),
                        value: "dropped".into(),
                    },
                ],
            },
            raw: None,
        });
        let RawContent::Headers(h) = &m.remote.raw else {
            panic!()
        };
        let text = String::from_utf8(h.clone()).unwrap();
        assert!(text.contains("Message-ID: <a@b>\r\n"), "{text}");
        assert!(
            text.contains("Subject: Hi   there\r\n"),
            "no header injection: {text}"
        );
        assert!(!text.contains("X-Evil"));
        assert!(text.contains("Content-Type: multipart/mixed\r\n"));
        assert!(text.contains("Precedence: bulk\r\n"));
        assert!(text.ends_with("\r\n\r\n"));
        assert!(!m.remote.flags.seen && m.remote.flags.flagged && !m.remote.flags.draft);
        assert_eq!(m.remote.internal_date, 1_733_220_000_000);
        assert_eq!(m.remote.thread_key.as_deref(), Some("t1"));
    }

    #[test]
    fn cursors_must_be_numbers() {
        assert!(parse_cursor("12345").is_ok());
        assert!(matches!(
            parse_cursor("not-a-cursor"),
            Err(ProviderError::CursorInvalid)
        ));
    }
}

#[cfg(test)]
mod reply_target_tests {
    use super::reply_target;

    #[test]
    fn finds_the_answered_message() {
        let raw =
            b"From: a@x\r\nIn-Reply-To: <abc@x.org>\r\nSubject: Re: s\r\n\r\nIn-Reply-To: <no@x>";
        assert_eq!(reply_target(raw).as_deref(), Some("abc@x.org"));
        assert_eq!(reply_target(b"From: a@x\r\n\r\nbody"), None);
    }
}
