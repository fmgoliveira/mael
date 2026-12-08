package app.mael.data.mail

import app.mael.data.proto.Account
import app.mael.data.proto.ChangesResponse
import app.mael.data.proto.Identity
import app.mael.data.proto.Mailbox
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.Setting
import app.mael.data.proto.Signature
import app.mael.data.proto.ThreadSummary
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map

/** [MailCache] in memory with the same semantics as the Room one, for JVM tests. */
class InMemoryMailCache : MailCache {
    private data class Data(
        val state: Long = 0,
        val threads: Map<String, ThreadSummary> = emptyMap(),
        val messages: Map<String, Message> = emptyMap(),
        val accounts: Map<String, Account> = emptyMap(),
        val identities: Map<String, Identity> = emptyMap(),
        val mailboxes: Map<String, Mailbox> = emptyMap(),
        val settings: Map<String, Setting> = emptyMap(),
        val signatures: Map<String, Signature> = emptyMap(),
        val bodies: Map<String, MessageBody> = emptyMap(),
        val ops: Map<String, QueuedOp> = emptyMap(),
        val meta: Map<String, String> = emptyMap(),
    )

    private val data = MutableStateFlow(Data())

    override suspend fun state() = data.value.state

    override suspend fun applyChanges(page: ChangesResponse) {
        val u = page.upserts
        val d = page.deletes
        data.value = data.value.let { s ->
            s.copy(
                state = page.state,
                threads = s.threads + u.threads.associateBy { it.id } - d.threads.toSet(),
                messages = (s.messages + u.messages.associateBy { it.id } - d.messages.toSet())
                    .filterValues { it.threadId !in d.threads },
                accounts = s.accounts + u.accounts.associateBy { it.id } - d.accounts.toSet(),
                identities = s.identities + u.identities.associateBy { it.id } - d.identities.toSet(),
                mailboxes = s.mailboxes + u.mailboxes.associateBy { it.id } - d.mailboxes.toSet(),
                settings = s.settings + u.settings.associateBy { it.key },
                signatures = s.signatures + u.signatures.associateBy { it.id } - d.signatures.toSet(),
            )
        }
    }

    override suspend fun resetSynced() {
        data.value = Data(ops = data.value.ops, meta = data.value.meta)
    }

    override suspend fun clearAll() {
        data.value = Data()
    }

    override suspend fun meta(key: String) = data.value.meta[key]
    override suspend fun putMeta(key: String, value: String) {
        data.value = data.value.copy(meta = data.value.meta + (key to value))
    }

    override fun accounts(): Flow<List<Account>> = data.map { s -> s.accounts.values.sortedBy { it.position } }
    override fun identities(): Flow<List<Identity>> = data.map { it.identities.values.toList() }
    override fun mailboxes(): Flow<List<Mailbox>> = data.map { it.mailboxes.values.toList() }
    override fun threads(): Flow<List<ThreadSummary>> = data.map { it.threads.values.sortedWith(ThreadOrder) }
    override fun threads(filter: ThreadFilter): Flow<List<ThreadSummary>> =
        data.map { it.threads.values.filter(filter::accepts).sortedWith(ThreadOrder) }
    override fun threadFlow(id: String): Flow<ThreadSummary?> = data.map { it.threads[id] }
    override suspend fun threadsById(ids: Collection<String>) = ids.mapNotNull { data.value.threads[it] }
    override fun signatures(): Flow<List<Signature>> = data.map { it.signatures.values.toList() }
    override fun settings(): Flow<List<Setting>> = data.map { it.settings.values.toList() }
    override fun messages(threadId: String): Flow<List<Message>> =
        data.map { s -> s.messages.values.filter { it.threadId == threadId }.sortedBy { it.headers.date } }

    override suspend fun thread(id: String) = data.value.threads[id]
    override suspend fun putThreadDetail(thread: ThreadSummary, messages: List<Message>) {
        data.value = data.value.let { it.copy(threads = it.threads + (thread.id to thread), messages = it.messages + messages.associateBy { m -> m.id }) }
    }

    override suspend fun body(messageId: String) = data.value.bodies[messageId]
    override suspend fun putBody(body: MessageBody) {
        data.value = data.value.let { it.copy(bodies = it.bodies + (body.messageId to body)) }
    }

    override fun ops(): Flow<List<QueuedOp>> = data.map { s -> s.ops.values.sortedBy { it.createdAt } }
    override suspend fun listOps() = data.value.ops.values.sortedBy { it.createdAt }
    override suspend fun putOp(op: QueuedOp) {
        data.value = data.value.let { it.copy(ops = it.ops + (op.id to op)) }
    }

    override suspend fun deleteOps(ids: Collection<String>) {
        data.value = data.value.let { it.copy(ops = it.ops - ids.toSet()) }
    }
}
