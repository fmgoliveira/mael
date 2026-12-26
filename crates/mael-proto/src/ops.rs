use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    AccountId, BundleChoice, Category, Draft, DraftId, MailboxId, MessageId, OpId, ThreadId,
    Timestamp,
};

/// One mutation requested by a client. Operations are idempotent and applied optimistically by the client first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "snake_case")]
#[ts(export)]
pub enum Op {
    /// Mark threads Done (move to the archive role).
    Archive {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
    },
    /// Undo Done: move threads from the archive back to the inbox.
    Undone {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
    },
    /// Move threads to the trash.
    Trash {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
    },
    /// Move threads to the spam mailbox.
    Spam {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
    },
    /// Move threads to a mailbox.
    Move {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// Destination mailbox.
        mailbox_id: MailboxId,
    },
    /// Add and remove labels.
    Label {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// Labels to add.
        add: Vec<MailboxId>,
        /// Labels to remove.
        remove: Vec<MailboxId>,
    },
    /// Create a label (a folder on providers without labels) in an account. The client picks the
    /// new `mailbox_id`, so it can use it in a following `label` op at once; repeating the op
    /// with the same mailbox id is harmless.
    CreateLabel {
        /// Id the new mailbox gets.
        mailbox_id: MailboxId,
        /// Account that gets the label.
        account_id: AccountId,
        /// Display name, 1 to 100 characters, without `/`, `\\` or control characters.
        name: String,
    },
    /// Mark threads read or unread.
    MarkRead {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// True for read, false for unread.
        read: bool,
    },
    /// Star or unstar threads.
    Star {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// True to star.
        starred: bool,
    },
    /// Move threads to another Smart Inbox category. With `apply_to_sender`, the sender of each
    /// thread's first message gets a rule (later mail follows it) and their recent threads move
    /// too.
    SetCategory {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// The new category.
        category: Category,
        /// Remember the choice for the sender.
        apply_to_sender: bool,
    },
    /// Pin or unpin threads.
    Pin {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// True to pin.
        pinned: bool,
    },
    /// Hide threads until a time.
    Snooze {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
        /// When the threads return to the inbox.
        until: Timestamp,
    },
    /// Bring snoozed threads back now.
    Unsnooze {
        /// Target threads.
        thread_ids: Vec<ThreadId>,
    },
    /// Create or update a draft.
    SaveDraft {
        /// The full draft.
        draft: Draft,
    },
    /// Delete a draft.
    DeleteDraft {
        /// Draft to delete.
        draft_id: DraftId,
    },
    /// Discard a draft message that the provider holds (one written in another mail app), by
    /// moving it to the trash. Only messages flagged as drafts are accepted.
    DiscardDraftMessage {
        /// Thread holding the draft message.
        thread_id: ThreadId,
        /// The draft message.
        message_id: MessageId,
    },
    /// Send a draft now, or at `send_at`.
    Send {
        /// Draft to send.
        draft_id: DraftId,
        /// Schedule for later; `null` sends after the undo window.
        send_at: Option<Timestamp>,
        /// Remind me when nobody answered after this many days.
        #[serde(default)]
        remind_after_days: Option<u32>,
    },
    /// Remind me when nobody has answered after `after_days`; `null` cancels the reminder.
    Remind {
        /// Threads (conversations whose newest message is yours).
        thread_ids: Vec<ThreadId>,
        /// Days to wait, 1 to 60.
        after_days: Option<u32>,
    },
    /// Cancel a pending or scheduled send (undo send).
    CancelSend {
        /// Draft whose send is cancelled.
        draft_id: DraftId,
    },
    /// Send future mail from an address to spam / the blocked list.
    BlockSender {
        /// Sender address.
        email: String,
    },
    /// Accept a sender in the Gatekeeper queue.
    AllowSender {
        /// Sender address.
        email: String,
    },
    /// Set (or, with empty text, remove) the private note of conversations: plain text up to
    /// 10,000 characters, local to Mael.
    SetNote {
        /// Conversation.
        thread_id: ThreadId,
        /// New note text.
        text: String,
    },
    /// Choose how conversations from this sender are bundled (or `auto`: forget the choice).
    SetBundle {
        /// Sender address.
        email: String,
        /// The decision.
        choice: BundleChoice,
    },
    /// Never show phishing warnings for this sender again; warnings already on its mail go away.
    TrustSender {
        /// Sender address.
        email: String,
    },
    /// Unsubscribe from a mailing list using its `List-Unsubscribe` header.
    Unsubscribe {
        /// Thread containing the list mail.
        thread_id: ThreadId,
        /// Also mark every thread from the same sender Done.
        #[serde(default)]
        mark_done: bool,
    },
    /// Change a synced setting.
    SetSetting {
        /// Setting key.
        key: String,
        /// New JSON value.
        #[ts(type = "unknown")]
        value: serde_json::Value,
    },
}

/// An [`Op`] with its idempotency key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpEnvelope {
    /// Client-generated key.
    pub id: OpId,
    /// The operation; its fields sit next to `id` in JSON.
    #[serde(flatten)]
    #[ts(flatten)]
    pub op: Op,
}

/// Body of `POST /api/v1/ops`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpsRequest {
    /// Operations in the order the user performed them.
    pub ops: Vec<OpEnvelope>,
}

/// What happened to one operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum OpOutcome {
    /// Applied on the server and at the provider.
    Applied,
    /// Accepted; the provider call is still in flight or scheduled.
    Pending,
    /// Rejected; the client rolls back its optimistic change.
    Failed {
        /// Human-readable reason.
        reason: String,
    },
}

/// Result of one operation, matched to the request by `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpResult {
    /// Key of the operation this answers.
    pub id: OpId,
    /// Outcome; its fields sit next to `id` in JSON.
    #[serde(flatten)]
    #[ts(flatten)]
    pub outcome: OpOutcome,
}

/// Body of the response to `POST /api/v1/ops`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpsResponse {
    /// One result per request operation, in order.
    pub results: Vec<OpResult>,
}
