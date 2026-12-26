use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Address, Draft, Message, MessageId, ThreadSummary};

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
    /// How to leave the mailing list this message came from, when it offers a way.
    #[serde(default)]
    pub unsubscribe: Option<UnsubscribeInfo>,
    /// The calendar invitation in this message, when it has one.
    #[serde(default)]
    pub invite: Option<Invite>,
}

/// What the organizer's calendar part says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum InviteMethod {
    /// An invitation or an update to one.
    Request,
    /// The event was cancelled.
    Cancel,
    /// Someone answered an invitation.
    Reply,
    /// Anything else.
    Other,
}

/// How a person answers an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RsvpResponse {
    /// Going.
    Accepted,
    /// Maybe.
    Tentative,
    /// Not going.
    Declined,
}

/// A start or end time as the invitation wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InviteTime {
    /// `YYYY-MM-DD` for a whole day, else `YYYY-MM-DDTHH:MM:SS`, with a trailing `Z` when it is
    /// UTC. Without `Z` it is wall-clock time in `time_zone` (floating time when that is absent).
    pub iso: String,
    /// Zone name given with the time (IANA, or a Windows name from Outlook).
    pub time_zone: Option<String>,
    /// A date without a time.
    pub all_day: bool,
}

/// A person invited to the event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InviteAttendee {
    /// Name and address.
    pub address: Address,
    /// Their answer, absent when they have not answered.
    pub status: Option<RsvpResponse>,
}

/// A calendar invitation, cancellation or answer found in a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Invite {
    /// What the organizer sent.
    pub method: InviteMethod,
    /// Title of the event.
    pub title: String,
    /// Start.
    pub start: Option<InviteTime>,
    /// End.
    pub end: Option<InviteTime>,
    /// Where it happens.
    pub location: Option<String>,
    /// Notes, shortened.
    pub description: Option<String>,
    /// Who organizes it.
    pub organizer: Option<Address>,
    /// Everyone invited (at most 200).
    pub attendees: Vec<InviteAttendee>,
    /// The event repeats; Mael shows the first occurrence only.
    pub recurring: bool,
    /// The user's answer: what they sent from Mael, else what the invitation lists for them.
    pub my_status: Option<RsvpResponse>,
    /// The user can answer: a request addressed to one of their own addresses.
    pub can_respond: bool,
    /// Events in the person's calendars that overlap this one (empty without calendar access).
    pub conflicts: Vec<crate::ConflictRef>,
}

/// `POST /api/v1/messages/:id/rsvp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RsvpRequest {
    /// The answer to send to the organizer.
    pub response: RsvpResponse,
}

/// What a `List-Unsubscribe` header allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnsubscribeInfo {
    /// Best method the server can carry out without a browser.
    pub method: UnsubscribeMethod,
    /// Web page to open when `method` is `url`.
    pub url: Option<String>,
}

/// How an unsubscribe request is made, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UnsubscribeMethod {
    /// RFC 8058: the server POSTs the request itself.
    OneClick,
    /// The server sends a mail to the list's unsubscribe address.
    Mailto,
    /// Only a web page exists; the client opens it.
    Url,
}

/// `GET /api/v1/drafts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftList {
    /// Drafts saved on the server, newest first.
    pub drafts: Vec<Draft>,
}
