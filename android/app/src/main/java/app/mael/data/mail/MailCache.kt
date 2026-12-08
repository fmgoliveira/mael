package app.mael.data.mail

import app.mael.data.proto.Account
import app.mael.data.proto.ChangesResponse
import app.mael.data.proto.Identity
import app.mael.data.proto.Mailbox
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.Op
import app.mael.data.proto.Setting
import app.mael.data.proto.Signature
import app.mael.data.proto.ThreadSummary
import kotlinx.coroutines.flow.Flow

/** An op waiting to be sent, persisted so it survives restarts and offline periods. */
data class QueuedOp(
    /** Idempotency key sent to the server. */
    val id: String,
    val op: Op,
    /** Unix ms when the user did it; also the queue order. */
    val createdAt: Long,
    /** Failed delivery attempts. */
    val attempts: Int = 0,
    /** The server accepted it but the changes feed has not caught up yet. */
    val sent: Boolean = false,
)

/** The device's copy of the mail state (Room in the app, in memory in tests). */
interface MailCache {
    /** The sync state reached, 0 before the first sync. */
    suspend fun state(): Long

    /** Applies one `/changes` page and its new state atomically. */
    suspend fun applyChanges(page: ChangesResponse)

    /** Forgets synced data and the state, keeping queued ops (after `410 resync_required`). */
    suspend fun resetSynced()

    /** Forgets everything (sign-out). */
    suspend fun clearAll()

    /** Small local values (which device the cache belongs to, last sync time). */
    suspend fun meta(key: String): String?
    suspend fun putMeta(key: String, value: String)

    fun accounts(): Flow<List<Account>>
    fun identities(): Flow<List<Identity>>
    fun mailboxes(): Flow<List<Mailbox>>
    fun threads(): Flow<List<ThreadSummary>>

    /** The threads that pass [filter], decoded; unlike [threads] it never reads the rest. */
    fun threads(filter: ThreadFilter): Flow<List<ThreadSummary>>

    /** One thread, re-emitted when it changes. */
    fun threadFlow(id: String): Flow<ThreadSummary?>

    /** The cached threads among [ids]. */
    suspend fun threadsById(ids: Collection<String>): List<ThreadSummary>
    fun signatures(): Flow<List<Signature>>
    fun settings(): Flow<List<Setting>>
    fun messages(threadId: String): Flow<List<Message>>

    suspend fun thread(id: String): ThreadSummary?
    suspend fun putThreadDetail(thread: ThreadSummary, messages: List<Message>)

    suspend fun body(messageId: String): MessageBody?
    suspend fun putBody(body: MessageBody)

    fun ops(): Flow<List<QueuedOp>>
    suspend fun listOps(): List<QueuedOp>
    suspend fun putOp(op: QueuedOp)
    suspend fun deleteOps(ids: Collection<String>)
}
