package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Mirrors crates/mael-proto/src/health.rs (`GET /status`).

@Serializable
enum class AttentionLevel {
    @SerialName("ok") Ok,
    @SerialName("warn") Warn,
    @SerialName("error") Error,
}

@Serializable
data class AttentionReason(
    val code: String,
    val message: String,
    @SerialName("account_id") val accountId: AccountId? = null,
)

@Serializable
data class Attention(val level: AttentionLevel, val reasons: List<AttentionReason> = emptyList())

@Serializable
data class ServerHealth(
    val version: String,
    @SerialName("uptime_seconds") val uptimeSeconds: Long,
    @SerialName("db_bytes") val dbBytes: Long,
    @SerialName("blob_bytes") val blobBytes: Long? = null,
    @SerialName("search_index_bytes") val searchIndexBytes: Long,
    @SerialName("message_count") val messageCount: Long,
    @SerialName("public_host") val publicHost: String? = null,
)

@Serializable
data class MailboxSyncHealth(
    val name: String,
    val role: MailboxRole,
    @SerialName("last_synced_at") val lastSyncedAt: Timestamp? = null,
)

@Serializable
enum class BackfillState {
    @SerialName("complete") Complete,
    @SerialName("running") Running,
    @SerialName("paused") Paused,
}

@Serializable
data class SyncEventInfo(val kind: String, val detail: String, val at: Timestamp)

@Serializable
data class AccountHealth(
    val id: AccountId,
    val name: String,
    val email: String,
    val provider: Provider,
    val status: AccountStatus,
    @SerialName("status_detail") val statusDetail: String? = null,
    @SerialName("last_synced_at") val lastSyncedAt: Timestamp? = null,
    val mailboxes: List<MailboxSyncHealth> = emptyList(),
    @SerialName("bodies_missing") val bodiesMissing: Long,
    val backfill: BackfillState,
    @SerialName("quota_events_24h") val quotaEvents24h: Long,
    @SerialName("recent_quota_events") val recentQuotaEvents: List<SyncEventInfo> = emptyList(),
)

@Serializable
data class JobKindHealth(val kind: String, val pending: Long, val retrying: Long, val failed: Long)

@Serializable
data class JobFailure(val kind: String, val error: String, val at: Timestamp, val permanent: Boolean)

@Serializable
data class JobsHealth(
    @SerialName("by_kind") val byKind: List<JobKindHealth> = emptyList(),
    @SerialName("oldest_due_age_seconds") val oldestDueAgeSeconds: Long,
    @SerialName("recent_failures") val recentFailures: List<JobFailure> = emptyList(),
)

@Serializable
data class OutboxHealth(val pending: Long, val scheduled: Long, val failed: Long)

@Serializable
data class PushDeviceHealth(
    val device: String,
    val platform: String,
    @SerialName("last_success_at") val lastSuccessAt: Timestamp? = null,
    @SerialName("last_failure_at") val lastFailureAt: Timestamp? = null,
    @SerialName("last_failure_reason") val lastFailureReason: String? = null,
)

@Serializable
data class PushSkipCount(val reason: String, val count: Long)

@Serializable
data class PushHealth(
    @SerialName("fcm_configured") val fcmConfigured: Boolean,
    val devices: List<PushDeviceHealth> = emptyList(),
    @SerialName("skipped_24h") val skipped24h: List<PushSkipCount> = emptyList(),
)

@Serializable
data class StatusResponse(
    val attention: Attention,
    val server: ServerHealth,
    val accounts: List<AccountHealth> = emptyList(),
    val jobs: JobsHealth,
    val outbox: OutboxHealth,
    val push: PushHealth,
)
