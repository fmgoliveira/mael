@file:OptIn(ExperimentalSerializationApi::class)

package app.mael.data.proto

import app.mael.data.net.MaelJson
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

// Mirrors crates/mael-proto/src/ops.rs.

/** One idempotent mutation, applied optimistically on the device first. */
@Serializable
@JsonClassDiscriminator("op")
sealed interface Op {
    @Serializable @SerialName("archive")
    data class Archive(@SerialName("thread_ids") val threadIds: List<ThreadId>) : Op

    @Serializable @SerialName("undone")
    data class Undone(@SerialName("thread_ids") val threadIds: List<ThreadId>) : Op

    @Serializable @SerialName("trash")
    data class Trash(@SerialName("thread_ids") val threadIds: List<ThreadId>) : Op

    @Serializable @SerialName("spam")
    data class Spam(@SerialName("thread_ids") val threadIds: List<ThreadId>) : Op

    @Serializable @SerialName("move")
    data class Move(
        @SerialName("thread_ids") val threadIds: List<ThreadId>,
        @SerialName("mailbox_id") val mailboxId: MailboxId,
    ) : Op

    @Serializable @SerialName("label")
    data class Label(
        @SerialName("thread_ids") val threadIds: List<ThreadId>,
        val add: List<MailboxId>,
        val remove: List<MailboxId>,
    ) : Op

    /** A new label (a folder on IMAP and Outlook) with a client-chosen [mailboxId]; a later op in the batch can use it. */
    @Serializable @SerialName("create_label")
    data class CreateLabel(
        @SerialName("mailbox_id") val mailboxId: MailboxId,
        @SerialName("account_id") val accountId: AccountId,
        val name: String,
    ) : Op

    @Serializable @SerialName("mark_read")
    data class MarkRead(@SerialName("thread_ids") val threadIds: List<ThreadId>, val read: Boolean) : Op

    @Serializable @SerialName("star")
    data class Star(@SerialName("thread_ids") val threadIds: List<ThreadId>, val starred: Boolean) : Op

    @Serializable @SerialName("set_category")
    data class SetCategory(
        @SerialName("thread_ids") val threadIds: List<ThreadId>,
        val category: Category,
        @SerialName("apply_to_sender") val applyToSender: Boolean,
    ) : Op

    @Serializable @SerialName("pin")
    data class Pin(@SerialName("thread_ids") val threadIds: List<ThreadId>, val pinned: Boolean) : Op

    @Serializable @SerialName("snooze")
    data class Snooze(@SerialName("thread_ids") val threadIds: List<ThreadId>, val until: Timestamp) : Op

    @Serializable @SerialName("unsnooze")
    data class Unsnooze(@SerialName("thread_ids") val threadIds: List<ThreadId>) : Op

    @Serializable @SerialName("save_draft")
    data class SaveDraft(val draft: Draft) : Op

    @Serializable @SerialName("delete_draft")
    data class DeleteDraft(@SerialName("draft_id") val draftId: DraftId) : Op

    /** Discards a draft message the provider holds (written in another mail app): it moves to the trash. */
    @Serializable @SerialName("discard_draft_message")
    data class DiscardDraftMessage(
        @SerialName("thread_id") val threadId: ThreadId,
        @SerialName("message_id") val messageId: MessageId,
    ) : Op

    @Serializable @SerialName("send")
    data class Send(
        @SerialName("draft_id") val draftId: DraftId,
        @SerialName("send_at") val sendAt: Timestamp? = null,
        @SerialName("remind_after_days") val remindAfterDays: Int? = null,
    ) : Op

    @Serializable @SerialName("remind")
    data class Remind(
        @SerialName("thread_ids") val threadIds: List<ThreadId>,
        @SerialName("after_days") val afterDays: Int? = null,
    ) : Op

    /** A private note on a conversation (empty text removes it). Never leaves the server. */
    @Serializable @SerialName("set_note")
    data class SetNote(
        @SerialName("thread_id") val threadId: ThreadId,
        val text: String,
    ) : Op

    /** Choose how conversations from a sender are bundled (`Auto` forgets the choice). */
    @Serializable @SerialName("set_bundle")
    data class SetBundle(val email: String, val choice: BundleChoice) : Op

    @Serializable @SerialName("cancel_send")
    data class CancelSend(@SerialName("draft_id") val draftId: DraftId) : Op

    @Serializable @SerialName("block_sender")
    data class BlockSender(val email: String) : Op

