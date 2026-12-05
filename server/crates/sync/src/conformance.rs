//! The adapter conformance suite: behaviour every [`ProviderAdapter`] must show, run against
//! the fake adapter here and against real servers by the provider crates.
//!
//! A provider crate implements [`ConformanceHarness`] (how to create an isolated test account
//! and how another client changes it) and calls [`run_all`].

use std::collections::BTreeSet;

use async_trait::async_trait;
use mael_proto::{MailboxRole, MessageFlags};

use crate::adapter::*;
use crate::roles::infer_role;

/// A message to place in the inbox before the adapter connects.
#[derive(Debug, Clone)]
pub struct SeedMessage {
    /// Raw RFC 5322 bytes.
    pub raw: Vec<u8>,
    /// Already read.
    pub seen: bool,
}

/// Builds a small valid message with a unique `Message-ID`.
pub fn sample_message(n: usize, subject: &str) -> Vec<u8> {
    format!(
        "From: Sender {n} <sender{n}@example.com>\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: Tue, 03 Dec 2024 10:{:02}:00 +0000\r\nMessage-ID: <conf-{n}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nBody of message {n}.\r\n",
        n % 60
    )
    .into_bytes()
}

/// What a provider crate supplies to run the suite.
#[async_trait]
pub trait ConformanceHarness: Send + Sized {
    /// The adapter under test.
    type Adapter: ProviderAdapter;

    /// Creates a fresh isolated account whose inbox holds exactly `seed`, with a Sent mailbox.
    /// The adapter must not be connected yet.
    async fn setup(seed: &[SeedMessage]) -> Self;

    /// The adapter under test.
    fn adapter(&mut self) -> &mut Self::Adapter;

    /// Remote id of the sent-mail mailbox.
    fn sent_mailbox(&self) -> String {
        "Sent".to_owned()
    }

    /// Another client adds a message; returns its remote id.
    async fn external_append(&mut self, mailbox: &str, raw: &[u8], seen: bool) -> String;

    /// Another client changes the read flag.
    async fn external_set_seen(&mut self, mailbox: &str, remote_id: &str, seen: bool);

    /// Another client deletes a message.
    async fn external_expunge(&mut self, mailbox: &str, remote_id: &str);

    /// Invalidates cursors of a mailbox (like a changed `UIDVALIDITY`). Returns false if the
    /// provider has no such concept.
    async fn invalidate_cursors(&mut self, _mailbox: &str) -> bool {
        false
    }

    /// Whether [`ProviderAdapter::send`] can be exercised.
    fn can_send(&self) -> bool {
        false
    }
}

/// What the caller knows about one mailbox: updated by sinks, read by `incremental_sync`.
#[derive(Clone, Default)]
pub struct Mirror(
    std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, MessageFlags>>>,
);

impl Mirror {
    /// An independent copy of the current state.
    pub fn snapshot(&self) -> Mirror {
        Mirror(std::sync::Arc::new(std::sync::Mutex::new(
            self.map().clone(),
        )))
    }

