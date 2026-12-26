@file:OptIn(ExperimentalSerializationApi::class)

package app.mael.data.proto

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

// Mirrors crates/mael-proto/src/productivity.rs.

@Serializable
enum class SendState {
    @SerialName("queued") Queued,
    @SerialName("sending") Sending,
    @SerialName("failed") Failed,
}

/** Mail waiting to go out: inside the undo window or scheduled. */
@Serializable
data class ScheduledSend(
    val id: String,
    @SerialName("account_id") val accountId: AccountId,
    val draft: Draft,
    @SerialName("send_at") val sendAt: Timestamp,
    val scheduled: Boolean,
    val state: SendState,
    val error: String? = null,
    /** Scheduled with the mail provider itself: shown read-only. */
    val provider: Boolean = false,
)

@Serializable
@JsonClassDiscriminator("field")
sealed interface Condition {
    @Serializable @SerialName("from") data class From(val value: String) : Condition
    @Serializable @SerialName("to") data class To(val value: String) : Condition
    @Serializable @SerialName("subject_contains") data class SubjectContains(val value: String) : Condition
    @Serializable @SerialName("has_attachment") data class HasAttachment(val value: Boolean) : Condition
    @Serializable @SerialName("account") data class Account(@SerialName("account_id") val accountId: AccountId) : Condition
    @Serializable @SerialName("category") data class InCategory(val category: Category) : Condition
}

@Serializable
@JsonClassDiscriminator("action")
sealed interface Action {
    @Serializable @SerialName("label") data class Label(@SerialName("mailbox_id") val mailboxId: MailboxId) : Action
    @Serializable @SerialName("done") data object Done : Action
    @Serializable @SerialName("mark_read") data object MarkRead : Action
    @Serializable @SerialName("move") data class Move(@SerialName("mailbox_id") val mailboxId: MailboxId) : Action
    @Serializable @SerialName("set_category") data class SetCategory(val category: Category) : Action
    @Serializable @SerialName("trash") data object Trash : Action
    @Serializable @SerialName("mute") data object Mute : Action
}

@Serializable
data class Rule(
    val id: String,
    val name: String,
    val enabled: Boolean,
    @SerialName("match_any") val matchAny: Boolean = false,
    val conditions: List<Condition>,
    val actions: List<Action>,
    val position: Long,
    val origin: String? = null,
)
