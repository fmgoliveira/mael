//! `GET /status`: the server health page. Nothing here carries mail content, subjects,
//! correspondents' addresses, tokens or secrets.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{AccountId, AccountStatus, MailboxRole, Provider, Timestamp};

/// How worried the person should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AttentionLevel {
    /// Everything works.
    Ok,
    /// Something is degraded but mail still flows (throttling, a failing job, a failed push).
    Warn,
    /// Something needs action (an account must be reconnected, a mail could not be sent).
    Error,
}

/// One reason the status is not `ok`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttentionReason {
    /// Stable code: `auth_error`, `account_offline`, `quota`, `jobs_failing`, `outbox_failed`,
    /// `push_failing`.
    pub code: String,
    /// One sentence for the person.
    pub message: String,
    /// The account concerned, when there is one (clients link to Reconnect for `auth_error`).
    pub account_id: Option<AccountId>,
}

/// The summary clients use to show a dot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Attention {
    /// Worst level among the reasons.
    pub level: AttentionLevel,
    /// Why, worst first. Empty when `ok`.
    pub reasons: Vec<AttentionReason>,
}

/// Numbers about the server process and its storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ServerHealth {
    /// Server version.
    pub version: String,
    /// Seconds since the server started.
    #[ts(type = "number")]
    pub uptime_seconds: u64,
    /// Size of the database file in bytes.
    #[ts(type = "number")]
    pub db_bytes: u64,
    /// Size of the blob directory in bytes (refreshed at most every 10 minutes).
    #[ts(type = "number | null")]
    pub blob_bytes: Option<u64>,
    /// Size of the search index directory in bytes.
    #[ts(type = "number")]
    pub search_index_bytes: u64,
    /// Messages stored (not deleted).
    #[ts(type = "number")]
    pub message_count: u64,
    /// Host of `MAEL_PUBLIC_URL` (no scheme, port or path), when configured.
    pub public_host: Option<String>,
}

/// When one mailbox was last synced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MailboxSyncHealth {
    /// Display name of the mailbox.
    pub name: String,
    /// Its role.
    pub role: MailboxRole,
    /// End of the last successful sync pass, `None` before the first one.
    pub last_synced_at: Option<Timestamp>,
}

/// Progress of downloading message bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackfillState {
    /// Every body in the sync window is stored.
    Complete,
    /// Bodies are still downloading.
    Running,
    /// Waiting because the provider throttled the account recently.
    Paused,
}

/// A provider throttling or quota hit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncEventInfo {
    /// What happened (`rate_limited`).
    pub kind: String,
    /// The provider's error text, cut to 200 characters.
    pub detail: String,
    /// When.
    pub at: Timestamp,
}

/// Sync health of one account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AccountHealth {
    /// The account.
    pub id: AccountId,
    /// Its label.
    pub name: String,
    /// Its address.
    pub email: String,
    /// Provider family.
    pub provider: Provider,
    /// Current sync status.
    pub status: AccountStatus,
    /// The last provider error, when not `ok`.
    pub status_detail: Option<String>,
    /// Most recent successful sync of any mailbox.
    pub last_synced_at: Option<Timestamp>,
    /// Per mailbox.
    pub mailboxes: Vec<MailboxSyncHealth>,
    /// Messages known by header only, bodies still to download (inside the sync window).
    #[ts(type = "number")]
    pub bodies_missing: u64,
    /// Body download state.
    pub backfill: BackfillState,
    /// Throttling hits in the last 24 hours.
    #[ts(type = "number")]
    pub quota_events_24h: u64,
    /// The latest of those, newest first (at most 5).
    pub recent_quota_events: Vec<SyncEventInfo>,
}

/// Job counts for one kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobKindHealth {
    /// Job kind (`send`, `unsnooze`, `reminder`, …).
    pub kind: String,
    /// Waiting or running.
    #[ts(type = "number")]
    pub pending: u64,
    /// Waiting for a retry after an error.
    #[ts(type = "number")]
    pub retrying: u64,
    /// Failed for good.
    #[ts(type = "number")]
    pub failed: u64,
}

/// A job error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobFailure {
    /// Job kind.
    pub kind: String,
    /// Error text, cut to 200 characters.
    pub error: String,
    /// When it failed.
    pub at: Timestamp,
    /// Whether it will never run again.
    pub permanent: bool,
}

/// The background job queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobsHealth {
    /// Counts by kind (kinds with nothing to report are left out).
    pub by_kind: Vec<JobKindHealth>,
    /// Seconds the oldest overdue job has been waiting, 0 when none is overdue.
    #[ts(type = "number")]
    pub oldest_due_age_seconds: u64,
    /// Latest 10 failures, newest first.
    pub recent_failures: Vec<JobFailure>,
}

/// The send queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OutboxHealth {
    /// Inside the undo window or being sent.
    #[ts(type = "number")]
    pub pending: u64,
    /// Waiting for a time the person chose.
    #[ts(type = "number")]
    pub scheduled: u64,
    /// Could not be sent.
    #[ts(type = "number")]
    pub failed: u64,
}

/// Push to one device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushDeviceHealth {
    /// Device name.
    pub device: String,
    /// Device platform.
    pub platform: String,
    /// Last time a push was accepted by FCM.
    pub last_success_at: Option<Timestamp>,
    /// Last time delivery failed.
    pub last_failure_at: Option<Timestamp>,
    /// Why it failed.
    pub last_failure_reason: Option<String>,
}

/// Why pushes were not sent, in the last 24 hours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushSkipCount {
    /// The reason (for example `muted`, `quiet hours`).
    pub reason: String,
    /// How many mails.
    #[ts(type = "number")]
    pub count: u64,
}

/// Push notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushHealth {
    /// Whether `MAEL_FCM_CREDENTIALS` is set.
    pub fcm_configured: bool,
    /// Devices with a registered token.
    pub devices: Vec<PushDeviceHealth>,
    /// Skipped mails by reason, most frequent first.
    pub skipped_24h: Vec<PushSkipCount>,
}

/// `GET /status` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StatusResponse {
    /// The summary for the dot.
    pub attention: Attention,
    /// Server process and storage.
    pub server: ServerHealth,
    /// Every account.
    pub accounts: Vec<AccountHealth>,
    /// Background jobs.
    pub jobs: JobsHealth,
    /// Send queue.
    pub outbox: OutboxHealth,
    /// Push notifications.
    pub push: PushHealth,
}