    fn map(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<String, MessageFlags>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[async_trait]
impl KnownState for Mirror {
    async fn messages(&self) -> ProviderResult<Vec<(String, MessageFlags)>> {
        Ok(self.map().iter().map(|(k, v)| (k.clone(), *v)).collect())
    }
}

/// Collects everything an adapter delivers and keeps a [`Mirror`] up to date.
#[derive(Default)]
pub struct CollectSink {
    /// Delivered batches in order.
    pub batches: Vec<MailboxDelta>,
    mirror: Option<Mirror>,
}

impl CollectSink {
    /// A sink that records what it receives into `mirror`.
    pub fn mirrored(mirror: &Mirror) -> Self {
        Self {
            batches: Vec::new(),
            mirror: Some(mirror.clone()),
        }
    }

    /// All upserted messages across batches.
    pub fn upserts(&self) -> Vec<&RemoteMessage> {
        self.batches.iter().flat_map(|b| b.upserts.iter()).collect()
    }
    /// All removed ids across batches.
    pub fn removed(&self) -> Vec<&String> {
        self.batches.iter().flat_map(|b| b.removed.iter()).collect()
    }
}

#[async_trait]
impl DeltaSink for CollectSink {
    async fn deliver(&mut self, delta: MailboxDelta) -> ProviderResult<()> {
        if let Some(m) = &self.mirror {
            let mut map = m.map();
            for u in &delta.upserts {
                map.insert(u.remote_id.clone(), u.flags);
            }
            for r in &delta.removed {
                map.remove(r);
            }
        }
        self.batches.push(delta);
        Ok(())
    }
}

fn seeds(n: usize) -> Vec<SeedMessage> {
    (0..n)
        .map(|i| SeedMessage {
            raw: sample_message(i, &format!("Seed {i}")),
            seen: i % 3 == 0,
        })
        .collect()
}

async fn inbox<H: ConformanceHarness>(h: &mut H) -> RemoteMailbox {
    let boxes = h.adapter().list_mailboxes().await.expect("list_mailboxes");
    boxes
        .into_iter()
        .find(|m| infer_role(m.role_hint, &m.remote_id, &m.name) == MailboxRole::Inbox)
        .expect("an inbox exists")
}

/// Runs every conformance check, each on a fresh account.
pub async fn run_all<H: ConformanceHarness>() {
    connect_and_list::<H>().await;
    initial_sync_delivers_everything_once::<H>().await;
    incremental_reports_only_changes::<H>().await;
    incremental_is_idempotent::<H>().await;
    fetch_body_returns_the_full_message::<H>().await;
    apply_flags_move_delete_append::<H>().await;
    stale_cursor_is_reported::<H>().await;
    send_works_when_supported::<H>().await;
}

async fn connect<H: ConformanceHarness>(h: &mut H) {
    h.adapter().connect().await.expect("connect");
}

/// `connect` succeeds and `list_mailboxes` reports an inbox and a sent mailbox with sane roles.
pub async fn connect_and_list<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(1)).await;
    connect(&mut h).await;
    let boxes = h.adapter().list_mailboxes().await.expect("list_mailboxes");
    let roles: Vec<MailboxRole> = boxes
        .iter()
        .map(|m| infer_role(m.role_hint, &m.remote_id, &m.name))
        .collect();
    assert!(roles.contains(&MailboxRole::Inbox), "no inbox in {boxes:?}");
    assert!(
        roles.contains(&MailboxRole::Sent),
        "no sent mailbox in {boxes:?}"
    );
    assert!(boxes
        .iter()
        .all(|m| !m.remote_id.is_empty() && !m.name.is_empty()));
    let ids: BTreeSet<_> = boxes.iter().map(|m| &m.remote_id).collect();
    assert_eq!(ids.len(), boxes.len(), "remote ids must be unique");
}

/// The first sync delivers each message exactly once, in batches no larger than asked, with
/// flags and headers, and returns a cursor.
pub async fn initial_sync_delivers_everything_once<H: ConformanceHarness>() {
    let seed = seeds(25);
    let mut h = H::setup(&seed).await;
    connect(&mut h).await;
    let mb = inbox(&mut h).await;
    let mi = Mirror::default();
    let mut sink = CollectSink::mirrored(&mi);
    let cursor = h
        .adapter()
        .initial_sync(&mb, &SyncPolicy { batch_size: 10 }, &mut sink)
        .await
        .expect("initial_sync");
    assert!(!cursor.is_empty());
    assert!(
        sink.batches.len() >= 3,
        "25 messages with batch size 10 must arrive in at least 3 batches, got {}",
        sink.batches.len()
    );
    assert!(sink
        .batches
        .iter()
        .all(|b| b.upserts.len() <= 10 && b.removed.is_empty()));
    let ups = sink.upserts();
    assert_eq!(ups.len(), 25);
    let ids: BTreeSet<_> = ups.iter().map(|m| m.remote_id.clone()).collect();
    assert_eq!(ids.len(), 25, "duplicate deliveries");
    let seen = ups.iter().filter(|m| m.flags.seen).count();
    assert_eq!(
        seen,
        seed.iter().filter(|s| s.seen).count(),
        "seen flags differ"
    );
    for m in ups {
        let text = String::from_utf8_lossy(m.raw.bytes());
        assert!(
            text.contains("Message-ID: <conf-"),
            "headers missing: {text:?}"
        );
        assert!(m.size > 0);
    }
}

