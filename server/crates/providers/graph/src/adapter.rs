//! [`GraphAdapter`]: Microsoft Graph (Outlook.com, Microsoft 365) behind the provider interface.
//!
//! Folders are mailboxes (well-known folders get their role from Graph's aliases). Each folder
//! has its own delta query whose `deltaLink` is the cursor. A message has a different id in every
//! folder, and moving it yields a new id, which is reported as `new_remote_id`.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use mael_proto::{MailboxRole, MessageFlags};
use mael_sync::adapter::*;
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;

use crate::api::{enc, Client};

/// Fields requested for envelope sync.
const SELECT: &str = "id,subject,from,toRecipients,ccRecipients,bccRecipients,receivedDateTime,\
internetMessageId,conversationId,isRead,isDraft,flag,internetMessageHeaders";

/// Headers copied from `internetMessageHeaders` into the envelope block.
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

/// Graph aliases for the folders that have a role.
const WELL_KNOWN: &[(&str, MailboxRole)] = &[
    ("inbox", MailboxRole::Inbox),
    ("sentitems", MailboxRole::Sent),
    ("drafts", MailboxRole::Drafts),
    ("deleteditems", MailboxRole::Trash),
    ("junkemail", MailboxRole::Spam),
    ("archive", MailboxRole::Archive),
];

/// Folders that only hold Outlook's own bookkeeping.
const SKIP: &[&str] = &["Outbox", "Sync Issues", "Conversation History"];

const POLL: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct Folder {
    id: String,
    #[serde(rename = "displayName", default)]
    name: String,
    #[serde(rename = "childFolderCount", default)]
    children: u32,
}

#[derive(Deserialize)]
struct FolderPage {
    #[serde(default)]
    value: Vec<Folder>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct Address {
    #[serde(rename = "emailAddress")]
    email: Option<EmailAddress>,
}

#[derive(Deserialize)]
struct EmailAddress {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

#[derive(Deserialize, Default)]
struct Flag {
    #[serde(rename = "flagStatus", default)]
    status: String,
}

#[derive(Deserialize)]
struct GMessage {
    id: String,
    #[serde(rename = "@removed")]
    removed: Option<serde_json::Value>,
    subject: Option<String>,
    from: Option<Address>,
    #[serde(rename = "toRecipients", default)]
    to: Vec<Address>,
    #[serde(rename = "ccRecipients", default)]
    cc: Vec<Address>,
    /// Only present on the sender's own copy (Sent Items); Graph omits it from the headers there.
    #[serde(rename = "bccRecipients", default)]
    bcc: Vec<Address>,
    #[serde(rename = "receivedDateTime")]
    received: Option<String>,
    #[serde(rename = "internetMessageId")]
    message_id: Option<String>,
    #[serde(rename = "conversationId")]
    conversation_id: Option<String>,
    #[serde(rename = "isRead", default)]
    is_read: bool,
    #[serde(rename = "isDraft", default)]
    is_draft: bool,
    #[serde(default)]
    flag: Flag,
    #[serde(rename = "internetMessageHeaders", default)]
    headers: Vec<Header>,
    #[serde(rename = "parentFolderId")]
    parent_folder: Option<String>,
}

#[derive(Deserialize)]
struct DeltaPage {
    #[serde(default)]
    value: Vec<GMessage>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
    #[serde(rename = "@odata.deltaLink")]
    delta: Option<String>,
}

#[derive(Deserialize)]
struct Created {
    id: String,
}

/// The Graph adapter.
pub struct GraphAdapter {
    pub(crate) client: Client,
}

impl GraphAdapter {
    /// Wraps an API client.
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    async fn folders_under(
        &self,
        path: &str,
        parent: Option<&str>,
        out: &mut Vec<RemoteMailbox>,
        roles: &HashMap<String, MailboxRole>,
    ) -> ProviderResult<()> {
        let mut next: Option<String> = None;
        let mut stack: Vec<Folder> = Vec::new();
        loop {
            let page: FolderPage = match &next {
                Some(url) => self.client.get(url, &[], &[]).await?,
                None => {
                    self.client
                        .get(path, &[("$top", "100".into())], &[])
                        .await?
                }
            };
            stack.extend(page.value);
            next = page.next;
            if next.is_none() {
                break;
            }
        }
        for f in stack {
            if parent.is_none() && SKIP.contains(&f.name.as_str()) {
                continue;
            }
            out.push(RemoteMailbox {
                remote_id: f.id.clone(),
                name: f.name.clone(),
                role_hint: Some(roles.get(&f.id).copied().unwrap_or(MailboxRole::Custom)),
                parent: parent.map(str::to_owned),
                selectable: true,
            });
            if f.children > 0 {
                let sub = format!("/mailFolders/{}/childFolders", enc(&f.id));
                Box::pin(self.folders_under(&sub, Some(&f.id), out, roles)).await?;
            }
        }
        Ok(())
    }

