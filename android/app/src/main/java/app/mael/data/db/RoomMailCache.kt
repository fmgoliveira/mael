package app.mael.data.db

import androidx.room.withTransaction
import androidx.sqlite.db.SimpleSQLiteQuery
import app.mael.data.mail.ThreadFilter
import app.mael.data.mail.MailCache
import app.mael.data.mail.QueuedOp
import app.mael.data.net.MaelJson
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
import kotlinx.coroutines.flow.map
import kotlinx.serialization.KSerializer

/** [MailCache] on Room. */
class RoomMailCache(private val db: MaelDatabase, private val maxBodies: Int = 500) : MailCache {
    private val dao = db.mail()

    override suspend fun state(): Long = dao.meta(STATE)?.toLongOrNull() ?: 0

    override suspend fun applyChanges(page: ChangesResponse) = db.withTransaction {
        val u = page.upserts
        val d = page.deletes
        if (u.threads.isNotEmpty()) dao.putThreads(u.threads.map(::threadRow))
        if (u.messages.isNotEmpty()) dao.putMessages(u.messages.map(::messageRow))
        putRecords(ACCOUNT, u.accounts, Account.serializer()) { it.id }
        putRecords(IDENTITY, u.identities, Identity.serializer()) { it.id }
        putRecords(MAILBOX, u.mailboxes, Mailbox.serializer()) { it.id }
        putRecords(SETTING, u.settings, Setting.serializer()) { it.key }
        putRecords(SIGNATURE, u.signatures, Signature.serializer()) { it.id }
        if (d.threads.isNotEmpty()) {
            dao.deleteThreads(d.threads)
            dao.deleteMessagesOfThreads(d.threads)
        }
        if (d.messages.isNotEmpty()) dao.deleteMessages(d.messages)
        if (d.accounts.isNotEmpty()) dao.deleteRecords(ACCOUNT, d.accounts)
        if (d.identities.isNotEmpty()) dao.deleteRecords(IDENTITY, d.identities)
        if (d.mailboxes.isNotEmpty()) dao.deleteRecords(MAILBOX, d.mailboxes)
        if (d.signatures.isNotEmpty()) dao.deleteRecords(SIGNATURE, d.signatures)
        dao.putMeta(MetaRow(STATE, page.state.toString()))
    }

    override suspend fun resetSynced() = db.withTransaction {
        dao.clearThreads()
        dao.clearMessages()
        dao.clearRecords()
        dao.clearBodies()
        dao.deleteMeta(STATE)
    }

    override suspend fun clearAll() = db.withTransaction {
        dao.clearThreads()
        dao.clearMessages()
        dao.clearRecords()
        dao.clearBodies()
        dao.clearOps()
        dao.clearMeta()
    }

    override suspend fun meta(key: String): String? = dao.meta("local:$key")
    override suspend fun putMeta(key: String, value: String) = dao.putMeta(MetaRow("local:$key", value))

    override fun accounts(): Flow<List<Account>> = records(ACCOUNT, Account.serializer()).map { list -> list.sortedBy { it.position } }
    override fun identities(): Flow<List<Identity>> = records(IDENTITY, Identity.serializer())
    override fun mailboxes(): Flow<List<Mailbox>> = records(MAILBOX, Mailbox.serializer())
    override fun signatures(): Flow<List<Signature>> = records(SIGNATURE, Signature.serializer())
    override fun settings(): Flow<List<Setting>> = records(SETTING, Setting.serializer())

    override fun threads(): Flow<List<ThreadSummary>> =
        dao.threads().map { rows -> rows.map { MaelJson.decodeFromString(ThreadSummary.serializer(), it.json) } }

