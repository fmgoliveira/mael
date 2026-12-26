package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement

// Mirrors crates/mael-proto/src/{ids,mail}.rs. Wire names are snake_case; IDs are opaque strings;
// timestamps are Unix milliseconds. Compatibility is checked against the Rust fixtures by ProtoFixturesTest.

typealias AccountId = String
typealias IdentityId = String
typealias MailboxId = String
typealias ThreadId = String
typealias MessageId = String
typealias DraftId = String
typealias OpId = String

/** Unix time in milliseconds. */
typealias Timestamp = Long

@Serializable
enum class Provider {
    @SerialName("gmail") Gmail,
    @SerialName("graph") Graph,
    @SerialName("imap") Imap,
}

@Serializable
enum class AccountStatus {
    @SerialName("ok") Ok,
    @SerialName("syncing") Syncing,
    @SerialName("auth_error") AuthError,
    @SerialName("offline") Offline,
}

/** A connected mail account. [color] is the `account-N` token index (1–12). */
@Serializable
data class Account(
    val id: AccountId,
    val name: String,
    val email: String,
    val provider: Provider,
    val color: Int,
    val status: AccountStatus,
    @SerialName("status_detail") val statusDetail: String? = null,
    val position: Int,
)

@Serializable
enum class IdentityKind {
    @SerialName("primary") Primary,
    @SerialName("imported") Imported,
    @SerialName("manual") Manual,
}

/** An address an account can send from. */
@Serializable
data class Identity(
    val id: IdentityId,
    @SerialName("account_id") val accountId: AccountId,
    val name: String,
    val email: String,
    @SerialName("is_default") val isDefault: Boolean,
    val kind: IdentityKind = IdentityKind.Primary,
    @SerialName("signature_new") val signatureNew: String? = null,
    @SerialName("signature_reply") val signatureReply: String? = null,
    val hidden: Boolean = false,
)

@Serializable
enum class MailboxRole {
    @SerialName("inbox") Inbox,
    @SerialName("sent") Sent,
    @SerialName("drafts") Drafts,
    @SerialName("archive") Archive,
    @SerialName("trash") Trash,
    @SerialName("spam") Spam,
    @SerialName("snoozed") Snoozed,
    @SerialName("custom") Custom,
}

@Serializable
data class Mailbox(
    val id: MailboxId,
    @SerialName("account_id") val accountId: AccountId,
    val name: String,
    val role: MailboxRole,
    @SerialName("parent_id") val parentId: MailboxId? = null,
    @SerialName("unread_count") val unreadCount: Int,
    @SerialName("total_count") val totalCount: Int,
)

/** A bundle of repetitive automated mail the inbox collapses into one row (Notifications only). */
@Serializable
enum class Bundle(val title: String, val settingKey: String) {
    @SerialName("receipts") Receipts("Receipts", "bundles.receipts"),
    @SerialName("deliveries") Deliveries("Deliveries", "bundles.deliveries"),
    @SerialName("dev") Dev("Code & dev", "bundles.dev"),
}

/** What the user decided about one sender's bundling. */
@Serializable
enum class BundleChoice {
    @SerialName("auto") Auto,
    @SerialName("never") Never,
    @SerialName("receipts") Receipts,
    @SerialName("deliveries") Deliveries,
    @SerialName("dev") Dev,
}

/** Smart Inbox category. */
@Serializable
enum class Category {
    @SerialName("people") People,
    @SerialName("invitations") Invitations,
    @SerialName("notifications") Notifications,
    @SerialName("newsletters") Newsletters,
}

@Serializable
data class Address(val name: String? = null, val email: String) {
    /** Name when there is one, else the address. */
    val display: String get() = name?.takeIf { it.isNotBlank() } ?: email
}

@Serializable
enum class WakeReason {
    @SerialName("snooze") Snooze,
    @SerialName("reminder") Reminder,
}