    /// One message with every property sync reads; `None` when it no longer exists.
    async fn full_message(&self, id: &str) -> ProviderResult<Option<GMessage>> {
        match self
            .client
            .get(
                &format!("/messages/{}", enc(id)),
                &[("$select", SELECT.into())],
                &[],
            )
            .await
        {
            Ok(m) => Ok(Some(m)),
            Err(ProviderError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Follows a delta query to its end. `sink` gets one batch per page.
    async fn walk_delta(
        &self,
        mut url: String,
        first_query: Vec<(&str, String)>,
        batch: usize,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        let prefer = format!("odata.maxpagesize={}", batch.clamp(1, 500));
        let mut query = first_query;
        loop {
            let page: DeltaPage = self
                .client
                .get(&url, &query, &[("Prefer", prefer.as_str())])
                .await?;
            query = Vec::new();
            let mut delta = MailboxDelta::default();
            for m in page.value {
                if m.removed.is_some() {
                    delta.removed.push(m.id);
                } else if is_hollow(&m) {
                    // Delta sometimes answers with a bare item: an id and a few changed
                    // properties, no subject, sender or date. Ask for the whole message.
                    match self.full_message(&m.id).await? {
                        Some(full) => delta.upserts.push(to_remote(full)),
                        None => delta.removed.push(m.id),
                    }
                } else {
                    delta.upserts.push(to_remote(m));
                }
            }
            if !delta.is_empty() {
                sink.deliver(delta).await?;
            }
            if let Some(d) = page.delta {
                return Ok(d);
            }
            match page.next {
                // A next link that leaves the mailbox must never get our bearer token.
                Some(n) if self.client.owns(&n) => url = n,
                _ => {
                    return Err(ProviderError::Protocol(
                        "delta ended without a cursor".into(),
                    ))
                }
            }
        }
    }
}

/// A delta item that carries none of the envelope: no headers, subject, sender or date.
fn is_hollow(m: &GMessage) -> bool {
    m.headers.is_empty() && m.subject.is_none() && m.from.is_none() && m.received.is_none()
}

fn canonical(name: &str) -> Option<&'static str> {
    HEADERS
        .iter()
        .find(|h| h.eq_ignore_ascii_case(name))
        .copied()
}

fn format_address(a: &Address) -> Option<String> {
    let e = a.email.as_ref()?;
    let addr = e.address.as_deref()?.trim();
    if addr.is_empty() {
        return None;
    }
    Some(
        match e
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty() && *n != addr)
        {
            Some(n) => format!(
                "\"{}\" <{addr}>",
                n.replace('\\', "\\\\").replace('"', "\\\"")
            ),
            None => addr.to_owned(),
        },
    )
}

fn address_list(list: &[Address]) -> Option<String> {
    let parts: Vec<String> = list.iter().filter_map(format_address).collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn one_line(v: &str) -> String {
    v.chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect()
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parses `2024-12-03T10:00:00Z` (fractions allowed) into unix milliseconds.
fn parse_iso(s: &str) -> Option<i64> {
    let s = s.trim_end_matches('Z');
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
    let mut t = hms.split(':');
    let (h, mi, sec): (i64, i64, i64) = (
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next().unwrap_or("0").parse().ok()?,
    );
    let ms: i64 = format!("{frac:0<3}")[..3].parse().unwrap_or(0);
    Some(((days_from_civil(y, m, day) * 24 + h) * 60 + mi) * 60_000 + sec * 1000 + ms)
}

/// RFC 5322 date for the synthesized `Date` header.
fn rfc2822(ms: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{}, {d} {} {y} {:02}:{:02}:{:02} +0000",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(m - 1) as usize],
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// KQL for a [`RemoteSearch`] (the text between the quotes of `$search`).
fn graph_query(q: &RemoteSearch) -> String {
    let clean = |v: &str| v.replace(['"', '\\'], "");
    let mut parts: Vec<String> = Vec::new();
    parts.extend(q.from.iter().map(|v| format!("from:{}", clean(v))));
    parts.extend(q.to.iter().map(|v| format!("to:{}", clean(v))));
    parts.extend(q.subject.iter().map(|v| format!("subject:{}", clean(v))));
    parts.extend(q.text.iter().map(|v| clean(v)));
    if q.has_attachment {
        parts.push("hasattachments:true".into());
    }
    let day = |ms| {
        let (y, m, d) = civil_day(ms);
        format!("{y}-{m:02}-{d:02}")
    };
    if let Some(ms) = q.after_ms {
        parts.push(format!("received>={}", day(ms)));
    }
    if let Some(ms) = q.before_ms {
        parts.push(format!("received<{}", day(ms)));
    }
    parts.join(" ")
}

fn to_remote(m: GMessage) -> RemoteMessage {
    let received = m.received.as_deref().and_then(parse_iso);
    let mut have: Vec<&'static str> = Vec::new();
    let mut block = String::new();
    for h in &m.headers {
        if let Some(name) = canonical(&h.name) {
            have.push(name);
            block.push_str(&format!("{name}: {}\r\n", one_line(&h.value)));
        }
    }
    let mut synth = |name: &'static str, value: Option<String>| {
        if !have.contains(&name) {
            if let Some(v) = value {
                block.push_str(&format!("{name}: {}\r\n", one_line(&v)));
            }
        }
    };
    synth("From", m.from.as_ref().and_then(format_address));
    synth("To", address_list(&m.to));
    synth("Cc", address_list(&m.cc));
    synth("Bcc", address_list(&m.bcc));
    synth("Subject", m.subject.clone());
    synth("Date", received.map(rfc2822));
    synth("Message-ID", m.message_id.clone());
    block.push_str("\r\n");
    // Graph has no size property on a message; the header block is a lower bound that keeps the
    // value non-zero.
    let size = block.len() as u64;
    RemoteMessage {
        remote_id: m.id,
        flags: MessageFlags {
            seen: m.is_read,
            flagged: m.flag.status == "flagged",
            draft: m.is_draft,
            answered: false,
        },
        internal_date: received.unwrap_or(0),
        size,
        raw: RawContent::Headers(block.into_bytes()),
        thread_key: m.conversation_id.filter(|c| !c.is_empty()),
        scheduled: false,
    }
}

#[async_trait]
impl ProviderAdapter for GraphAdapter {
    async fn connect(&mut self) -> ProviderResult<Capabilities> {
        self.client.check_token().await?;
        let _: serde_json::Value = self
            .client
            .get("/mailFolders/inbox", &[("$select", "id".into())], &[])
            .await?;
        Ok(Capabilities {
            push: false,
            native_move: true,
        })
    }

    async fn list_mailboxes(&mut self) -> ProviderResult<Vec<RemoteMailbox>> {
        let mut roles: HashMap<String, MailboxRole> = HashMap::new();
        for (alias, role) in WELL_KNOWN {
            match self
                .client
                .get::<Created>(
                    &format!("/mailFolders/{alias}"),
                    &[("$select", "id".into())],
                    &[],
                )
                .await
            {
                Ok(f) => {
                    roles.insert(f.id, *role);
                }
                // Not every mailbox has an Archive folder yet.
                Err(ProviderError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let mut out = Vec::new();
        self.folders_under("/mailFolders", None, &mut out, &roles)
            .await?;
        Ok(out)
    }

    async fn thread_keys(&mut self) -> ProviderResult<Option<Vec<(String, String)>>> {
        #[derive(Deserialize)]
        struct Key {
            id: String,
            #[serde(rename = "conversationId")]
            conversation_id: Option<String>,
        }
        #[derive(Deserialize)]
        struct KeyPage {
            #[serde(default)]
            value: Vec<Key>,
            #[serde(rename = "@odata.nextLink")]
            next: Option<String>,
        }
        // `/messages` spans every folder of the mailbox.
        let mut out = Vec::new();
        let mut url = "/messages".to_owned();
        let mut query = vec![
            ("$select", "id,conversationId".to_owned()),
            ("$top", "1000".to_owned()),
        ];
        loop {
            let page: KeyPage = self.client.get(&url, &query, &[]).await?;
            query = Vec::new();
            out.extend(
                page.value
                    .into_iter()
                    .filter_map(|k| Some((k.id, k.conversation_id.filter(|c| !c.is_empty())?))),
            );
            match page.next {
                Some(n) if self.client.owns(&n) => url = n,
                Some(_) => return Err(ProviderError::Protocol("paging left the mailbox".into())),
                None => return Ok(Some(out)),
            }
        }
    }

    async fn initial_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        policy: &SyncPolicy,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        let url = format!("/mailFolders/{}/messages/delta", enc(&mailbox.remote_id));
        self.walk_delta(
            url,
            vec![("$select", SELECT.into())],
            policy.batch_size,
            sink,
        )
        .await
    }

    async fn incremental_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        cursor: &str,
        _known: &dyn KnownState,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        // Real delta links name the folder as `mailFolders('id')`, so only the host is checked.
        let _ = mailbox;
        if !self.client.owns(cursor) {
            return Err(ProviderError::CursorInvalid);
        }
        self.walk_delta(cursor.to_owned(), Vec::new(), 200, sink)
            .await
    }

    async fn fetch_body(
        &mut self,
        _mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>> {
        self.client
            .get_bytes(&format!("/messages/{}/$value", enc(remote_id)))
            .await
    }

    async fn apply(&mut self, op: &ProviderOp) -> ProviderResult<ApplyOutcome> {
        match op {
            ProviderOp::SetFlags {
                remote_id,
                seen,
                flagged,
                ..
            } => {
                let mut body = serde_json::Map::new();
                if let Some(s) = seen {
                    body.insert("isRead".into(), json!(s));
                }
                if let Some(f) = flagged {
                    body.insert(
                        "flag".into(),
                        json!({"flagStatus": if *f { "flagged" } else { "notFlagged" }}),
                    );
                }
                if !body.is_empty() {
                    self.client
                        .send_json(
                            Method::PATCH,
                            &format!("/messages/{}", enc(remote_id)),
                            &body.into(),
                        )
                        .await?;
                }
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Move { to, remote_id, .. } => {
                let c: Created = self
                    .created(
                        &format!("/messages/{}/move", enc(remote_id)),
                        json!({"destinationId": to}),
                    )
                    .await?;
                Ok(ApplyOutcome {
                    new_remote_id: Some(c.id),
                })
            }
            ProviderOp::Copy { to, remote_id, .. } => {
                let c: Created = self
                    .created(
                        &format!("/messages/{}/copy", enc(remote_id)),
                        json!({"destinationId": to}),
                    )
                    .await?;
                Ok(ApplyOutcome {
                    new_remote_id: Some(c.id),
                })
            }
            ProviderOp::Delete { remote_id, .. } => {
                self.client
                    .send_json(
                        Method::DELETE,
                        &format!("/messages/{}", enc(remote_id)),
                        &serde_json::Value::Null,
                    )
                    .await?;
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Purge { remote_id, .. } => {
                self.client
                    .send_json(
                        Method::POST,
                        &format!("/messages/{}/permanentDelete", enc(remote_id)),
                        &serde_json::Value::Null,
                    )
                    .await?;
                Ok(ApplyOutcome::default())
            }
            ProviderOp::CreateMailbox { name } => {
                let c: Created = self
                    .created("/mailFolders", json!({"displayName": name}))
                    .await?;
                Ok(ApplyOutcome {
                    new_remote_id: Some(c.id),
                })
            }
            ProviderOp::Append {
                mailbox, raw, seen, ..
            } => {
                let v = self
                    .client
                    .post_mime(&format!("/mailFolders/{}/messages", enc(mailbox)), raw)
                    .await?;
                let c: Created = serde_json::from_value(v)
                    .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))?;
                if *seen {
                    self.client
                        .send_json(
                            Method::PATCH,
                            &format!("/messages/{}", enc(&c.id)),
                            &json!({"isRead": true}),
                        )
                        .await?;
                }
                Ok(ApplyOutcome {
                    new_remote_id: Some(c.id),
                })
            }
        }
    }

    async fn send(&mut self, mime: &[u8], _identity: &IdentityInfo) -> ProviderResult<SendOutcome> {
        self.client.post_mime("/sendMail", mime).await?;
        // Graph files the sent message under Sent Items itself.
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
        // `$search` cannot be combined with `$filter` or `$orderby`, so every condition goes
        // into the KQL string. One call covers all folders; `parentFolderId` places each hit.
        let params = vec![
            ("$search", format!("\"{}\"", graph_query(query))),
            ("$select", format!("{SELECT},parentFolderId")),
            ("$top", limit.clamp(1, 100).to_string()),
        ];
        let page: DeltaPage = self
            .client
            .get("/messages", &params, &[("ConsistencyLevel", "eventual")])
            .await?;
        let mut out = Vec::new();
        for m in page.value {
            let folder = m.parent_folder.clone().unwrap_or_default();
            if within.iter().any(|w| w.remote_id == folder) {
                out.push((folder, to_remote(m)));
            }
        }
        Ok(out)
    }

    async fn identities(&mut self) -> ProviderResult<Vec<RemoteIdentity>> {
        #[derive(Deserialize)]
        struct Me {
            #[serde(rename = "displayName")]
            name: Option<String>,
            mail: Option<String>,
            #[serde(rename = "userPrincipalName")]
            upn: Option<String>,
            #[serde(rename = "proxyAddresses", default)]
            proxies: Vec<String>,
        }
        let me: Me = self
            .client
            .get(
                "",
                &[(
                    "$select",
                    "displayName,mail,userPrincipalName,proxyAddresses".into(),
                )],
                &[],
            )
            .await?;
        let name = me.name.unwrap_or_default();
        let primary = me.mail.clone().or(me.upn.clone());
        let mut out: Vec<RemoteIdentity> = Vec::new();
        if let Some(p) = &primary {
            out.push(RemoteIdentity {
                email: p.clone(),
                name: name.clone(),
                signature_html: None,
                primary: true,
            });
        }
        // `SMTP:` is the primary address, `smtp:` an alias.
        for a in &me.proxies {
            let Some(addr) = a.strip_prefix("smtp:").or_else(|| a.strip_prefix("SMTP:")) else {
                continue;
            };
            if addr.contains('@') && !out.iter().any(|i| i.email.eq_ignore_ascii_case(addr)) {
                out.push(RemoteIdentity {
                    email: addr.to_owned(),
                    name: name.clone(),
                    signature_html: None,
                    primary: false,
                });
            }
        }
        Ok(out)
    }

    async fn photo(&mut self, email: &str) -> ProviderResult<Option<RemotePhoto>> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        #[derive(Deserialize)]
        struct List {
            #[serde(default)]
            value: Vec<Id>,
        }
        // Not having the permission or the picture is "no picture", never an error.
        fn quiet(r: ProviderResult<Vec<u8>>) -> ProviderResult<Option<RemotePhoto>> {
            match r {
                Ok(b) => Ok(RemotePhoto::sniff(b)),
                Err(
                    ProviderError::Auth(_)
                    | ProviderError::Rejected(_)
                    | ProviderError::NotFound(_),
                ) => Ok(None),
                Err(e) => Err(e),
            }
        }
        let filter = format!(
            "emailAddresses/any(a:a/address eq '{}')",
            email.replace('\'', "''")
        );
        let found: Option<List> = match self
            .client
            .get(
                "/contacts",
                &[
                    ("$filter", filter),
                    ("$select", "id".into()),
                    ("$top", "1".into()),
                ],
                &[],
            )
            .await
        {
            Ok(l) => Some(l),
            Err(ProviderError::Auth(_) | ProviderError::Rejected(_)) => None,
            Err(e) => return Err(e),
        };
        if let Some(c) = found.and_then(|l| l.value.into_iter().next()) {
            let got = quiet(
                self.client
                    .get_bytes(&format!("/contacts/{}/photo/$value", enc(&c.id)))
                    .await,
            )?;
            if got.is_some() {
                return Ok(got);
            }
        }
        // People in the same organisation have a directory picture.
        quiet(
            self.client
                .get_bytes(&format!(
                    "{}/users/{}/photo/$value",
                    self.client.root(),
                    enc(email)
                ))
                .await,
        )
    }

    async fn contacts(&mut self) -> ProviderResult<Vec<RemoteContact>> {
        #[derive(Deserialize)]
        struct Person {
            #[serde(rename = "displayName")]
            name: Option<String>,
            #[serde(rename = "emailAddresses", default)]
            emails: Vec<ContactEmail>,
        }
        #[derive(Deserialize)]
        struct ContactEmail {
            address: Option<String>,
        }
        #[derive(Deserialize)]
        struct Page {
            #[serde(default)]
            value: Vec<Person>,
            #[serde(rename = "@odata.nextLink")]
            next: Option<String>,
        }
        let mut out = Vec::new();
        let mut next: Option<String> = None;
        for _ in 0..20 {
            let page: Page = match &next {
                Some(url) if self.client.owns(url) => self.client.get(url, &[], &[]).await,
                Some(_) => break,
                None => {
                    self.client
                        .get(
                            "/contacts",
                            &[
                                ("$select", "displayName,emailAddresses".into()),
                                ("$top", "500".into()),
                            ],
                            &[],
                        )
                        .await
                }
            }
            .or_else(|e| match e {
                // Contacts.Read was not granted: no address book, not an error.
                ProviderError::Auth(_) | ProviderError::Rejected(_) => Ok(Page {
                    value: vec![],
                    next: None,
                }),
                e => Err(e),
            })?;
            for p in page.value {
                for e in p.emails {
                    if let Some(addr) = e.address.filter(|a| a.contains('@')) {
                        out.push(RemoteContact {
                            email: addr,
                            name: p.name.clone(),
                        });
                    }
                }
            }
            next = page.next;
            if next.is_none() {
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

impl GraphAdapter {
    async fn created<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> ProviderResult<T> {
        let v = self.client.send_json(Method::POST, path, &body).await?;
        serde_json::from_value(v)
            .map_err(|e| ProviderError::Protocol(format!("unreadable response: {e}")))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn graph_query_is_kql() {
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
            graph_query(&q),
            "from:ann subject:q1 plan budget hasattachments:true received>=2024-12-01"
        );
    }
    use super::*;

    #[test]
    fn iso_dates_parse_to_unix_millis() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("2024-12-03T10:00:00Z"), Some(1_733_220_000_000));
        assert_eq!(parse_iso("2024-12-03T10:00:00.5Z"), Some(1_733_220_000_500));
        assert_eq!(rfc2822(1_733_220_000_000), "Tue, 3 Dec 2024 10:00:00 +0000");
    }

    #[test]
    fn envelope_is_built_from_properties_when_headers_are_missing() {
        let m: GMessage = serde_json::from_value(json!({
            "id": "A", "subject": "Hi", "isRead": false,
            "from": {"emailAddress": {"name": "Ann \"A\"", "address": "ann@x.test"}},
            "toRecipients": [{"emailAddress": {"name": "", "address": "me@x.test"}}],
            "bccRecipients": [{"emailAddress": {"name": "", "address": "hidden@x.test"}}],
            "receivedDateTime": "2024-12-03T10:00:00Z",
            "internetMessageId": "<m@x.test>",
            "flag": {"flagStatus": "flagged"}
        }))
        .unwrap();
        let r = to_remote(m);
        let text = String::from_utf8(r.raw.bytes().to_vec()).unwrap();
        assert!(
            text.contains("From: \"Ann \\\"A\\\"\" <ann@x.test>\r\n"),
            "{text}"
        );
        assert!(text.contains("To: me@x.test\r\n"));
        assert!(text.contains("Bcc: hidden@x.test\r\n"), "{text}");
        assert!(text.contains("Message-ID: <m@x.test>\r\n"));
        assert!(r.flags.flagged && !r.flags.seen);
    }
}