    override fun threads(filter: ThreadFilter): Flow<List<ThreadSummary>> {
        val where = mutableListOf<String>()
        val args = mutableListOf<Any>()
        filter.screened?.let { where += "screened = ?"; args += if (it) 1 else 0 }
        filter.pinned?.let { where += "pinned = ?"; args += if (it) 1 else 0 }
        filter.snoozed?.let { where += "snoozed = ?"; args += if (it) 1 else 0 }
        filter.category?.let { where += "category = ?"; args += it }
        filter.inAny?.let { ids ->
            val any = ids.map { "labels LIKE ? ESCAPE '\\'" } + if (filter.orReminder) listOf("reminder_wake = 1") else emptyList()
            ids.forEach { args += "%|" + it.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_") + "|%" }
            where += if (any.isEmpty()) "0" else any.joinToString(" OR ", "(", ")")
        }
        val sql = "SELECT * FROM threads" + (if (where.isEmpty()) "" else " WHERE " + where.joinToString(" AND ")) +
            " ORDER BY sort_key DESC, id DESC"
        return dao.threads(SimpleSQLiteQuery(sql, args.toTypedArray())).map { rows -> rows.map(::decode) }
    }

    override fun threadFlow(id: String): Flow<ThreadSummary?> = dao.threadFlow(id).map { it?.let(::decode) }

    override suspend fun threadsById(ids: Collection<String>): List<ThreadSummary> =
        ids.toList().chunked(500).flatMap { dao.threadsById(it).map(::decode) }

    private fun decode(r: ThreadRow) = MaelJson.decodeFromString(ThreadSummary.serializer(), r.json)

    override fun messages(threadId: String): Flow<List<Message>> =
        dao.messages(threadId).map { rows -> rows.map { MaelJson.decodeFromString(Message.serializer(), it.json) } }

    override suspend fun thread(id: String): ThreadSummary? =
        dao.thread(id)?.let { MaelJson.decodeFromString(ThreadSummary.serializer(), it.json) }

    override suspend fun putThreadDetail(thread: ThreadSummary, messages: List<Message>) = db.withTransaction {
        dao.putThreads(listOf(threadRow(thread)))
        dao.putMessages(messages.map(::messageRow))
    }

    override suspend fun body(messageId: String): MessageBody? =
        dao.body(messageId)?.let { MaelJson.decodeFromString(MessageBody.serializer(), it.json) }

    override suspend fun putBody(body: MessageBody) {
        dao.putBody(BodyRow(body.messageId, System.currentTimeMillis(), MaelJson.encodeToString(MessageBody.serializer(), body)))
        dao.trimBodies(maxBodies)
    }

    override fun ops(): Flow<List<QueuedOp>> = dao.ops().map { rows -> rows.map(::queued) }
    override suspend fun listOps(): List<QueuedOp> = dao.listOps().map(::queued)
    override suspend fun putOp(op: QueuedOp) =
        dao.putOp(OpRow(op.id, op.createdAt, MaelJson.encodeToString(Op.serializer(), op.op), op.attempts, op.sent))

    override suspend fun deleteOps(ids: Collection<String>) {
        if (ids.isNotEmpty()) dao.deleteOps(ids.toList())
    }

    private fun queued(r: OpRow) = QueuedOp(r.id, MaelJson.decodeFromString(Op.serializer(), r.json), r.createdAt, r.attempts, r.sent)

    private fun messageRow(m: Message) =
        MessageRow(m.id, m.threadId, m.headers.date, MaelJson.encodeToString(Message.serializer(), m))

    private suspend fun <T> putRecords(kind: String, items: List<T>, s: KSerializer<T>, id: (T) -> String) {
        if (items.isNotEmpty()) dao.putRecords(items.map { RecordRow(kind, id(it), MaelJson.encodeToString(s, it)) })
    }

    private fun <T> records(kind: String, s: KSerializer<T>): Flow<List<T>> =
        dao.records(kind).map { rows -> rows.map { MaelJson.decodeFromString(s, it.json) } }

    private companion object {
        const val STATE = "state"
        const val ACCOUNT = "account"
        const val IDENTITY = "identity"
        const val MAILBOX = "mailbox"
        const val SETTING = "setting"
        const val SIGNATURE = "signature"
    }
}
