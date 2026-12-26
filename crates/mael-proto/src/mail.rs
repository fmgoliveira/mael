use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{AccountId, DraftId, IdentityId, MailboxId, MessageId, ThreadId, Timestamp};

/// Which kind of provider an account talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Provider {
    /// Gmail / Google Workspace through the Gmail API.
    Gmail,
    /// Microsoft 365 / Outlook.com through Microsoft Graph.
    Graph,
    /// Generic IMAP + SMTP.
    Imap,
}

/// A connected mail account. Credentials never leave the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Account {
    /// Account identifier.
    pub id: AccountId,
    /// Label chosen by the user, shown only to them.
    pub name: String,
    /// Primary email address.
    pub email: String,
    /// Provider family.
    pub provider: Provider,
    /// Index 1..=12 into the `account-N` colour tokens.
    pub color: u8,
    /// Current sync health of the account.
    pub status: AccountStatus,
    /// Why the account is not `ok` (the last provider error, never mail content).
    pub status_detail: Option<String>,
    /// Place in the person's own ordering (0 first).
    pub position: u32,
}

/// `PUT /accounts/order`: the accounts in the order the person wants them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ReorderAccountsRequest {
    /// Account ids, first to last. Accounts left out go after these.
    pub ids: Vec<AccountId>,
}

/// Sync health of an account, reported by the server's sync supervisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AccountStatus {
    /// Up to date.
    Ok,
    /// A sync is running.
    Syncing,
    /// The provider rejected the credentials; the user must re-authenticate.
    AuthError,
    /// The provider cannot be reached; the server keeps retrying.
    Offline,
}

/// An address an account can send from (the account address or a send-as alias).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Identity {
    /// Identity identifier.
    pub id: IdentityId,
    /// Owning account.
    pub account_id: AccountId,
    /// Name shown in the From header.
    pub name: String,
    /// Email address.
    pub email: String,
    /// True for the identity pre-selected when composing from this account.
    pub is_default: bool,
    /// Where the identity came from.
    #[serde(default)]
    pub kind: IdentityKind,
    /// Signature used for new mail (id of a `Signature`), if any.
    #[serde(default)]
    pub signature_new: Option<String>,
    /// Signature used for replies and forwards, if any.
    #[serde(default)]
    pub signature_reply: Option<String>,
    /// Left out of the From list when composing (the person does not use this alias).
    #[serde(default)]
    pub hidden: bool,
}

/// Where an identity came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum IdentityKind {
    /// The account's own address.
    #[default]
    Primary,
    /// A send-as address the provider reported (Gmail sendAs, Graph aliases).
    Imported,
    /// An alias the user added by hand.
    Manual,
}

/// Role of a mailbox. Hides the Gmail label / Graph folder / IMAP folder difference from the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MailboxRole {
    /// Incoming mail.
    Inbox,
    /// Sent mail.
    Sent,
    /// Drafts.
    Drafts,
    /// Archive; conversations here are "Done".
    Archive,
    /// Deleted mail.
    Trash,
    /// Junk mail.
    Spam,
    /// Snoozed conversations, hidden from the inbox until they wake.
    Snoozed,
    /// Any other user folder or label.
    Custom,
}

/// A folder or label of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Mailbox {
    /// Mailbox identifier.
    pub id: MailboxId,
    /// Owning account.
    pub account_id: AccountId,
    /// Display name.
    pub name: String,
    /// Role, or `custom`.
    pub role: MailboxRole,
    /// Parent mailbox for nested folders.
    pub parent_id: Option<MailboxId>,
    /// Number of unread threads.
    pub unread_count: u32,
    /// Total number of threads.
    pub total_count: u32,
}

/// Smart Inbox category assigned by the server to every new conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Category {
    /// Mail from real people.
    People,
    /// Calendar invitations.
    Invitations,
    /// Automated notifications.
    Notifications,
    /// Newsletters and bulk mail.
    Newsletters,
}

/// A name and email address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Address {
    /// Display name, when the header had one.
    pub name: Option<String>,
    /// Email address.
    pub email: String,
}

