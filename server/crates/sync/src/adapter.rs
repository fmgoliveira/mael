//! The provider adapter interface.
//!
//! One trait, implemented per provider (IMAP now, Gmail and Graph later). Sync and operation
//! logic only ever talks to this trait, so it is provider-agnostic. Adapters are *dumb
//! transports*: they move bytes and flags between a provider and Mael and know nothing about the
//! database, threading or categories.

use std::time::Duration;

use async_trait::async_trait;
use mael_proto::{MailboxRole, MessageFlags};

/// Why a provider call failed. The kind decides how the supervisor reacts.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// The provider rejected the credentials. Retrying is pointless until the user fixes them.
    #[error("authentication failed: {0}")]
    Auth(String),
    /// Network or server trouble. Retry with backoff.
    #[error("provider unreachable: {0}")]
    Offline(String),
    /// The stored sync cursor is no longer valid (for example IMAP `UIDVALIDITY` changed):
    /// the mailbox must be synced from scratch.
    #[error("sync cursor is no longer valid")]
    CursorInvalid,
    /// The referenced mailbox or message does not exist (any more).
    #[error("not found: {0}")]
    NotFound(String),
    /// The provider refused the operation permanently (bad recipient, over quota, too large).
    #[error("rejected by provider: {0}")]
    Rejected(String),
    /// The provider answered something unexpected.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// This provider cannot do that.
    #[error("not supported by this provider")]
    Unsupported,
}

impl ProviderError {
    /// Whether the provider throttled us or reported an exhausted quota. The adapters report
    /// both as `Offline` with the provider's wording, so this looks at the text.
    pub fn is_rate_limited(&self) -> bool {
        let ProviderError::Offline(m) = self else {
            return false;
        };
        let m = m.to_ascii_lowercase();
        ["rate limit", "429", "too many requests", "throttl", "quota"]
            .iter()
            .any(|k| m.contains(k))
    }

    /// Whether the call is worth retrying later without any user action.
    pub fn is_transient(&self) -> bool {
        matches!(self, ProviderError::Offline(_) | ProviderError::Protocol(_))
    }
}

/// Convenience alias.
pub type ProviderResult<T> = Result<T, ProviderError>;

/// What a connection can do, reported by [`ProviderAdapter::connect`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// The provider can notify about changes while [`ProviderAdapter::wait_for_changes`] waits (IMAP IDLE).
    pub push: bool,
    /// Moves are atomic (IMAP `MOVE`); otherwise the adapter emulates them with copy + delete.
    pub native_move: bool,
}

/// A folder or label as the provider names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMailbox {
    /// Provider identifier (IMAP path, Gmail label id, Graph folder id). Stable across syncs.
    pub remote_id: String,
    /// Display name (last path component).
    pub name: String,
    /// Role announced by the provider (IMAP `SPECIAL-USE`); `None` means infer from the name.
    pub role_hint: Option<MailboxRole>,
    /// Remote id of the parent folder, if nested.
    pub parent: Option<String>,
    /// Messages can be listed in it (false for pure containers such as `[Gmail]`).
    pub selectable: bool,
}

/// How much to download during the first sync of a mailbox (PLAN D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncPolicy {
    /// Messages per delivered batch.
    pub batch_size: usize,
}

impl Default for SyncPolicy {
    fn default() -> Self {
        Self { batch_size: 200 }
    }
}

/// A calendar as the provider lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCalendar {
    /// Provider id.
    pub remote_id: String,
    /// Display name.
    pub name: String,
    /// The account's main calendar.
    pub is_primary: bool,
    /// IANA zone of the calendar, used for all-day events.
    pub time_zone: Option<String>,
}

/// The time range events are read for, unix ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarWindow {
    /// Start of the window (inclusive).
    pub from_ms: i64,
    /// End of the window (exclusive).
    pub to_ms: i64,
}

/// One event occurrence (recurring series are expanded by the provider).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEvent {
    /// Provider id of this occurrence.
    pub id: String,
    /// Provider id of the recurring series, if any.
    pub series_id: Option<String>,
    /// Provider change tag.
    pub etag: Option<String>,
    /// Title (may be empty).
    pub title: String,
    /// Start, unix ms.
    pub start_ms: i64,
    /// End, unix ms, exclusive.
    pub end_ms: i64,
    /// IANA zone, when known.
    pub tz: Option<String>,
    /// Date-only event.
    pub all_day: bool,
    /// Location.
    pub location: Option<String>,
    /// `confirmed`, `tentative` or `cancelled`.
    pub status: String,
    /// The person's answer.
    pub response: mael_proto::EventResponse,
    /// Blocks time.
    pub busy: bool,
    /// Link into the provider's web app.
    pub web_link: Option<String>,
    /// People invited.
    pub attendee_count: u32,
}

