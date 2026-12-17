//! The IMAP [`ProviderAdapter`].
//!
//! Sync strategy (no QRESYNC): the cursor stores `UIDVALIDITY`, `UIDNEXT` and `HIGHESTMODSEQ`.
//! An incremental pass compares the server's `UID FLAGS` list with what the caller already
//! holds ([`KnownState`]), which finds new messages, flag changes and removals without any
//! per-message state in the cursor. When the server reports `HIGHESTMODSEQ` (CONDSTORE) and
//! nothing moved, the pass ends after `SELECT`.

use std::collections::HashMap;
use std::time::Duration;

use async_imap::error::Error as ImapError;
use async_imap::imap_proto::NameAttribute;
use async_imap::types::{Fetch, Flag, Mailbox};
use async_imap::Session;
use async_trait::async_trait;
use futures_util::TryStreamExt;
use mael_proto::{MailboxRole, MessageFlags};
use mael_sync::adapter::*;

use crate::config::ImapConfig;
use crate::mutf7;
use crate::stream::{self, ImapStream};

type Sess = Session<ImapStream>;

/// What the server announced it can do.
#[derive(Debug, Clone, Copy, Default)]
struct ServerCaps {
    idle: bool,
    condstore: bool,
    mv: bool,
    uidplus: bool,
}

/// Parsed sync cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cursor {
    validity: u32,
    uidnext: u32,
    modseq: u64,
}

impl Cursor {
    fn format(self) -> String {
        format!("v1:{}:{}:{}", self.validity, self.uidnext, self.modseq)
    }

    fn parse(s: &str) -> Option<Self> {
        let mut p = s.split(':');
        if p.next()? != "v1" {
            return None;
        }
        let c = Self {
            validity: p.next()?.parse().ok()?,
            uidnext: p.next()?.parse().ok()?,
            modseq: p.next()?.parse().ok()?,
        };
        p.next().is_none().then_some(c)
    }
}

/// IMAP provider adapter. One connection, used sequentially.
pub struct ImapAdapter {
    cfg: ImapConfig,
    session: Option<Sess>,
    caps: ServerCaps,
}

impl ImapAdapter {
    /// Creates an unconnected adapter.
    pub fn new(cfg: ImapConfig) -> Self {
        Self {
            cfg,
            session: None,
            caps: ServerCaps::default(),
        }
    }

    /// The connection, reconnecting when an earlier failure or a cancelled IDLE dropped it.
    async fn sess(&mut self) -> ProviderResult<&mut Sess> {
        if self.session.is_none() {
            self.connect().await?;
        }
        Ok(self.session.as_mut().expect("connected above"))
    }

    /// Drops the connection after a failure so the next call starts clean.
    fn fail(&mut self, e: ImapError) -> ProviderError {
        let err = map_err(e);
        if matches!(err, ProviderError::Offline(_) | ProviderError::Protocol(_)) {
            self.session = None;
        }
        err
    }

    async fn select(&mut self, name: &str) -> ProviderResult<Mailbox> {
        let condstore = self.caps.condstore;
        let sess = self.sess().await?;
        let r = if condstore {
            sess.select_condstore(name).await
        } else {
            sess.select(name).await
        };
        match r {
            Ok(m) => Ok(m),
            Err(ImapError::No(msg)) => Err(ProviderError::NotFound(format!("{name}: {msg}"))),
            Err(e) => Err(self.fail(e)),
        }
    }

    /// `UID FETCH <uids> (UID FLAGS)` for the whole mailbox.
    async fn fetch_state(&mut self) -> ProviderResult<Vec<(u32, MessageFlags)>> {
        let sess = self.sess().await?;
        let r: Result<Vec<Fetch>, ImapError> = async {
            sess.uid_fetch("1:*", "(UID FLAGS)")
                .await?
                .try_collect()
                .await
        }
        .await;
        let fetches = r.map_err(|e| self.fail(e))?;
        Ok(fetches
            .iter()
            .filter_map(|f| f.uid.map(|u| (u, flags_of(f))))
            .collect())
    }

