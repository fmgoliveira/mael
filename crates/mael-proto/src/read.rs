use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Draft, Message, MessageId, ThreadSummary};

/// One page of `GET /api/v1/threads`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThreadPage {
    /// Up to 50 threads, newest first.
    pub threads: Vec<ThreadSummary>,
    /// Opaque cursor for the next page; absent on the last page.
    pub next_cursor: Option<String>,
}

/// `GET /api/v1/threads/:id`: a thread with all its messages, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThreadDetail {
    /// The thread summary.
    pub thread: ThreadSummary,
    /// Messages with headers (no bodies), oldest first.
    pub messages: Vec<Message>,
}

/// Attachment metadata. Content comes from `/messages/:id/attachments/:aid`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachmentInfo {
    /// Attachment identifier.
    pub id: String,
    /// File name, when the sender gave one.
    pub filename: Option<String>,
    /// Media type.
    pub mime: String,
    /// Size in bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// `Content-ID` for `cid:` references.
    pub content_id: Option<String>,
    /// Displayed inside the body rather than offered as a download.
    pub inline: bool,
}

/// `GET /api/v1/messages/:id/body`. The HTML is sanitized: render it only in a sandboxed frame.
/// Remote images carry `data-mael-src` with a signed proxy URL; set `src` from it only when the
/// user allows remote images.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MessageBody {
    /// The message.
    pub message_id: MessageId,
    /// Sanitized HTML, when the message has an HTML part.
    pub html: Option<String>,
    /// Plain-text part, when present.
    pub text: Option<String>,
    /// Attachments and inline parts.
    pub attachments: Vec<AttachmentInfo>,
}

/// `GET /api/v1/drafts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftList {
    /// Drafts saved on the server, newest first.
    pub drafts: Vec<Draft>,
}