/// After an initial sync, an incremental sync reports exactly what another client did.
pub async fn incremental_reports_only_changes<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(3)).await;
    connect(&mut h).await;
    let mb = inbox(&mut h).await;
    let mi = Mirror::default();
    let mut sink = CollectSink::mirrored(&mi);
    let c0 = h
        .adapter()
        .initial_sync(&mb, &SyncPolicy::default(), &mut sink)
        .await
        .expect("initial");
    let existing: Vec<String> = sink.upserts().iter().map(|m| m.remote_id.clone()).collect();

    // Nothing changed.
    let mut sink = CollectSink::mirrored(&mi);
    let c1 = h
        .adapter()
        .incremental_sync(&mb, &c0, &mi, &mut sink)
        .await
        .expect("incremental (no change)");
    assert!(
        sink.upserts().is_empty() && sink.removed().is_empty(),
        "spurious changes: {:?}",
        sink.batches
    );

    // New message.
    let new_id = h
        .external_append(&mb.remote_id, &sample_message(100, "Fresh"), false)
        .await;
    let mut sink = CollectSink::mirrored(&mi);
    let c2 = h
        .adapter()
        .incremental_sync(&mb, &c1, &mi, &mut sink)
        .await
        .expect("incremental (append)");
    let ups = sink.upserts();
    assert_eq!(
        ups.len(),
        1,
        "expected only the new message, got {:?}",
        sink.batches
    );
    assert_eq!(ups[0].remote_id, new_id);
    assert!(!ups[0].flags.seen);

    // Flag change.
    h.external_set_seen(&mb.remote_id, &existing[1], true).await;
    let mut sink = CollectSink::mirrored(&mi);
    let c3 = h
        .adapter()
        .incremental_sync(&mb, &c2, &mi, &mut sink)
        .await
        .expect("incremental (flag)");
    let ups = sink.upserts();
    assert!(
        ups.iter()
            .any(|m| m.remote_id == existing[1] && m.flags.seen),
        "flag change not reported: {:?}",
        sink.batches
    );
    assert!(
        ups.iter().all(|m| m.remote_id == existing[1]),
        "unrelated messages re-sent"
    );

    // Deletion.
    h.external_expunge(&mb.remote_id, &existing[2]).await;
    let mut sink = CollectSink::mirrored(&mi);
    let _c4 = h
        .adapter()
        .incremental_sync(&mb, &c3, &mi, &mut sink)
        .await
        .expect("incremental (expunge)");
    assert!(
        sink.removed().contains(&&existing[2]),
        "deletion not reported: {:?}",
        sink.batches
    );
}

/// Replaying the same cursor yields the same changes: sync is safe to retry.
pub async fn incremental_is_idempotent<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(2)).await;
    connect(&mut h).await;
    let mb = inbox(&mut h).await;
    let mi = Mirror::default();
    let mut sink = CollectSink::mirrored(&mi);
    let c0 = h
        .adapter()
        .initial_sync(&mb, &SyncPolicy::default(), &mut sink)
        .await
        .expect("initial");
    let id = h
        .external_append(&mb.remote_id, &sample_message(7, "Once"), true)
        .await;
    let before = mi.snapshot();
    let mut first = CollectSink::mirrored(&mi);
    h.adapter()
        .incremental_sync(&mb, &c0, &before, &mut first)
        .await
        .expect("first");
    let mut second = CollectSink::default();
    h.adapter()
        .incremental_sync(&mb, &c0, &before, &mut second)
        .await
        .expect("second");
    let ids = |s: &CollectSink| {
        s.upserts()
            .iter()
            .map(|m| m.remote_id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&first), vec![id]);
    assert_eq!(ids(&first), ids(&second));
}

/// `fetch_body` returns the complete message.
pub async fn fetch_body_returns_the_full_message<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(2)).await;
    connect(&mut h).await;
    let mb = inbox(&mut h).await;
    let mi = Mirror::default();
    let mut sink = CollectSink::mirrored(&mi);
    h.adapter()
        .initial_sync(&mb, &SyncPolicy::default(), &mut sink)
        .await
        .expect("initial");
    let target = sink.upserts()[0].remote_id.clone();
    let body = h
        .adapter()
        .fetch_body(&mb, &target)
        .await
        .expect("fetch_body");
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("Message-ID: <conf-"), "{text}");
    assert!(text.contains("Body of message"), "body missing: {text}");
    assert!(matches!(
        h.adapter().fetch_body(&mb, "999999").await,
        Err(ProviderError::NotFound(_))
    ));
}