    /// Fetches envelopes (headers, flags, date, size) for `uids`, in batches, newest first.
    async fn deliver_headers(
        &mut self,
        mut uids: Vec<u32>,
        batch: usize,
        removed: Vec<String>,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<()> {
        uids.sort_unstable();
        let mut removed = Some(removed).filter(|r| !r.is_empty());
        if uids.is_empty() {
            if let Some(removed) = removed {
                sink.deliver(MailboxDelta {
                    upserts: Vec::new(),
                    removed,
                })
                .await?;
            }
            return Ok(());
        }
        for chunk in uids.rchunks(batch.max(1)) {
            let set = if chunk.len() == 1 {
                chunk[0].to_string()
            } else {
                format!("{}:{}", chunk[0], chunk[chunk.len() - 1])
            };
            let wanted: std::collections::HashSet<u32> = chunk.iter().copied().collect();
            let sess = self.sess().await?;
            let r: Result<Vec<Fetch>, ImapError> = async {
                sess.uid_fetch(
                    &set,
                    "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER])",
                )
                .await?
                .try_collect()
                .await
            }
            .await;
            let fetches = r.map_err(|e| self.fail(e))?;
            let mut upserts: Vec<RemoteMessage> = fetches
                .iter()
                .filter(|f| f.uid.is_some_and(|u| wanted.contains(&u)))
                // Servers may interleave unsolicited FETCH responses (a flags change, with the
                // UID under CONDSTORE) with the answer: without the header block they are not
                // envelopes, and storing them would wipe the subject, sender and date.
                .filter(|f| f.header().is_some())
                .filter_map(remote_message)
                .collect();
            upserts.sort_by_key(|m| std::cmp::Reverse(m.remote_id.parse::<u64>().unwrap_or(0)));
            sink.deliver(MailboxDelta {
                upserts,
                removed: removed.take().unwrap_or_default(),
            })
            .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl ProviderAdapter for ImapAdapter {
    async fn connect(&mut self) -> ProviderResult<Capabilities> {
        self.session = None;
        let client = stream::open(&self.cfg).await?;
        let (mut sess, caps) = client
            .login_with_capabilities(&self.cfg.username, &self.cfg.password)
            .await
            .map_err(|(e, _)| match e {
                ImapError::No(m) | ImapError::Bad(m) => ProviderError::Auth(m),
                other => map_err(other),
            })?;
        let caps = match caps {
            Some(c) => c,
            None => sess.capabilities().await.map_err(map_err)?,
        };
        self.caps = ServerCaps {
            idle: caps.has_str("IDLE"),
            condstore: caps.has_str("CONDSTORE") || caps.has_str("QRESYNC"),
            mv: caps.has_str("MOVE"),
            uidplus: caps.has_str("UIDPLUS"),
        };
        self.session = Some(sess);
        Ok(Capabilities {
            push: self.caps.idle,
            native_move: self.caps.mv,
        })
    }

    async fn list_mailboxes(&mut self) -> ProviderResult<Vec<RemoteMailbox>> {
        let sess = self.sess().await?;
        let r: Result<Vec<_>, ImapError> =
            async { sess.list(Some(""), Some("*")).await?.try_collect().await }.await;
        let names = r.map_err(|e| self.fail(e))?;
        Ok(names
            .iter()
            .map(|n| {
                let raw = n.name();
                let delim = n.delimiter();
                let (parent, leaf) = match delim.and_then(|d| raw.rfind(d).map(|i| (i, d.len()))) {
                    Some((i, l)) if i > 0 => (Some(raw[..i].to_owned()), &raw[i + l..]),
                    _ => (None, raw),
                };
                let mut role_hint = n.attributes().iter().find_map(role_of);
                if raw.eq_ignore_ascii_case("INBOX") {
                    role_hint = Some(MailboxRole::Inbox);
                }
                RemoteMailbox {
                    remote_id: raw.to_owned(),
                    name: mutf7::decode(leaf),
                    role_hint,
                    parent,
                    selectable: !n
                        .attributes()
                        .iter()
                        .any(|a| matches!(a, NameAttribute::NoSelect)),
                }
            })
            .collect())
    }

    async fn initial_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        policy: &SyncPolicy,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        let m = self.select(&mailbox.remote_id).await?;
        let cursor = cursor_of(&m)?;
        if m.exists > 0 {
            let sess = self.sess().await?;
            let r = sess.uid_search("ALL").await;
            let uids: Vec<u32> = r.map_err(|e| self.fail(e))?.into_iter().collect();
            self.deliver_headers(uids, policy.batch_size, Vec::new(), sink)
                .await?;
        }
        Ok(cursor.format())
    }

    async fn incremental_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        cursor: &str,
        known: &dyn KnownState,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String> {
        let old = Cursor::parse(cursor).ok_or(ProviderError::CursorInvalid)?;
        let m = self.select(&mailbox.remote_id).await?;
        let new = cursor_of(&m)?;
        if new.validity != old.validity {
            return Err(ProviderError::CursorInvalid);
        }
        let known: HashMap<u32, MessageFlags> = known
            .messages()
            .await?
            .into_iter()
            .filter_map(|(id, f)| id.parse().ok().map(|u| (u, f)))
            .collect();

        // Nothing moved: same message count, same UIDNEXT and an unchanged mod-sequence.
        let quiet = new.modseq != 0
            && new.modseq == old.modseq
            && new.uidnext == old.uidnext
            && m.exists as usize == known.len();
        if quiet {
            return Ok(new.format());
        }

        let current = self.fetch_state().await?;
        let present: std::collections::HashSet<u32> = current.iter().map(|(u, _)| *u).collect();
        let mut removed: Vec<String> = known
            .keys()
            .filter(|u| !present.contains(u))
            .map(u32::to_string)
            .collect();
        removed.sort();
        let changed: Vec<u32> = current
            .iter()
            .filter(|(u, f)| known.get(u) != Some(f))
            .map(|(u, _)| *u)
            .collect();
        self.deliver_headers(changed, SyncPolicy::default().batch_size, removed, sink)
            .await?;
        Ok(new.format())
    }

    async fn fetch_body(
        &mut self,
        mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>> {
        let uid = parse_uid(remote_id)?;
        self.select(&mailbox.remote_id).await?;
        let sess = self.sess().await?;
        let r: Result<Vec<Fetch>, ImapError> = async {
            sess.uid_fetch(uid.to_string(), "BODY.PEEK[]")
                .await?
                .try_collect()
                .await
        }
        .await;
        let fetches = r.map_err(|e| self.fail(e))?;
        fetches
            .iter()
            .find_map(|f| f.body().map(<[u8]>::to_vec))
            .ok_or_else(|| ProviderError::NotFound(format!("message {remote_id}")))
    }

    async fn apply(&mut self, op: &ProviderOp) -> ProviderResult<ApplyOutcome> {
        match op {
            ProviderOp::SetFlags {
                mailbox,
                remote_id,
                seen,
                flagged,
                answered,
            } => {
                let uid = parse_uid(remote_id)?;
                self.select(mailbox).await?;
                for (sign, set) in [("+", true), ("-", false)] {
                    let flags: Vec<&str> = [
                        (seen, "\\Seen"),
                        (flagged, "\\Flagged"),
                        (answered, "\\Answered"),
                    ]
                    .into_iter()
                    .filter(|(v, _)| **v == Some(set))
                    .map(|(_, n)| n)
                    .collect();
                    if flags.is_empty() {
                        continue;
                    }
                    self.store(uid, &format!("{sign}FLAGS.SILENT ({})", flags.join(" ")))
                        .await?;
                }
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Move {
                from,
                to,
                remote_id,
            } => {
                let uid = parse_uid(remote_id)?;
                self.select(from).await?;
                if self.caps.mv {
                    let sess = self.sess().await?;
                    let r = sess.uid_mv(uid.to_string(), to).await;
                    r.map_err(|e| self.fail(e))?;
                } else {
                    let sess = self.sess().await?;
                    let r = sess.uid_copy(uid.to_string(), to).await;
                    r.map_err(|e| self.fail(e))?;
                    self.store(uid, "+FLAGS.SILENT (\\Deleted)").await?;
                    self.expunge(uid).await?;
                }
                Ok(ApplyOutcome::default())
            }
            ProviderOp::Copy {
                from,
                to,
                remote_id,
            } => {
                let uid = parse_uid(remote_id)?;
                self.select(from).await?;
                let sess = self.sess().await?;
                let r = sess.uid_copy(uid.to_string(), to).await;
                match r {
                    Ok(()) => Ok(ApplyOutcome::default()),
                    Err(ImapError::No(m)) => Err(ProviderError::Rejected(m)),
                    Err(e) => Err(self.fail(e)),
                }
            }
            ProviderOp::Delete { mailbox, remote_id }
            | ProviderOp::Purge { mailbox, remote_id } => {
                let uid = parse_uid(remote_id)?;
                self.select(mailbox).await?;
                self.store(uid, "+FLAGS.SILENT (\\Deleted)").await?;
                self.expunge(uid).await?;
                Ok(ApplyOutcome::default())
            }
            ProviderOp::CreateMailbox { name } => {
                let sess = self.sess().await?;
                match sess.create(name).await {
                    Ok(()) => {}
                    // Already there (made by an earlier attempt or by hand): fine.
                    Err(ImapError::No(m)) if m.to_ascii_uppercase().contains("EXIST") => {}
                    Err(ImapError::No(m)) => return Err(ProviderError::Rejected(m)),
                    Err(e) => return Err(self.fail(e)),
                }
                // Some servers only list subscribed folders.
                let sess = self.sess().await?;
                let _ = sess.subscribe(name).await;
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
                let mut flags = Vec::new();
                if *seen {
                    flags.push("\\Seen");
                }
                if *draft {
                    flags.push("\\Draft");
                }
                let flags = (!flags.is_empty()).then(|| format!("({})", flags.join(" ")));
                let sess = self.sess().await?;
                let r = sess.append(mailbox, flags.as_deref(), None, raw).await;
                match r {
                    Ok(()) => Ok(ApplyOutcome::default()),
                    Err(ImapError::No(m)) => Err(ProviderError::Rejected(m)),
                    Err(e) => Err(self.fail(e)),
                }
            }
        }
    }

    async fn search(
        &mut self,
        query: &RemoteSearch,
        within: &[RemoteMailbox],
        limit: usize,
    ) -> ProviderResult<Vec<(String, RemoteMessage)>> {
        let criteria = imap_criteria(query);
        let mut out = Vec::new();
        for mb in within.iter().filter(|m| m.selectable) {
            self.select(&mb.remote_id).await?;
            let sess = self.sess().await?;
            let r = sess.uid_search(&criteria).await;
            let mut uids: Vec<u32> = r.map_err(|e| self.fail(e))?.into_iter().collect();
            uids.sort_unstable();
            let keep = uids.len().saturating_sub(limit);
            let uids = uids.split_off(keep);
            let mut found = Collect(Vec::new());
            self.deliver_headers(uids, 100, Vec::new(), &mut found)
                .await?;
            out.extend(found.0.into_iter().map(|m| (mb.remote_id.clone(), m)));
        }
        Ok(out)
    }

    async fn send(&mut self, mime: &[u8], identity: &IdentityInfo) -> ProviderResult<SendOutcome> {
        crate::smtp::submit(&self.cfg, identity, mime).await?;
        // Plain SMTP servers do not keep a copy: the caller appends one to Sent.
        Ok(SendOutcome {
            saved_to_sent: false,
        })
    }

    async fn wait_for_changes(&mut self, timeout: Duration) -> ProviderResult<bool> {
        if !self.caps.idle {
            tokio::time::sleep(timeout).await;
            return Ok(true);
        }
        // Servers drop idle connections after ~30 min (RFC 2177): re-issue IDLE well before that.
        let timeout = timeout.min(Duration::from_secs(25 * 60));
        self.select("INBOX").await?;
        let sess = self
            .session
            .take()
            .ok_or_else(|| ProviderError::Offline("not connected".into()))?;
        let mut idle = sess.idle();
        idle.init().await.map_err(map_err)?;
        let (wait, _stop) = idle.wait_with_timeout(timeout);
        let response = wait.await.map_err(map_err)?;
        // If this future is dropped while idling the connection is dropped with it; the next
        // call reconnects (see `sess`).
        let sess = idle.done().await.map_err(map_err)?;
        self.session = Some(sess);
        Ok(!matches!(
            response,
            async_imap::extensions::idle::IdleResponse::Timeout
        ))
    }
}

impl ImapAdapter {
    async fn store(&mut self, uid: u32, query: &str) -> ProviderResult<()> {
        let sess = self.sess().await?;
        let r: Result<Vec<Fetch>, ImapError> = async {
            sess.uid_store(uid.to_string(), query)
                .await?
                .try_collect()
                .await
        }
        .await;
        r.map(|_| ()).map_err(|e| self.fail(e))
    }

    async fn expunge(&mut self, uid: u32) -> ProviderResult<()> {
        let uidplus = self.caps.uidplus;
        let sess = self.sess().await?;
        let r: Result<(), ImapError> = async {
            if uidplus {
                let s = sess.uid_expunge(uid.to_string()).await?;
                let _: Vec<_> = s.try_collect().await?;
            } else {
                let s = sess.expunge().await?;
                let _: Vec<_> = s.try_collect().await?;
            }
            Ok(())
        }
        .await;
        r.map_err(|e| self.fail(e))
    }
}

/// Collects what an adapter would deliver, for searches.
struct Collect(Vec<RemoteMessage>);

#[async_trait]
impl DeltaSink for Collect {
    async fn deliver(&mut self, delta: MailboxDelta) -> ProviderResult<()> {
        self.0.extend(delta.upserts);
        Ok(())
    }
}

/// IMAP `SEARCH` keys for a [`RemoteSearch`]. Text that is not plain ASCII is left out (it would
/// need a charset); the server's own search filters the candidates afterwards anyway.
/// Attachments cannot be searched over plain IMAP.
fn imap_criteria(q: &RemoteSearch) -> String {
    let quote = |v: &str| {
        v.is_ascii()
            .then(|| format!("\"{}\"", v.replace(['\\', '"', '\r', '\n'], "")))
    };
    let mut keys: Vec<String> = Vec::new();
    let mut add = |key: &str, vals: &[String]| {
        keys.extend(
            vals.iter()
                .filter_map(|v| quote(v))
                .map(|v| format!("{key} {v}")),
        );
    };
    add("FROM", &q.from);
    add("TO", &q.to);
    add("SUBJECT", &q.subject);
    add("TEXT", &q.text);
    if q.unread {
        keys.push("UNSEEN".into());
    }
    if q.starred {
        keys.push("FLAGGED".into());
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    for (key, ms) in [("SINCE", q.after_ms), ("BEFORE", q.before_ms)] {
        if let Some(ms) = ms {
            let (y, m, d) = civil_day(ms);
            keys.push(format!("{key} {d}-{}-{y}", MONTHS[(m - 1) as usize]));
        }
    }
    if keys.is_empty() {
        "ALL".into()
    } else {
        keys.join(" ")
    }
}

fn parse_uid(remote_id: &str) -> ProviderResult<u32> {
    remote_id
        .parse()
        .map_err(|_| ProviderError::NotFound(format!("invalid message id {remote_id}")))
}

fn cursor_of(m: &Mailbox) -> ProviderResult<Cursor> {
    Ok(Cursor {
        validity: m
            .uid_validity
            .ok_or_else(|| ProviderError::Protocol("server sent no UIDVALIDITY".into()))?,
        uidnext: m.uid_next.unwrap_or(1),
        modseq: m.highest_modseq.unwrap_or(0),
    })
}

fn flags_of(f: &Fetch) -> MessageFlags {
    let mut out = MessageFlags::default();
    for flag in f.flags() {
        match flag {
            Flag::Seen => out.seen = true,
            Flag::Flagged => out.flagged = true,
            Flag::Draft => out.draft = true,
            Flag::Answered => out.answered = true,
            _ => {}
        }
    }
    out
}

fn remote_message(f: &Fetch) -> Option<RemoteMessage> {
    let uid = f.uid?;
    Some(RemoteMessage {
        remote_id: uid.to_string(),
        flags: flags_of(f),
        internal_date: f.internal_date().map_or(0, |d| d.timestamp_millis()),
        size: u64::from(f.size.unwrap_or(0)),
        raw: RawContent::Headers(f.header().unwrap_or_default().to_vec()),
        thread_key: None,
        scheduled: false,
    })
}

fn role_of(a: &NameAttribute<'_>) -> Option<MailboxRole> {
    match a {
        NameAttribute::Sent => Some(MailboxRole::Sent),
        NameAttribute::Drafts => Some(MailboxRole::Drafts),
        NameAttribute::Trash => Some(MailboxRole::Trash),
        NameAttribute::Junk => Some(MailboxRole::Spam),
        NameAttribute::Archive | NameAttribute::All => Some(MailboxRole::Archive),
        _ => None,
    }
}

fn map_err(e: ImapError) -> ProviderError {
    match e {
        ImapError::Io(e) => ProviderError::Offline(e.to_string()),
        ImapError::ConnectionLost => ProviderError::Offline("connection lost".into()),
        ImapError::No(m) => ProviderError::Rejected(m),
        other => ProviderError::Protocol(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imap_criteria_skip_what_needs_a_charset() {
        use mael_sync::adapter::RemoteSearch;
        let q = RemoteSearch {
            from: vec!["ann".into()],
            text: vec!["café".into(), "bud\"get".into()],
            unread: true,
            before_ms: Some(1_733_011_200_000),
            ..Default::default()
        };
        assert_eq!(
            imap_criteria(&q),
            "FROM \"ann\" TEXT \"budget\" UNSEEN BEFORE 1-Dec-2024"
        );
        assert_eq!(imap_criteria(&RemoteSearch::default()), "ALL");
    }
    use super::Cursor;

    #[test]
    fn cursor_round_trips_and_rejects_garbage() {
        let c = Cursor {
            validity: 7,
            uidnext: 42,
            modseq: 9,
        };
        assert_eq!(Cursor::parse(&c.format()), Some(c));
        for bad in [
            "",
            "not-a-cursor",
            "v2:1:2:3",
            "v1:1:2",
            "v1:1:2:3:4",
            "v1:a:2:3",
        ] {
            assert_eq!(Cursor::parse(bad), None, "{bad}");
        }
    }
}
