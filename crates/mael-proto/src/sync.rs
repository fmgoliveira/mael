use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    Account, AccountId, AccountStatus, Identity, IdentityId, Mailbox, MailboxId, Message,
    MessageId, Rule, ScheduledSend, Setting, Signature, State, Template, ThreadId, ThreadSummary,
    View,
};

/// Rows created or changed since the client's `since` state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Upserts {
    /// Changed accounts.
    pub accounts: Vec<Account>,
    /// Changed identities.
    pub identities: Vec<Identity>,
    /// Changed mailboxes.
    pub mailboxes: Vec<Mailbox>,
    /// Changed thread summaries.
    pub threads: Vec<ThreadSummary>,
    /// Changed messages.
    pub messages: Vec<Message>,
    /// Changed synced settings.
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Changed signatures.
    #[serde(default)]
    pub signatures: Vec<Signature>,
    /// Changed templates.
    #[serde(default)]
    pub templates: Vec<Template>,
    /// Changed custom views.
    #[serde(default)]
    pub views: Vec<View>,
    /// Changed queued mail (scheduled sends and mail inside the undo window).
    #[serde(default)]
    pub outbox: Vec<ScheduledSend>,
    /// Changed rules.
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// Identifiers deleted since the client's `since` state (tombstones).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Deletes {
    /// Deleted accounts.
    pub accounts: Vec<AccountId>,
    /// Deleted identities.
    pub identities: Vec<IdentityId>,
    /// Deleted mailboxes.
    pub mailboxes: Vec<MailboxId>,
    /// Deleted threads.
    pub threads: Vec<ThreadId>,
    /// Deleted messages.
    pub messages: Vec<MessageId>,
    /// Deleted signatures.
    #[serde(default)]
    pub signatures: Vec<String>,
    /// Deleted templates.
    #[serde(default)]
    pub templates: Vec<String>,
    /// Deleted views.
    #[serde(default)]
    pub views: Vec<String>,
    /// Queue entries that were sent or cancelled.
    #[serde(default)]
    pub outbox: Vec<String>,
    /// Deleted rules.
    #[serde(default)]
    pub rules: Vec<String>,
}

/// Response of `GET /api/v1/changes?since=<state>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChangesResponse {
    /// State the client holds after applying this page. Pass it as `since` next time.
    pub state: State,
    /// True when more pages follow; the client keeps asking with the new `state`.
    pub has_more: bool,
    /// Created or changed rows.
    pub upserts: Upserts,
    /// Deleted rows.
    pub deletes: Deletes,
}

/// Message pushed on `WS /api/v1/events`. It never carries mail data, only "go fetch".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "t", rename_all = "snake_case")]
#[ts(export)]
pub enum ServerEvent {
    /// The server reached a new state; call `/changes`.
    State {
        /// New state.
        state: State,
    },
    /// An account's sync status changed.
    AccountStatus {
        /// The account.
        account_id: AccountId,
        /// Its new status.
        status: AccountStatus,
    },
}