/// Flags, moves, deletes and appends take effect and show up in later syncs.
pub async fn apply_flags_move_delete_append<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(3)).await;
    connect(&mut h).await;
    let mb = inbox(&mut h).await;
    let mi = Mirror::default();
    let ms = Mirror::default();
    let sent_id = h.sent_mailbox();
    let sent = RemoteMailbox {
        remote_id: sent_id.clone(),
        name: "Sent".into(),
        role_hint: Some(MailboxRole::Sent),
        parent: None,
        selectable: true,
    };
    let mut sink = CollectSink::mirrored(&mi);
    let c_inbox = h
        .adapter()
        .initial_sync(&mb, &SyncPolicy::default(), &mut sink)
        .await
        .expect("initial inbox");
    let ids: Vec<String> = sink.upserts().iter().map(|m| m.remote_id.clone()).collect();
    let mut sink = CollectSink::mirrored(&ms);
    let c_sent = h
        .adapter()
        .initial_sync(&sent, &SyncPolicy::default(), &mut sink)
        .await
        .expect("initial sent");

    // Flags.
    h.adapter()
        .apply(&ProviderOp::SetFlags {
            mailbox: mb.remote_id.clone(),
            remote_id: ids[0].clone(),
            seen: Some(true),
            flagged: Some(true),
            answered: None,
        })
        .await
        .expect("set flags");
    let mut sink = CollectSink::mirrored(&mi);
    let c_inbox = h
        .adapter()
        .incremental_sync(&mb, &c_inbox, &mi, &mut sink)
        .await
        .expect("incremental after flags");
    let flagged = sink
        .upserts()
        .into_iter()
        .find(|m| m.remote_id == ids[0])
        .expect("flagged message reported");
    assert!(flagged.flags.seen && flagged.flags.flagged);

    // Move inbox -> sent.
    h.adapter()
        .apply(&ProviderOp::Move {
            from: mb.remote_id.clone(),
            to: sent_id.clone(),
            remote_id: ids[1].clone(),
        })
        .await
        .expect("move");
    let mut sink = CollectSink::mirrored(&mi);
    let c_inbox = h
        .adapter()
        .incremental_sync(&mb, &c_inbox, &mi, &mut sink)
        .await
        .expect("incremental inbox after move");
    assert!(
        sink.removed().contains(&&ids[1]),
        "move did not remove from source: {:?}",
        sink.batches
    );
    let mut sink = CollectSink::mirrored(&ms);
    let c_sent = h
        .adapter()
        .incremental_sync(&sent, &c_sent, &ms, &mut sink)
        .await
        .expect("incremental sent after move");
    assert_eq!(
        sink.upserts().len(),
        1,
        "moved message must appear in destination: {:?}",
        sink.batches
    );

    // Delete.
    h.adapter()
        .apply(&ProviderOp::Delete {
            mailbox: mb.remote_id.clone(),
            remote_id: ids[2].clone(),
        })
        .await
        .expect("delete");
    let mut sink = CollectSink::mirrored(&mi);
    h.adapter()
        .incremental_sync(&mb, &c_inbox, &mi, &mut sink)
        .await
        .expect("incremental after delete");
    assert!(
        sink.removed().contains(&&ids[2]),
        "delete not reported: {:?}",
        sink.batches
    );

    // Append.
    let out = h
        .adapter()
        .apply(&ProviderOp::Append {
            mailbox: sent_id,
            raw: sample_message(55, "Appended"),
            seen: true,
            draft: false,
        })
        .await
        .expect("append");
    let mut sink = CollectSink::mirrored(&ms);
    h.adapter()
        .incremental_sync(&sent, &c_sent, &ms, &mut sink)
        .await
        .expect("incremental after append");
    let appended = sink.upserts();
    assert_eq!(appended.len(), 1, "{:?}", sink.batches);
    assert!(appended[0].flags.seen);
    if let Some(id) = out.new_remote_id {
        assert_eq!(appended[0].remote_id, id);
    }
}

/// Invalid cursors are reported as such rather than silently returning wrong data.
pub async fn stale_cursor_is_reported<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(2)).await;
    connect(&mut h).await;
    let mb = inbox(&mut h).await;
    let mi = Mirror::default();
    let mut sink = CollectSink::mirrored(&mi);
    let cursor = h
        .adapter()
        .initial_sync(&mb, &SyncPolicy::default(), &mut sink)
        .await
        .expect("initial");
    // Garbage is never accepted.
    let mut sink = CollectSink::mirrored(&mi);
    let err = h
        .adapter()
        .incremental_sync(&mb, "not-a-cursor", &mi, &mut sink)
        .await
        .expect_err("garbage cursor");
    assert!(matches!(err, ProviderError::CursorInvalid), "{err:?}");
    if h.invalidate_cursors(&mb.remote_id).await {
        let mut sink = CollectSink::mirrored(&mi);
        let err = h
            .adapter()
            .incremental_sync(&mb, &cursor, &mi, &mut sink)
            .await
            .expect_err("invalidated cursor");
        assert!(matches!(err, ProviderError::CursorInvalid), "{err:?}");
    }
}

/// `send` accepts a valid message (only for providers that can be exercised).
pub async fn send_works_when_supported<H: ConformanceHarness>() {
    let mut h = H::setup(&seeds(1)).await;
    if !h.can_send() {
        return;
    }
    connect(&mut h).await;
    let id = IdentityInfo {
        email: "me@example.com".into(),
        name: "Me".into(),
    };
    let raw = b"From: me@example.com\r\nTo: friend@example.com\r\nSubject: Hello\r\nMessage-ID: <sent-1@example.com>\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\n\r\nHi\r\n";
    h.adapter().send(raw, &id).await.expect("send");
}
