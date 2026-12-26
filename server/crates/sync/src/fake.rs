//! An in-memory provider for tests: [`FakeServer`] is the "remote mailbox store" shared with the
//! test, [`FakeAdapter`] is a connection to it. Other crates use it to test sync and operations
//! without a network, and the adapter conformance suite runs against it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use mael_proto::{MailboxRole, MessageFlags};

use crate::adapter::*;

/// What the fake calendar answers: calendars with their events, or an error.
pub type FakeCalendar = Result<Vec<(RemoteCalendar, Vec<RemoteEvent>)>, ProviderError>;

#[derive(Debug, Clone)]
struct FakeMessage {
    raw: Vec<u8>,
    flags: MessageFlags,
    date: i64,
    modseq: u64,
}

#[derive(Debug, Clone)]
struct FakeMailbox {
    role_hint: Option<MailboxRole>,
    messages: BTreeMap<u32, FakeMessage>,
    expunged: Vec<(u64, u32)>,
    next_uid: u32,
    validity: u32,
}

#[derive(Debug, Default)]
struct State {
    mailboxes: BTreeMap<String, FakeMailbox>,
    modseq: u64,
    sent: Vec<Vec<u8>>,
    /// The next provider call fails with this error.
    fail_next: Option<ProviderError>,
    fail_send: Option<ProviderError>,
    fail_body: Option<ProviderError>,
    connects: u32,
    /// What the calendar answers; `None` means the provider has no calendar.
    calendar: Option<FakeCalendar>,
    /// Like Gmail: a stored draft gets a `Message-ID` of the provider's own.
    rewrite_draft_ids: bool,
}

/// The shared "server side". Cloning shares the same data.
#[derive(Debug, Clone, Default)]
pub struct FakeServer {
    state: Arc<Mutex<State>>,
}

impl FakeServer {
    /// A server with `INBOX` and `Sent` (announced as `\Sent`).
    pub fn new() -> Self {
        let s = Self::default();
        s.add_mailbox("INBOX", Some(MailboxRole::Inbox));
        s.add_mailbox("Sent", Some(MailboxRole::Sent));
        s
    }