/** One conversation as lists show it. */
@Serializable
data class ThreadSummary(
    val id: ThreadId,
    @SerialName("account_id") val accountId: AccountId,
    val subject: String,
    val participants: List<Address>,
    val snippet: String,
    @SerialName("last_date") val lastDate: Timestamp,
    val unread: Boolean,
    val pinned: Boolean,
    val category: Category,
    val labels: List<MailboxId>,
    @SerialName("has_attachments") val hasAttachments: Boolean,
    @SerialName("message_count") val messageCount: Int,
    @SerialName("sort_date") val sortDate: Timestamp = 0,
    @SerialName("snoozed_until") val snoozedUntil: Timestamp? = null,
    @SerialName("reminder_at") val reminderAt: Timestamp? = null,
    @SerialName("wake_reason") val wakeReason: WakeReason? = null,
    val screened: Boolean = false,
    val muted: Boolean = false,
    /** The newest fresh one-time code of the conversation. */
    val code: String? = null,
    /** Your private note on the conversation (never sent to anyone). */
    val note: String? = null,
    /** The bundle this conversation belongs to; two or more of one bundle show as one row. */
    val bundle: Bundle? = null,
)

@Serializable
data class MessageHeaders(
    @SerialName("message_id") val messageId: String? = null,
    val subject: String,
    val from: List<Address>,
    val to: List<Address>,
    val cc: List<Address>,
    val bcc: List<Address>,
    @SerialName("reply_to") val replyTo: List<Address>,
    val date: Timestamp,
    @SerialName("in_reply_to") val inReplyTo: String? = null,
    val references: List<String>,
)

@Serializable
data class MessageFlags(
    val seen: Boolean = false,
    val flagged: Boolean = false,
    val draft: Boolean = false,
    val answered: Boolean = false,
)

@Serializable
enum class TrackerKind {
    @SerialName("pixel") Pixel,
    @SerialName("beacon") Beacon,
    @SerialName("link") Link,
}

/** A known tracker found in a message body. Only the host is kept. */
@Serializable
data class TrackerHit(val host: String, val kind: TrackerKind)

@Serializable
enum class WarningKind {
    @SerialName("auth_failed") AuthFailed,
    @SerialName("reply_to_mismatch") ReplyToMismatch,
    @SerialName("lookalike_domain") LookalikeDomain,
    @SerialName("display_name_spoof") DisplayNameSpoof,
}

/** Why a message looks suspicious. Advice only. */
@Serializable
data class MessageWarning(val kind: WarningKind, val detail: String? = null)

@Serializable
data class Message(
    val id: MessageId,
    @SerialName("thread_id") val threadId: ThreadId,
    @SerialName("account_id") val accountId: AccountId,
    @SerialName("mailbox_ids") val mailboxIds: List<MailboxId>,
    val headers: MessageHeaders,
    val flags: MessageFlags,
    val snippet: String,
    @SerialName("has_attachments") val hasAttachments: Boolean,
    val size: Long,
    /** Null until the body has been analysed; empty when no known tracker was found. */
    val trackers: List<TrackerHit>? = null,
    /** Null until checked; empty when nothing looks wrong, the sender is trusted or it is yours. */
    val warnings: List<MessageWarning>? = null,
    /** One-time login code of a notification, for about 30 minutes after it arrived. */
    val code: String? = null,
)

@Serializable
data class DraftAttachment(
    val id: String,
    val filename: String,
    val mime: String,
    val size: Long,
    @SerialName("content_id") val contentId: String? = null,
)

@Serializable
data class Draft(
    val id: DraftId,
    @SerialName("identity_id") val identityId: IdentityId,
    @SerialName("in_reply_to") val inReplyTo: MessageId? = null,
    val to: List<Address>,
    val cc: List<Address>,
    val bcc: List<Address>,
    val subject: String,
    @SerialName("body_html") val bodyHtml: String,
    @SerialName("body_text") val bodyText: String,
    val attachments: List<DraftAttachment> = emptyList(),
)

/** A synced setting; [value] is any JSON. */
@Serializable
data class Setting(val key: String, val value: JsonElement)