/// Read access to a provider's calendars. There are deliberately no write methods yet; a later
/// agenda app would add them here.
#[async_trait]
pub trait CalendarSource: Send {
    /// The calendars the account can read.
    async fn list_calendars(&mut self) -> ProviderResult<Vec<RemoteCalendar>>;

    /// Every event of `calendar` that overlaps `window`, recurring events expanded. Asking for the
    /// whole window each time keeps the stored copy exact; a provider sync token can replace
    /// this later.
    async fn sync_events(
        &mut self,
        calendar: &RemoteCalendar,
        window: CalendarWindow,
    ) -> ProviderResult<Vec<RemoteEvent>>;
}

/// Raw bytes of a message as far as the adapter fetched them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawContent {
    /// Only the header block (envelope sync).
    Headers(Vec<u8>),
    /// The complete RFC 5322 message.
    Full(Vec<u8>),
}

impl RawContent {
    /// The bytes, whichever kind.
    pub fn bytes(&self) -> &[u8] {
        match self {
            RawContent::Headers(b) | RawContent::Full(b) => b,
        }
    }
}

/// A message as reported by a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMessage {
    /// Id inside its mailbox (IMAP UID as a decimal string).
    pub remote_id: String,
    /// Current flags.
    pub flags: MessageFlags,
    /// Provider's received date, unix ms. Used when the `Date` header is missing.
    pub internal_date: i64,
    /// Size in bytes as reported by the provider.
    pub size: u64,
    /// Header block or full message.
    pub raw: RawContent,
    /// The provider's own conversation id (Gmail `threadId`, Graph `conversationId`). When set
    /// it decides the conversation alone; `None` (IMAP) means thread by headers.
    pub thread_key: Option<String>,
    /// The provider holds this message for sending later (Gmail's `SCHEDULED` label). Messages
    /// in Sent with a date in the future count as scheduled even when this is false.
    pub scheduled: bool,
}

/// A batch of changes in one mailbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailboxDelta {
    /// New or changed messages (flags changes arrive here too, with their current flags).
    pub upserts: Vec<RemoteMessage>,
    /// Remote ids that no longer exist in the mailbox.
    pub removed: Vec<String>,
}

impl MailboxDelta {
    /// Nothing to apply.
    pub fn is_empty(&self) -> bool {
        self.upserts.is_empty() && self.removed.is_empty()
    }
}

/// Receives batches while an adapter syncs, so a large mailbox never sits in memory at once.
#[async_trait]
pub trait DeltaSink: Send {
    /// Applies one batch. An error aborts the sync.
    async fn deliver(&mut self, delta: MailboxDelta) -> ProviderResult<()>;
}

/// What the caller currently holds for a mailbox. Providers without change feeds (plain IMAP)
/// compare it with the server to find removed messages and changed flags.
#[async_trait]
pub trait KnownState: Send + Sync {
    /// `(remote id, flags)` of every message held locally in the mailbox.
    async fn messages(&self) -> ProviderResult<Vec<(String, MessageFlags)>>;
}

/// A change to apply at the provider. Mailbox arguments are remote ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderOp {
    /// Set or clear flags (`None` leaves a flag alone).
    SetFlags {
        /// Mailbox holding the message.
        mailbox: String,
        /// Message id in that mailbox.
        remote_id: String,
        /// `\Seen`.
        seen: Option<bool>,
        /// `\Flagged`.
        flagged: Option<bool>,
        /// `\Answered`.
        answered: Option<bool>,
    },
    /// Move a message between mailboxes.
    Move {
        /// Source mailbox.
        from: String,
        /// Destination mailbox.
        to: String,
        /// Message id in the source mailbox.
        remote_id: String,
    },
    /// Also put a message into another mailbox (a label, for providers where messages can live in
    /// several). Folder providers make a copy.
    Copy {
        /// Mailbox the message is in.
        from: String,
        /// Mailbox to add it to.
        to: String,
        /// Message id in the source mailbox.
        remote_id: String,
    },
    /// Take a message out of one mailbox. Folder providers delete it; label providers (Gmail)
    /// only drop the label, and delete for real when `mailbox` is the trash.
    Delete {
        /// Mailbox holding the message.
        mailbox: String,
        /// Message id.
        remote_id: String,
    },
    /// Delete a message for good, without a stop in the trash. Used for the copies of drafts,
    /// which are rewritten on every save and must not pile up in the trash.
    Purge {
        /// Mailbox holding the message.
        mailbox: String,
        /// Message id.
        remote_id: String,
    },
    /// Create a mailbox (a label, a folder) and report its remote id in
    /// [`ApplyOutcome::new_remote_id`]. Used once per account for the snooze mailbox.
    CreateMailbox {
        /// Display name, [`SNOOZED_MAILBOX`] for the snooze mailbox. Providers without nesting
        /// use [`SNOOZED_MAILBOX_FLAT`] instead.
        name: String,
    },
    /// Store a new message (drafts, sent copies).
    Append {
        /// Destination mailbox.
        mailbox: String,
        /// Complete RFC 5322 message.
        raw: Vec<u8>,
        /// Mark as read.
        seen: bool,
        /// Mark as draft.
        draft: bool,
    },
}