    @Serializable @SerialName("allow_sender")
    data class AllowSender(val email: String) : Op

    @Serializable @SerialName("trust_sender")
    data class TrustSender(val email: String) : Op

    @Serializable @SerialName("unsubscribe")
    data class Unsubscribe(
        @SerialName("thread_id") val threadId: ThreadId,
        @SerialName("mark_done") val markDone: Boolean = false,
    ) : Op

    @Serializable @SerialName("set_setting")
    data class SetSetting(val key: String, val value: JsonElement) : Op
}

/** An [Op] with its idempotency key; on the wire the op's fields sit next to `id`. */
@Serializable(with = OpEnvelopeSerializer::class)
data class OpEnvelope(val id: OpId, val op: Op)

@Serializable
data class OpsRequest(val ops: List<OpEnvelope>)

/** What happened to one operation. */
@Serializable
@JsonClassDiscriminator("status")
sealed interface OpOutcome {
    @Serializable @SerialName("applied") data object Applied : OpOutcome
    @Serializable @SerialName("pending") data object Pending : OpOutcome
    @Serializable @SerialName("failed") data class Failed(val reason: String) : OpOutcome
}

/** Result of one operation; the outcome's fields sit next to `id`. */
@Serializable(with = OpResultSerializer::class)
data class OpResult(val id: OpId, val outcome: OpOutcome)

@Serializable
data class OpsResponse(val results: List<OpResult>)

/** Serializes `{id, ...inner}` where `inner` is a tagged object (serde `#[serde(flatten)]`). */
internal abstract class FlatIdSerializer<T, I>(name: String, private val inner: KSerializer<I>) : KSerializer<T> {
    override val descriptor: SerialDescriptor = JsonObject.serializer().descriptor.let {
        kotlinx.serialization.descriptors.SerialDescriptor(name, it)
    }

    abstract fun idOf(value: T): String
    abstract fun innerOf(value: T): I
    abstract fun build(id: String, inner: I): T

    override fun serialize(encoder: Encoder, value: T) {
        val json = (encoder as? JsonEncoder)?.json ?: MaelJson
        val fields = json.encodeToJsonElement(inner, innerOf(value)).jsonObject
        val obj = JsonObject(linkedMapOf<String, JsonElement>("id" to JsonPrimitive(idOf(value))) + fields)
        encoder.encodeSerializableValue(JsonObject.serializer(), obj)
    }

    override fun deserialize(decoder: Decoder): T {
        val jsonDecoder = decoder as JsonDecoder
        val obj = jsonDecoder.decodeJsonElement().jsonObject
        val id = obj.getValue("id").jsonPrimitive.content
        return build(id, jsonDecoder.json.decodeFromJsonElement(inner, JsonObject(obj - "id")))
    }
}

internal object OpEnvelopeSerializer : FlatIdSerializer<OpEnvelope, Op>("app.mael.OpEnvelope", Op.serializer()) {
    override fun idOf(value: OpEnvelope) = value.id
    override fun innerOf(value: OpEnvelope) = value.op
    override fun build(id: String, inner: Op) = OpEnvelope(id, inner)
}

internal object OpResultSerializer : FlatIdSerializer<OpResult, OpOutcome>("app.mael.OpResult", OpOutcome.serializer()) {
    override fun idOf(value: OpResult) = value.id
    override fun innerOf(value: OpResult) = value.outcome
    override fun build(id: String, inner: OpOutcome) = OpResult(id, inner)
}

/** The threads an op touches, for optimistic local application. */
val Op.threadIds: List<ThreadId>
    get() = when (this) {
        is Op.Archive -> threadIds
        is Op.Undone -> threadIds
        is Op.Trash -> threadIds
        is Op.Spam -> threadIds
        is Op.Move -> threadIds
        is Op.Label -> threadIds
        is Op.MarkRead -> threadIds
        is Op.Star -> threadIds
        is Op.SetCategory -> threadIds
        is Op.Pin -> threadIds
        is Op.Snooze -> threadIds
        is Op.Unsnooze -> threadIds
        is Op.Remind -> threadIds
        is Op.Unsubscribe -> listOf(threadId)
        is Op.SetNote -> listOf(threadId)
        is Op.CreateLabel, is Op.SaveDraft, is Op.DeleteDraft, is Op.DiscardDraftMessage, is Op.Send, is Op.CancelSend,
        is Op.BlockSender, is Op.AllowSender, is Op.TrustSender, is Op.SetBundle, is Op.SetSetting -> emptyList()
    }
