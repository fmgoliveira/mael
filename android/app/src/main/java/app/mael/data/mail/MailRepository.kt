package app.mael.data.mail

import app.mael.data.net.ApiClient
import app.mael.data.proto.Account
import app.mael.data.proto.Identity
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.Op
import app.mael.data.proto.Signature
import app.mael.data.proto.ThreadDetail
import app.mael.data.proto.ThreadSummary
import app.mael.data.sync.OpQueue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map

/** What screens read and do: cached mail with pending ops overlaid, and actions that go through the queue. */
class MailRepository(
    private val cache: MailCache,
    private val api: ApiClient,
    private val queue: OpQueue,
) {
    val accounts: Flow<List<Account>> = cache.accounts()
    val identities: Flow<List<Identity>> = cache.identities()
    val signatures: Flow<List<Signature>> = cache.signatures()

    /** Mailbox lookup, rebuilt when mailboxes change. */
    val mailboxIndex: Flow<MailboxIndex> = cache.mailboxes().map(::MailboxIndex)

    /** Pending ops, oldest first. */
    val pending: Flow<List<Op>> = cache.ops().map { list -> list.map { it.op } }.distinctUntilChanged()

    /** Threads of [view], newest first, with pending ops applied. */
    fun view(view: ViewId): Flow<List<ThreadSummary>> =
        combine(cache.threads(), mailboxIndex, pending) { threads, mb, ops -> viewThreads(threads, ops, mb, view) }
            .flowOn(Dispatchers.Default)

    /** One thread with pending ops applied, or null when it is not cached. */
    fun thread(id: String): Flow<ThreadSummary?> =
        combine(cache.threads(), mailboxIndex, pending) { threads, mb, ops ->
            threads.firstOrNull { it.id == id }?.let { applyPending(it, ops, mb) }
        }.flowOn(Dispatchers.Default)

    fun messages(threadId: String): Flow<List<Message>> = cache.messages(threadId)

    /** Refreshes a thread and its message headers from the server. */
    suspend fun refreshThread(id: String) {
        val detail = api.get("threads/$id", ThreadDetail.serializer())
        cache.putThreadDetail(detail.thread, detail.messages)
    }

    /** A message body: from the cache, else fetched and cached for offline reading. */
    suspend fun body(messageId: String): MessageBody {
        cache.body(messageId)?.let { return it }
        val body = api.get("messages/$messageId/body", MessageBody.serializer())
        cache.putBody(body)
        return body
    }

    /** Applies [op] at once (overlay) and queues it for the server. Returns the queue id (for undo). */
    suspend fun perform(op: Op): String = queue.enqueue(op).id

    /** Undoes an op that has not been sent yet. */
    suspend fun cancel(queueId: String): Boolean = queue.cancel(queueId)
}