/// Name of the mailbox snoozed mail waits in (a nested label on Gmail).
pub const SNOOZED_MAILBOX: &str = "Mael/Snoozed";

/// The same mailbox where names cannot nest (Graph and IMAP folders).
pub const SNOOZED_MAILBOX_FLAT: &str = "Mael Snoozed";

/// Result of [`ProviderAdapter::apply`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyOutcome {
    /// Id of the message in its new location (after a move or append), when the provider says so.
    pub new_remote_id: Option<String>,
}

/// Who a message is sent as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityInfo {
    /// Address used in the envelope.
    pub email: String,
    /// Display name.
    pub name: String,
}

/// Result of [`ProviderAdapter::send`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendOutcome {
    /// The provider already stored a copy in Sent (Gmail, Graph). When false the caller appends one.
    pub saved_to_sent: bool,
}

/// An address the provider lets the account send as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteIdentity {
    /// Address.
    pub email: String,
    /// Display name.
    pub name: String,
    /// The signature the provider holds for it (Gmail `sendAs.signature`), as HTML.
    pub signature_html: Option<String>,
    /// True for the account's own address.
    pub primary: bool,
}

/// A person from the provider's address book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteContact {
    /// Address.
    pub email: String,
    /// Name, if the address book has one.
    pub name: Option<String>,
}

/// A contact's picture as the provider holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePhoto {
    /// `image/png`, `image/jpeg`, `image/gif` or `image/webp`.
    pub content_type: &'static str,
    /// The image bytes.
    pub bytes: Vec<u8>,
}

/// Largest picture kept.
pub const MAX_PHOTO_BYTES: usize = 512 * 1024;

impl RemotePhoto {
    /// Accepts bytes only if they really are a small PNG, JPEG, GIF or WebP (the provider's
    /// `Content-Type` is not trusted).
    pub fn sniff(bytes: Vec<u8>) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_PHOTO_BYTES {
            return None;
        }
        let content_type = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else if bytes.starts_with(b"GIF8") {
            "image/gif"
        } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            "image/webp"
        } else {
            return None;
        };
        Some(Self {
            content_type,
            bytes,
        })
    }
}

/// What to look for when the provider's own index is searched. Only the positive conditions of
/// the user's query: the provider is asked for candidates, and the server's own search decides
/// what finally matches (negation, exact phrases, flags the provider cannot express).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteSearch {
    /// Free words.
    pub text: Vec<String>,
    /// Sender names or addresses.
    pub from: Vec<String>,
    /// Recipient names or addresses.
    pub to: Vec<String>,
    /// Subject words.
    pub subject: Vec<String>,
    /// Must have an attachment.
    pub has_attachment: bool,
    /// Must be unread.
    pub unread: bool,
    /// Must be starred.
    pub starred: bool,
    /// On or after this day (unix ms).
    pub after_ms: Option<i64>,
    /// Before this day (unix ms).
    pub before_ms: Option<i64>,
}

