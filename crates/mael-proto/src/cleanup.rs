//! Newsletter cleanup: volume per subscription sender, bulk unsubscribe and move to Trash.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{MailboxId, ThreadId, Timestamp};

/// How the newsletter list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NewsletterSort {
    /// Most mail first.
    #[default]
    Volume,
    /// Least opened first.
    OpenRate,
    /// Most recent mail first.
    LastReceived,
}

/// One subscription sender with what it sent in the chosen window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NewsletterSender {
    /// Lower-case address (senders are grouped by address, never by display name).
    pub email: String,
    /// The display name most recently used with the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// Domain of the address.
    pub domain: String,
    /// Messages received in the window.
    pub received: u32,
    /// Of those, how many were opened (marked read).
    pub read: u32,
    /// Conversations not in Trash or Spam yet: what moving this sender to Trash would touch.
    pub conversations: u32,
    /// Of those, how many are still unread.
    pub unread: u32,
    /// `read / received`, 0 to 1.
    pub open_rate: f64,
    /// Average messages per month over the window (or over the sender's whole history).
    pub per_month: f64,
    /// When the newest one arrived.
    pub last_received: Timestamp,
    /// When Mael unsubscribed from this sender, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unsubscribed_at: Option<Timestamp>,
}

/// One page of `GET /api/v1/senders/newsletters`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NewsletterPage {
    /// The senders of this page.
    pub senders: Vec<NewsletterSender>,
    /// How many senders there are in all.
    pub total: u32,
    /// Pass back as `cursor` for the next page; absent on the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_cursor: Option<String>,
}

/// `POST /api/v1/senders/cleanup`: what to do with the chosen senders. Moving to Trash is the
/// only way mail is ever removed here; nothing is deleted for good.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupRequest {
    /// Sender addresses (at most 100).
    pub senders: Vec<String>,
    /// Leave the mailing list (one-click POST, or a mail the list asked for).
    pub unsubscribe: bool,
    /// Move their conversations to Trash.
    pub trash: bool,
    /// Also move their future mail to Trash (creates a rule).
    #[serde(default)]
    pub trash_future: bool,
}

/// What happened to the unsubscribe step of one sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CleanupStep {
    /// Not asked for.
    Skipped,
    /// Done now.
    Done,
    /// Mael had already unsubscribed from this sender.
    Already,
    /// The list only offers a web page: `page_url` is where to finish by hand.
    Page,
    /// It did not work: see `reason`.
    Failed,
}

/// A conversation moved to Trash and the labels it had, so an undo can put it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashedThread {
    /// The conversation.
    pub id: ThreadId,
    /// Its mailboxes and labels before the move.
    pub labels: Vec<MailboxId>,
}

/// The outcome for one sender.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupResult {
    /// The sender.
    pub email: String,
    /// The unsubscribe step.
    pub unsubscribe: CleanupStep,
    /// Web page to open when `unsubscribe` is `page`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page_url: Option<String>,
    /// Why the unsubscribe or the move failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// Conversations moved to Trash.
    pub trashed: Vec<TrashedThread>,
    /// A rule now sends their future mail to Trash.
    pub rule: bool,
}

/// Response of `POST /api/v1/senders/cleanup`: one result per requested sender, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupResponse {
    /// Per-sender results.
    pub results: Vec<CleanupResult>,
}