/// One row of a message list: a conversation with its latest state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThreadSummary {
    /// Thread identifier.
    pub id: ThreadId,
    /// Owning account.
    pub account_id: AccountId,
    /// Subject of the conversation.
    pub subject: String,
    /// People in the conversation, most recent first.
    pub participants: Vec<Address>,
    /// Short plain-text preview of the latest message.
    pub snippet: String,
    /// Date of the latest message.
    pub last_date: Timestamp,
    /// True when at least one message is unread.
    pub unread: bool,
    /// True when pinned by the user; pinned threads sort to the top.
    pub pinned: bool,
    /// Smart Inbox category.
    pub category: Category,
    /// Mailboxes (labels or folders) the thread is in.
    pub labels: Vec<MailboxId>,
    /// True when any message has an attachment.
    pub has_attachments: bool,
    /// Number of messages in the thread.
    pub message_count: u32,
    /// Where the thread sorts in lists: the later of `last_date` and the moment it came back
    /// from a snooze or a follow-up reminder. Lists are ordered by it, newest first.
    #[serde(default)]
    pub sort_date: Timestamp,
    /// When a snoozed thread returns; present only while it is snoozed.
    #[serde(default)]
    pub snoozed_until: Option<Timestamp>,
    /// When the follow-up reminder fires, if one is waiting for a reply.
    #[serde(default)]
    pub reminder_at: Option<Timestamp>,
    /// Why the thread came back to the top (shown as a chip until it is read).
    #[serde(default)]
    pub wake_reason: Option<WakeReason>,
    /// Held in "New senders" by the Gatekeeper; not shown in the inbox.
    #[serde(default)]
    pub screened: bool,
    /// Notifications are muted for this thread (by a rule).
    #[serde(default)]
    pub muted: bool,
    /// The newest fresh one-time code of the conversation (see [`Message::code`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
    /// Your private note on the conversation. Local to Mael: never sent to anyone or written to
    /// the provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    /// The bundle this conversation belongs to (Smart Inbox "Notifications" only). Clients show
    /// two or more of the same bundle as one row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bundle: Option<Bundle>,
}

/// Why a thread returned to the top of the inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WakeReason {
    /// Its snooze ended (or a reply arrived while snoozed).
    Snooze,
    /// Nobody answered a mail you asked to follow up on.
    Reminder,
}

/// Parsed headers of a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MessageHeaders {
    /// Value of the `Message-ID` header, without angle brackets.
    pub message_id: Option<String>,
    /// Subject line.
    pub subject: String,
    /// Sender.
    pub from: Vec<Address>,
    /// Primary recipients.
    pub to: Vec<Address>,
    /// Carbon-copy recipients.
    pub cc: Vec<Address>,
    /// Blind-copy recipients (only present on sent mail and drafts).
    pub bcc: Vec<Address>,
    /// Reply-To addresses.
    pub reply_to: Vec<Address>,
    /// Sent date.
    pub date: Timestamp,
    /// `In-Reply-To` header, without angle brackets.
    pub in_reply_to: Option<String>,
    /// `References` header, oldest first, without angle brackets.
    pub references: Vec<String>,
}

/// How a tracker was found in a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TrackerKind {
    /// An image from a known tracking host.
    Pixel,
    /// A 1x1 or hidden image from any host.
    Beacon,
    /// A link through a known click-tracking redirector.
    Link,
}

/// One known tracker found in a message. Only the host is kept, never the URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrackerHit {
    /// Host name of the tracker.
    pub host: String,
    /// How it was found.
    pub kind: TrackerKind,
}

/// A group of repetitive automated mail that the inbox collapses into one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Bundle {
    /// Receipts, invoices and payment confirmations.
    Receipts,
    /// Shipping and delivery updates.
    Deliveries,
    /// Code and developer notifications (GitHub, CI, package registries).
    Dev,
}

/// What the user decided about one sender's bundling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BundleChoice {
    /// Let Mael decide (forget the override).
    Auto,
    /// Never bundle this sender.
    Never,
    /// Always bundle this sender as receipts.
    Receipts,
    /// Always bundle this sender as deliveries.
    Deliveries,
    /// Always bundle this sender as code and dev.
    Dev,
}

/// Why a message looks suspicious.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WarningKind {
    /// SPF, DKIM or DMARC failed.
    AuthFailed,
    /// Replies go to another domain than the sender's.
    ReplyToMismatch,
    /// The sender's domain imitates one the user writes to.
    LookalikeDomain,
    /// The display name shows an address or domain that is not the sender's.
    DisplayNameSpoof,
}

/// A reason to doubt a message. Advice only: Mael never blocks or moves mail because of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MessageWarning {
    /// What looks wrong.
    pub kind: WarningKind,
    /// What the client names in its explanation: the failed checks, the other domain, the domain
    /// imitated or the address claimed in the name.
    pub detail: Option<String>,
}

/// Per-message flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MessageFlags {
    /// Message has been read.
    pub seen: bool,
    /// Starred / flagged.
    pub flagged: bool,
    /// Message is a draft.
    pub draft: bool,
    /// Message has been replied to.
    pub answered: bool,
}

/// A message. Bodies are fetched lazily from `GET /api/v1/messages/:id/body`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Message {
    /// Message identifier.
    pub id: MessageId,
    /// Thread it belongs to.
    pub thread_id: ThreadId,
    /// Owning account.
    pub account_id: AccountId,
    /// Mailboxes the message is in.
    pub mailbox_ids: Vec<MailboxId>,
    /// Parsed headers.
    pub headers: MessageHeaders,
    /// Flags.
    pub flags: MessageFlags,
    /// Short plain-text preview.
    pub snippet: String,
    /// True when the message has attachments.
    pub has_attachments: bool,
    /// Size in bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// Known trackers found in the body. `None` until the body has been analysed (not cached
    /// yet); empty when it was analysed and none were found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trackers: Option<Vec<TrackerHit>>,
    /// Reasons the message looks suspicious. `None` until it has been checked; empty when nothing
    /// looks wrong, the sender is trusted or the message is yours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub warnings: Option<Vec<MessageWarning>>,
    /// One-time login or verification code of a notification, for about 30 minutes after the
    /// message date. Clients copy it from here; it is never sent in push messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
}