impl RemoteSearch {
    /// True when nothing would narrow the search.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `(year, month, day)` of a unix-millisecond time, UTC.
pub fn civil_day(ms: i64) -> (i64, u32, u32) {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The provider interface. Implementations must be cancel-safe at `await` points: the
/// supervisor aborts the task when an account is removed.
#[async_trait]
pub trait ProviderAdapter: Send {
    /// Opens the connection and authenticates.
    async fn connect(&mut self) -> ProviderResult<Capabilities>;

    /// Lists every folder/label.
    async fn list_mailboxes(&mut self) -> ProviderResult<Vec<RemoteMailbox>>;

    /// First sync of a mailbox: delivers every message in batches and returns the cursor to pass
    /// to [`ProviderAdapter::incremental_sync`] next time.
    async fn initial_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        policy: &SyncPolicy,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String>;

    /// Delivers what changed since `cursor` and returns the new cursor. Returns
    /// [`ProviderError::CursorInvalid`] when the cursor can no longer be used.
    async fn incremental_sync(
        &mut self,
        mailbox: &RemoteMailbox,
        cursor: &str,
        known: &dyn KnownState,
        sink: &mut dyn DeltaSink,
    ) -> ProviderResult<String>;

    /// Fetches the complete raw message.
    async fn fetch_body(
        &mut self,
        mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>>;

    /// Fetches the complete raw message for the background backfill: unlike [`Self::fetch_body`]
    /// (a message the person opened), it may wait for the provider's rate budget. The default is
    /// `fetch_body`.
    async fn fetch_body_background(
        &mut self,
        mailbox: &RemoteMailbox,
        remote_id: &str,
    ) -> ProviderResult<Vec<u8>> {
        self.fetch_body(mailbox, remote_id).await
    }

    /// Applies a change at the provider.
    async fn apply(&mut self, op: &ProviderOp) -> ProviderResult<ApplyOutcome>;

    /// Sends a message.
    async fn send(&mut self, mime: &[u8], identity: &IdentityInfo) -> ProviderResult<SendOutcome>;

    /// Searches the provider's own index (mail the server has not synced, such as older mail).
    /// Returns candidates as `(mailbox remote id, message)`, newest first, at most `limit`
    /// messages. A message in several mailboxes is reported once per mailbox listed in `within`.
    async fn search(
        &mut self,
        _query: &RemoteSearch,
        _within: &[RemoteMailbox],
        _limit: usize,
    ) -> ProviderResult<Vec<(String, RemoteMessage)>> {
        Err(ProviderError::Unsupported)
    }

    /// Addresses the account can send as. Providers without that notion report none.
    async fn identities(&mut self) -> ProviderResult<Vec<RemoteIdentity>> {
        Ok(Vec::new())
    }

    /// The provider's address book. Providers without one report none.
    async fn contacts(&mut self) -> ProviderResult<Vec<RemoteContact>> {
        Ok(Vec::new())
    }

    /// The picture the provider has for an address (address book, then the organisation's
    /// directory). `None` when it has none or this provider has no pictures.
    async fn photo(&mut self, _email: &str) -> ProviderResult<Option<RemotePhoto>> {
        Ok(None)
    }

    /// The provider's conversation id of every message in the account, as
    /// `(remote id, conversation id)`. `None` when the provider has no conversations of its own
    /// (IMAP): Mael then threads by headers. Used once to repair conversations stored before
    /// Mael used the provider's ids.
    async fn thread_keys(&mut self) -> ProviderResult<Option<Vec<(String, String)>>> {
        Ok(None)
    }

    /// The calendar of this account, for providers that have one (Gmail, Microsoft 365).
    fn calendar(&mut self) -> Option<&mut dyn CalendarSource> {
        None
    }

    /// Waits up to `timeout` for the provider to signal changes. Returns true if something may
    /// have changed. The default just sleeps, so the caller polls.
    async fn wait_for_changes(&mut self, timeout: Duration) -> ProviderResult<bool> {
        tokio::time::sleep(timeout).await;
        Ok(true)
    }
}

#[cfg(test)]
mod photo_tests {
    use super::*;

    #[test]
    fn only_real_small_images_are_kept() {
        assert_eq!(
            RemotePhoto::sniff(vec![0xFF, 0xD8, 0xFF, 0xE0, 1]).map(|p| p.content_type),
            Some("image/jpeg")
        );
        assert!(RemotePhoto::sniff(b"<svg onload=alert(1)>".to_vec()).is_none());
        assert!(RemotePhoto::sniff(vec![0x89, b'P', b'N', b'G', 0, 0, 0]).is_some());
        assert!(RemotePhoto::sniff(vec![0xFF; MAX_PHOTO_BYTES + 1]).is_none());
        assert!(RemotePhoto::sniff(Vec::new()).is_none());
    }
}

#[cfg(test)]
mod rate_limit_tests {
    use super::ProviderError;

    #[test]
    fn throttling_is_told_from_plain_outages() {
        assert!(ProviderError::Offline("rate limited: slow down".into()).is_rate_limited());
        assert!(ProviderError::Offline("429 Too Many Requests: x".into()).is_rate_limited());
        assert!(ProviderError::Offline("ApplicationThrottled".into()).is_rate_limited());
        assert!(!ProviderError::Offline("connection reset".into()).is_rate_limited());
        assert!(!ProviderError::Auth("quota".into()).is_rate_limited());
    }
}