    /// Gives the server a calendar with these contents, or makes it refuse access.
    pub fn set_calendar(&self, calendar: Option<FakeCalendar>) {
        self.lock().calendar = calendar;
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Creates a mailbox.
    pub fn add_mailbox(&self, name: &str, role_hint: Option<MailboxRole>) {
        self.lock().mailboxes.insert(
            name.to_owned(),
            FakeMailbox {
                role_hint,
                messages: BTreeMap::new(),
                expunged: vec![],
                next_uid: 1,
                validity: 1,
            },
        );
    }

    /// Makes stored drafts get a `Message-ID` of the server's own, as Gmail does.
    pub fn rewrite_draft_ids(&self, on: bool) {
        self.lock().rewrite_draft_ids = on;
    }

    /// Adds a message as another client would; returns its id.
    pub fn add_message(&self, mailbox: &str, raw: &[u8], seen: bool) -> String {
        let mut st = self.lock();
        st.modseq += 1;
        let modseq = st.modseq;
        let mb = st.mailboxes.get_mut(mailbox).expect("mailbox exists");
        let uid = mb.next_uid;
        mb.next_uid += 1;
        mb.messages.insert(
            uid,
            FakeMessage {
                raw: raw.to_vec(),
                flags: MessageFlags {
                    seen,
                    ..Default::default()
                },
                date: 1_700_000_000_000 + i64::from(uid) * 1000,
                modseq,
            },
        );
        uid.to_string()
    }

    /// Changes the `\Draft` flag as another client would (a draft written in another mail app).
    pub fn set_draft(&self, mailbox: &str, remote_id: &str, draft: bool) {
        let mut st = self.lock();
        st.modseq += 1;
        let modseq = st.modseq;
        if let Some(m) = st
            .mailboxes
            .get_mut(mailbox)
            .and_then(|mb| mb.messages.get_mut(&remote_id.parse().unwrap_or(0)))
        {
            m.flags.draft = draft;
            m.modseq = modseq;
        }
    }

    /// Changes the `\Seen` flag as another client would.
    pub fn set_seen(&self, mailbox: &str, remote_id: &str, seen: bool) {
        let mut st = self.lock();
        st.modseq += 1;
        let modseq = st.modseq;
        if let Some(m) = st
            .mailboxes
            .get_mut(mailbox)
            .and_then(|mb| mb.messages.get_mut(&remote_id.parse().unwrap_or(0)))
        {
            m.flags.seen = seen;
            m.modseq = modseq;
        }
    }

    /// Expunges a message as another client would.
    pub fn expunge(&self, mailbox: &str, remote_id: &str) {
        let mut st = self.lock();
        st.modseq += 1;
        let modseq = st.modseq;
        let uid: u32 = remote_id.parse().unwrap_or(0);
        if let Some(mb) = st.mailboxes.get_mut(mailbox) {
            if mb.messages.remove(&uid).is_some() {
                mb.expunged.push((modseq, uid));
            }
        }
    }

    /// Makes every cursor of `mailbox` invalid and renumbers nothing (like a changed `UIDVALIDITY`).
    pub fn invalidate(&self, mailbox: &str) {
        if let Some(mb) = self.lock().mailboxes.get_mut(mailbox) {
            mb.validity += 1;
        }
    }

    /// Makes the next adapter call fail with `error`.
    pub fn fail_next(&self, error: ProviderError) {
        self.lock().fail_next = Some(error);
    }

    /// Makes the next `send` (not the connect before it) fail with `error`.
    pub fn fail_next_send(&self, error: ProviderError) {
        self.lock().fail_send = Some(error);
    }

    /// Makes the next `fetch_body` (not the calls before it) fail with `error`.
    pub fn fail_next_body(&self, error: ProviderError) {
        self.lock().fail_body = Some(error);
    }

    /// Messages handed to `send`, oldest first.
    pub fn sent(&self) -> Vec<Vec<u8>> {
        self.lock().sent.clone()
    }

    /// Ids and flags currently in a mailbox.
    pub fn list(&self, mailbox: &str) -> Vec<(String, MessageFlags)> {
        self.lock()
            .mailboxes
            .get(mailbox)
            .map(|mb| {
                mb.messages
                    .iter()
                    .map(|(uid, m)| (uid.to_string(), m.flags))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Raw message by id.
    pub fn raw(&self, mailbox: &str, remote_id: &str) -> Option<Vec<u8>> {
        self.lock()
            .mailboxes
            .get(mailbox)?
            .messages
            .get(&remote_id.parse().ok()?)
            .map(|m| m.raw.clone())
    }

    /// How many times an adapter connected.
    pub fn connect_count(&self) -> u32 {
        self.lock().connects
    }

    /// A new connection to this server.
    pub fn adapter(&self) -> FakeAdapter {
        FakeAdapter {
            server: self.clone(),
            connected: false,
        }
    }
}

/// A connection to a [`FakeServer`].
#[derive(Debug)]
pub struct FakeAdapter {
    server: FakeServer,
    connected: bool,
}

impl FakeAdapter {
    fn check(&self) -> ProviderResult<MutexGuard<'_, State>> {
        let mut st = self.server.lock();
        if let Some(e) = st.fail_next.take() {
            return Err(e);
        }
        if !self.connected {
            return Err(ProviderError::Protocol("not connected".into()));
        }
        Ok(st)
    }
}

fn parse_cursor(cursor: &str) -> Option<(u32, u64)> {
    let (v, m) = cursor.split_once(':')?;
    Some((v.parse().ok()?, m.parse().ok()?))
}

#[async_trait]
impl CalendarSource for FakeAdapter {
    async fn list_calendars(&mut self) -> ProviderResult<Vec<RemoteCalendar>> {
        match self.server.lock().calendar.clone() {
            Some(Ok(data)) => Ok(data.into_iter().map(|(c, _)| c).collect()),
            Some(Err(e)) => Err(e),
            None => Err(ProviderError::Unsupported),
        }
    }

    async fn sync_events(
        &mut self,
        calendar: &RemoteCalendar,
        window: CalendarWindow,
    ) -> ProviderResult<Vec<RemoteEvent>> {
        match self.server.lock().calendar.clone() {
            Some(Ok(data)) => Ok(data
                .into_iter()
                .find(|(c, _)| c.remote_id == calendar.remote_id)
                .map(|(_, ev)| ev)
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e.end_ms > window.from_ms && e.start_ms < window.to_ms)
                .collect()),
            Some(Err(e)) => Err(e),
            None => Err(ProviderError::Unsupported),
        }
    }
}

#[async_trait]
impl ProviderAdapter for FakeAdapter {
    fn calendar(&mut self) -> Option<&mut dyn CalendarSource> {
        if self.server.lock().calendar.is_some() {
            Some(self)
        } else {
            None
        }
    }

    async fn connect(&mut self) -> ProviderResult<Capabilities> {
        let mut st = self.server.lock();
        if let Some(e) = st.fail_next.take() {
            return Err(e);
        }
        st.connects += 1;
        self.connected = true;
        Ok(Capabilities {
            push: false,
            native_move: true,
        })
    }

    async fn list_mailboxes(&mut self) -> ProviderResult<Vec<RemoteMailbox>> {
        let st = self.check()?;
        Ok(st
            .mailboxes
            .iter()
            .map(|(name, mb)| RemoteMailbox {
                remote_id: name.clone(),
                name: name.clone(),
                role_hint: mb.role_hint,
                parent: None,
                selectable: true,
            })
            .collect())
    }

    async fn initial_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        policy: &SyncPolicy,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        let (batches, cursor) = {
            let st = self.check()?;
            let mb = st
                .mailboxes
                .get(&mailbox.remote_id)
                .ok_or_else(|| ProviderError::NotFound(mailbox.remote_id.clone()))?;
            let all: Vec<RemoteMessage> = mb
                .messages
                .iter()
                .map(|(uid, m)| remote_message(*uid, m))
                .collect();
            let batches: Vec<Vec<RemoteMessage>> = all
                .chunks(policy.batch_size.max(1))
                .map(<[_]>::to_vec)
                .collect();
            (batches, format!("{}:{}", mb.validity, st.modseq))
        };
        for upserts in batches {
            sink.deliver(MailboxDelta {
                upserts,
                removed: vec![],
            })
            .await?;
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
        let (delta, new_cursor) = {
            let st = self.check()?;
            let mb = st
                .mailboxes
                .get(&mailbox.remote_id)
                .ok_or_else(|| ProviderError::NotFound(mailbox.remote_id.clone()))?;
            let (validity, since) = parse_cursor(cursor).ok_or(ProviderError::CursorInvalid)?;
            if validity != mb.validity {
                return Err(ProviderError::CursorInvalid);
            }
            let upserts = mb
                .messages
                .iter()
                .filter(|(_, m)| m.modseq > since)
                .map(|(uid, m)| remote_message(*uid, m))
                .collect();
            let removed = mb
                .expunged
                .iter()
                .filter(|(ms, _)| *ms > since)
                .map(|(_, uid)| uid.to_string())
                .collect();
            (
                MailboxDelta { upserts, removed },
                format!("{}:{}", mb.validity, st.modseq),
            )
        };
        if !delta.is_empty() {
            sink.deliver(delta).await?;
        }
        Ok(new_cursor)
    }

    async fn fetch_body(
        &mut self,
        mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>> {
        let mut st = self.check()?;
        if let Some(e) = st.fail_body.take() {
            return Err(e);
        }
        st.mailboxes
            .get(&mailbox.remote_id)
            .and_then(|mb| mb.messages.get(&remote_id.parse().unwrap_or(0)))
            .map(|m| m.raw.clone())
            .ok_or_else(|| ProviderError::NotFound(remote_id.to_owned()))
    }

    async fn apply(&mut self, op: &ProviderOp) -> ProviderResult<ApplyOutcome> {
        let mut st = self.check()?;
        st.modseq += 1;
        let modseq = st.modseq;
        let missing = |what: &str| ProviderError::NotFound(what.to_owned());
        match op {
            ProviderOp::SetFlags {
                mailbox,
                remote_id,
                seen,
                flagged,
                answered,
            } => {
                let m = st
                    .mailboxes
                    .get_mut(mailbox)
                    .and_then(|mb| mb.messages.get_mut(&remote_id.parse().unwrap_or(0)))
                    .ok_or_else(|| missing(remote_id))?;
                if let Some(v) = seen {
                    m.flags.seen = *v;
                }
                if let Some(v) = flagged {
                    m.flags.flagged = *v;
                }
                if let Some(v) = answered {
                    m.flags.answered = *v;
                }
                m.modseq = modseq;
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Move {
                from,
                to,
                remote_id,
            } => {
                let uid: u32 = remote_id.parse().unwrap_or(0);
                if !st.mailboxes.contains_key(to) {
                    return Err(missing(to));
                }
                let src = st.mailboxes.get_mut(from).ok_or_else(|| missing(from))?;
                let mut msg = src
                    .messages
                    .remove(&uid)
                    .ok_or_else(|| missing(remote_id))?;
                src.expunged.push((modseq, uid));
                msg.modseq = modseq;
                let dst = st.mailboxes.get_mut(to).ok_or_else(|| missing(to))?;
                let new_uid = dst.next_uid;
                dst.next_uid += 1;
                dst.messages.insert(new_uid, msg);
                Ok(ApplyOutcome {
                    new_remote_id: Some(new_uid.to_string()),
                })
            }
            ProviderOp::Copy {
                from,
                to,
                remote_id,
            } => {
                let uid: u32 = remote_id.parse().unwrap_or(0);
                let msg = st
                    .mailboxes
                    .get(from)
                    .ok_or_else(|| missing(from))?
                    .messages
                    .get(&uid)
                    .ok_or_else(|| missing(remote_id))?
                    .clone();
                let mut msg = msg;
                msg.modseq = modseq;
                let dst = st.mailboxes.get_mut(to).ok_or_else(|| missing(to))?;
                let new_uid = dst.next_uid;
                dst.next_uid += 1;
                dst.messages.insert(new_uid, msg);
                Ok(ApplyOutcome {
                    new_remote_id: Some(new_uid.to_string()),
                })
            }
            ProviderOp::Delete { mailbox, remote_id }
            | ProviderOp::Purge { mailbox, remote_id } => {
                let uid: u32 = remote_id.parse().unwrap_or(0);
                let mb = st
                    .mailboxes
                    .get_mut(mailbox)
                    .ok_or_else(|| missing(mailbox))?;
                mb.messages.remove(&uid).ok_or_else(|| missing(remote_id))?;
                mb.expunged.push((modseq, uid));
                Ok(ApplyOutcome::default())
            }
            ProviderOp::CreateMailbox { name } => {
                let hint = (name == crate::adapter::SNOOZED_MAILBOX_FLAT
                    || name == crate::adapter::SNOOZED_MAILBOX)
                    .then_some(MailboxRole::Snoozed);
                st.mailboxes
                    .entry(name.clone())
                    .or_insert_with(|| FakeMailbox {
                        role_hint: hint,
                        messages: BTreeMap::new(),
                        expunged: vec![],
                        next_uid: 1,
                        validity: 1,
                    });
                Ok(ApplyOutcome {
                    new_remote_id: Some(name.clone()),
                })
            }
            ProviderOp::Append {
                mailbox,
                raw,
                seen,
                draft,
            } => {
                let rewrite = st.rewrite_draft_ids;
                let mb = st
                    .mailboxes
                    .get_mut(mailbox)
                    .ok_or_else(|| missing(mailbox))?;
                let uid = mb.next_uid;
                mb.next_uid += 1;
                let raw = if *draft && rewrite {
                    rewrite_message_id(raw, uid)
                } else {
                    raw.clone()
                };
                mb.messages.insert(
                    uid,
                    FakeMessage {
                        raw,
                        flags: MessageFlags {
                            seen: *seen,
                            draft: *draft,
                            ..Default::default()
                        },
                        date: 1_700_000_000_000 + i64::from(uid) * 1000,
                        modseq,
                    },
                );
                Ok(ApplyOutcome {
                    new_remote_id: Some(uid.to_string()),
                })
            }
        }
    }

    async fn search(
        &mut self,
        query: &RemoteSearch,
        within: &[RemoteMailbox],
        limit: usize,
    ) -> ProviderResult<Vec<(String, RemoteMessage)>> {
        let st = self.check()?;
        let mut out = Vec::new();
        for mb in within {
            let Some(m) = st.mailboxes.get(&mb.remote_id) else {
                continue;
            };
            for (uid, msg) in m.messages.iter().rev() {
                let text = String::from_utf8_lossy(&msg.raw).to_lowercase();
                let head = String::from_utf8_lossy(&header_block(&msg.raw)).to_lowercase();
                let has = |hay: &str, w: &String| hay.contains(&w.to_lowercase());
                let ok = query.text.iter().all(|w| has(&text, w))
                    && query.from.iter().all(|w| has(&head, w))
                    && query.to.iter().all(|w| has(&head, w))
                    && query.subject.iter().all(|w| has(&head, w));
                if ok {
                    out.push((mb.remote_id.clone(), remote_message(*uid, msg)));
                }
            }
        }
        out.truncate(limit);
        Ok(out)
    }

    async fn send(&mut self, mime: &[u8], _identity: &IdentityInfo) -> ProviderResult<SendOutcome> {
        let mut st = self.check()?;
        if let Some(e) = st.fail_send.take() {
            return Err(e);
        }
        st.sent.push(mime.to_vec());
        Ok(SendOutcome {
            saved_to_sent: false,
        })
    }

    async fn wait_for_changes(&mut self, timeout: std::time::Duration) -> ProviderResult<bool> {
        // Fake servers are polled: wait a short moment so supervisor loops do not spin.
        tokio::time::sleep(timeout.min(std::time::Duration::from_millis(20))).await;
        Ok(true)
    }
}

fn remote_message(uid: u32, m: &FakeMessage) -> RemoteMessage {
    RemoteMessage {
        remote_id: uid.to_string(),
        flags: m.flags,
        internal_date: m.date,
        size: m.raw.len() as u64,
        raw: RawContent::Headers(header_block(&m.raw)),
        thread_key: None,
        scheduled: false,
    }
}

/// The header block of a raw message (everything before the first blank line).
pub fn header_block(raw: &[u8]) -> Vec<u8> {
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .or_else(|| raw.windows(2).position(|w| w == b"\n\n").map(|i| i + 2))
        .unwrap_or(raw.len());
    raw[..end].to_vec()
}

/// Replaces the `Message-ID` header of a message with one the "server" made up.
fn rewrite_message_id(raw: &[u8], uid: u32) -> Vec<u8> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut out: Vec<String> = head
        .split("\r\n")
        .filter(|l| !l.to_ascii_lowercase().starts_with("message-id:"))
        .map(str::to_owned)
        .collect();
    out.push(format!("Message-ID: <server-{uid}@fake.test>"));
    format!("{}\r\n\r\n{body}", out.join("\r\n")).into_bytes()
}