/// A draft being composed. Saved with the `save_draft` op and synced to every device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Draft {
    /// Draft identifier, generated by the client.
    pub id: DraftId,
    /// Identity the draft will be sent from.
    pub identity_id: IdentityId,
    /// Message this is a reply to or forward of.
    pub in_reply_to: Option<MessageId>,
    /// Primary recipients.
    pub to: Vec<Address>,
    /// Carbon-copy recipients.
    pub cc: Vec<Address>,
    /// Blind-copy recipients.
    pub bcc: Vec<Address>,
    /// Subject line.
    pub subject: String,
    /// Body as email-safe HTML.
    pub body_html: String,
    /// Plain-text alternative.
    pub body_text: String,
    /// Files attached to the draft, uploaded with `POST /api/v1/uploads` beforehand.
    #[serde(default)]
    pub attachments: Vec<DraftAttachment>,
}

/// A file uploaded for a draft. Inline images carry a `content_id` and are referenced from the
/// body as `cid:<content_id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftAttachment {
    /// Upload identifier returned by `POST /api/v1/uploads`.
    pub id: String,
    /// File name shown to the recipient.
    pub filename: String,
    /// Media type.
    pub mime: String,
    /// Size in bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// Set for inline images: the body references them as `cid:<content_id>`.
    pub content_id: Option<String>,
}

/// A synced user setting (`set_setting` op).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Setting {
    /// Setting key, for example `density` or `shortcuts.preset`.
    pub key: String,
    /// JSON value.
    #[ts(type = "unknown")]
    pub value: serde_json::Value,
}

/// Which providers the server has OAuth credentials for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OAuthProviders {
    /// `MAEL_GOOGLE_CLIENT_ID` and secret are set.
    pub google: bool,
    /// `MAEL_MS_CLIENT_ID` and secret are set.
    pub microsoft: bool,
}

/// Body of `POST /api/v1/oauth/:provider/start`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OAuthStartRequest {
    /// Reconnect this account (after `auth_error`) instead of adding a new one.
    pub account_id: Option<AccountId>,
}

/// Response of `POST /api/v1/oauth/:provider/start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OAuthStartResponse {
    /// Where to send the browser: the provider's consent page.
    pub url: String,
}

/// Result of `POST /api/v1/accounts/test`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TestAccountResponse {
    /// The server could log in.
    pub ok: bool,
    /// What went wrong (or a short note on success), never containing the password.
    pub detail: Option<String>,
}

/// Changes the role of one mailbox. `role: null` goes back to the automatic guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RoleOverride {
    /// Mailbox to change.
    pub mailbox_id: MailboxId,
    /// New role, or `null` to remove the override.
    pub role: Option<MailboxRole>,
}

/// Transport security of an IMAP or SMTP connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConnectionSecurity {
    /// TLS from the first byte (IMAPS 993, SMTPS 465).
    Tls,
    /// Plain connection upgraded with STARTTLS (IMAP 143, SMTP 587).
    Starttls,
    /// No encryption. Only accepted for loopback and test servers.
    Plain,
}

/// Server settings of a generic IMAP/SMTP account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImapSettings {
    /// IMAP host name.
    pub imap_host: String,
    /// IMAP port.
    pub imap_port: u16,
    /// IMAP transport security.
    pub imap_security: ConnectionSecurity,
    /// SMTP host name.
    pub smtp_host: String,
    /// SMTP port.
    pub smtp_port: u16,
    /// SMTP transport security.
    pub smtp_security: ConnectionSecurity,
    /// Login name for both servers.
    pub username: String,
    /// Password or app password. Stored sealed on the server, never returned.
    pub password: String,
}

/// Request body of `POST /api/v1/accounts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreateAccountRequest {
    /// Provider family. Only `imap` is accepted until the Gmail and Graph adapters land.
    pub provider: Provider,
    /// Label of the account, shown only to its owner (sidebar, settings).
    pub name: String,
    /// Name recipients see in `From`. Defaults to `name`.
    #[serde(default)]
    pub sender_name: Option<String>,
    /// Primary email address.
    pub email: String,
    /// Colour index 1..=12; the server picks the next free one when absent.
    pub color: Option<u8>,
    /// Required when `provider` is `imap`.
    pub imap: Option<ImapSettings>,
}

/// Request body of `PATCH /api/v1/accounts/:id`. Absent fields stay unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AccountPatch {
    /// New label.
    pub name: Option<String>,
    /// New colour index 1..=12.
    pub color: Option<u8>,
    /// Role changes for individual mailboxes (for example "this folder is the archive").
    pub role_overrides: Option<Vec<RoleOverride>>,
}
