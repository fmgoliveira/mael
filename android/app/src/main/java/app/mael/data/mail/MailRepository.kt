package app.mael.data.mail

import app.mael.data.net.ApiClient
import app.mael.data.proto.Account
import app.mael.data.proto.ContactSuggestion
import app.mael.data.proto.ContactSuggestions
import app.mael.data.proto.RemoteSearchRequest
import app.mael.data.proto.RemoteSearchResponse
import app.mael.data.proto.ScheduledSend
import app.mael.data.proto.ThreadPage
import app.mael.data.proto.View
import kotlinx.serialization.builtins.ListSerializer
import app.mael.data.proto.Identity
import app.mael.data.proto.Mailbox
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.Op
import app.mael.data.proto.RsvpRequest
import app.mael.data.proto.RsvpResponse
import app.mael.data.proto.Setting
import app.mael.data.proto.Signature
import app.mael.data.proto.ThreadDetail
import app.mael.data.proto.ThreadSummary
import app.mael.data.settings.SyncedSettings
import app.mael.data.sync.OpQueue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.shareIn
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonElement

/** What screens read and do: cached mail with pending ops overlaid, and actions that go through the queue. */
class MailRepository(
    private val cache: MailCache,
    private val api: ApiClient,
    private val queue: OpQueue,
    /** When given, the decoded thread list is shared by every view instead of being read once per view. */
    scope: CoroutineScope? = null,
) {
    /**
     * Every cached thread, decoded once and shared: the inbox, its drawer counts and the composer's
     * address book all start from it, and reading it per subscriber multiplied a cold start's work.
     */
    private val allThreads: Flow<List<ThreadSummary>> =
        if (scope == null) cache.threads() else cache.threads().flowOn(Dispatchers.Default).shareIn(scope, SharingStarted.WhileSubscribed(5_000), replay = 1)

    val accounts: Flow<List<Account>> = cache.accounts()
    val identities: Flow<List<Identity>> = cache.identities()
    val signatures: Flow<List<Signature>> = cache.signatures()

    /** Settings synced across devices. */
    val settings: Flow<SyncedSettings> = combine(cache.settings(), cache.ops()) { rows, ops ->
        // Overlay settings changed here that the server has not echoed yet.
        val local = ops.mapNotNull { it.op as? Op.SetSetting }.associate { it.key to it.value }
        SyncedSettings.from(rows.filter { it.key !in local } + local.map { (k, v) -> Setting(k, v) })
    }.distinctUntilChanged()

    /** Lower-cased addresses of the user (accounts and send-as identities). */
    val ownAddresses: Flow<Set<String>> = combine(cache.accounts(), cache.identities()) { a, i ->
        (a.map { it.email } + i.map { it.email }).mapTo(HashSet()) { it.lowercase() }
    }

    /** Every mailbox of every account, with labels created here that the server has not echoed yet. */
    val mailboxes: Flow<List<Mailbox>> = combine(cache.mailboxes(), cache.ops()) { boxes, ops ->
        withPendingLabels(boxes, ops.map { it.op })
    }.distinctUntilChanged()

    /** Every synced thread (the composer's address book is built from their participants). */
    val threads: Flow<List<ThreadSummary>> = allThreads

    /** Mailbox lookup, rebuilt when mailboxes change. */
    val mailboxIndex: Flow<MailboxIndex> = mailboxes.map(::MailboxIndex)

    /** Pending ops, oldest first. */
    val pending: Flow<List<Op>> = cache.ops().map { list -> list.map { it.op } }.distinctUntilChanged()

    /** Threads of [view], newest first, with pending ops applied. */
    fun view(view: ViewId): Flow<List<ThreadSummary>> =
        combine(allThreads, mailboxIndex, pending) { threads, mb, ops -> viewThreads(threads, ops, mb, view) }
            .flowOn(Dispatchers.Default)

    /** One thread with pending ops applied, or null when it is not cached. */
    fun thread(id: String): Flow<ThreadSummary?> =
        combine(allThreads, mailboxIndex, pending) { threads, mb, ops ->
            threads.firstOrNull { it.id == id }?.let { applyPending(it, ops, mb) }
        }.flowOn(Dispatchers.Default)

    fun messages(threadId: String): Flow<List<Message>> = cache.messages(threadId)

    /** Refreshes a thread and its message headers from the server. */
    suspend fun refreshThread(id: String) {
        val detail = api.get("threads/$id", ThreadDetail.serializer())
        cache.putThreadDetail(detail.thread, detail.messages)
    }

    /** One page of server-side search (`GET search`); pass [cursor] from the last page for the next. */
    suspend fun search(q: String, cursor: String? = null, limit: Int = 50): ThreadPage {
        val path = "search?q=${enc(q)}&limit=$limit" + (cursor?.let { "&cursor=${enc(it)}" } ?: "")
        return api.get(path, ThreadPage.serializer())
    }

    /** Asks the providers for older matches (`POST search/remote`). */
    suspend fun searchProviders(q: String): RemoteSearchResponse =
        api.post("search/remote", RemoteSearchRequest(q), RemoteSearchRequest.serializer(), RemoteSearchResponse.serializer())

    /** People you write to, matching [q] (`GET contacts/suggest`). */
    suspend fun suggestContacts(q: String): List<ContactSuggestion> =
        api.get("contacts/suggest?q=${enc(q)}&limit=6", ContactSuggestions.serializer()).suggestions

    /** The saved views (`GET views`), in the order the person arranged them. */
    suspend fun views(): List<View> =
        api.get("views", ListSerializer(View.serializer())).sortedBy { it.position }

    /** Mail waiting to go out: scheduled, inside the undo window, or failed (`GET scheduled`). */
    suspend fun scheduled(): List<ScheduledSend> = api.get("scheduled", ListSerializer(ScheduledSend.serializer()))

    private fun enc(v: String) = java.net.URLEncoder.encode(v, "UTF-8")

    /** A message body: from the cache, else fetched and cached for offline reading. */
    suspend fun body(messageId: String): MessageBody {
        cache.body(messageId)?.let { return it }
        val body = api.get("messages/$messageId/body", MessageBody.serializer())
        cache.putBody(body)
        return body
    }

    /**
     * Answers the invitation in [messageId] (`POST messages/{id}/rsvp`, 204) and records the answer in
     * the cached body, so the card shows it next time too. Throws on failure.
     */
    suspend fun rsvp(messageId: String, response: RsvpResponse) {
        api.postIgnoring("messages/$messageId/rsvp", RsvpRequest(response), RsvpRequest.serializer())
        cache.body(messageId)?.let { b ->
            b.invite?.let { cache.putBody(b.copy(invite = it.copy(myStatus = response))) }
        }
    }

    /** Applies [op] at once (overlay) and queues it for the server. Returns the queue id (for undo). */
    suspend fun perform(op: Op): String = queue.enqueue(op).id

    /** Changes a synced setting on every device. */
    suspend fun setSetting(key: String, value: JsonElement) {
        perform(Op.SetSetting(key, value))
    }

    /** Undoes an op that has not been sent yet. */
    suspend fun cancel(queueId: String): Boolean = queue.cancel(queueId)
}
