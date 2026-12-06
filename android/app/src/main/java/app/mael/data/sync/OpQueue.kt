package app.mael.data.sync

import app.mael.data.mail.MailCache
import app.mael.data.mail.QueuedOp
import app.mael.data.net.ApiClient
import app.mael.data.net.ApiException
import app.mael.data.net.NotSignedIn
import app.mael.data.proto.Op
import app.mael.data.proto.OpEnvelope
import app.mael.data.proto.OpOutcome
import app.mael.data.proto.OpsRequest
import app.mael.data.proto.OpsResponse
import java.io.IOException
import kotlinx.serialization.SerializationException
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private const val MAX_BATCH = 200
private val BACKOFF = longArrayOf(1_000, 2_000, 5_000, 15_000, 30_000, 60_000)

/** An op the server refused for good; the overlay is already gone, the UI tells the user. */
data class OpFailure(val op: QueuedOp, val reason: String)

/**
 * Persistent queue of optimistic ops. Port of web/src/lib/sync/queue.ts: the UI overlays the
 * effect at once (the cache's op list), then this sends batches, retries with backoff and drops
 * each op once the changes feed includes it.
 */
class OpQueue(
    private val api: ApiClient,
    private val cache: MailCache,
    private val scope: CoroutineScope,
    /** Pull changes after a successful send so the overlay can be dropped. */
    private val catchUp: suspend () -> Unit,
    /** The network is down: ask the system to run a flush when it comes back. */
    private val onOffline: () -> Unit = {},
    private val newId: () -> String = { UUID.randomUUID().toString() },
    private val now: () -> Long = System::currentTimeMillis,
    private val debounceMs: Long = 30,
) {
    private val lock = Mutex()
    private var timer: Job? = null
    private var lastAt = 0L
    private val inflight = HashSet<String>()

    private val _failures = MutableSharedFlow<OpFailure>(extraBufferCapacity = 16)
    val failures: SharedFlow<OpFailure> = _failures

    private val _offline = MutableStateFlow(false)

    /** The last send failed on the network. */
    val offline: StateFlow<Boolean> = _offline

    /** Starts sending ops left by an earlier run. */
    suspend fun init() {
        if (cache.listOps().any { !it.sent }) schedule(0)
    }

    /** Persists [op] and schedules sending. The returned id is the idempotency key. */
    suspend fun enqueue(op: Op): QueuedOp {
        lastAt = maxOf(now(), lastAt + 1)
        val q = QueuedOp(id = newId(), op = op, createdAt = lastAt)
        cache.putOp(q)
        schedule(debounceMs)
        return q
    }

    /** Drops an op that has not left yet (undo before send). False if it already went. */
    suspend fun cancel(id: String): Boolean {
        val q = cache.listOps().firstOrNull { it.id == id } ?: return false
        if (q.sent || synchronized(inflight) { id in inflight }) return false
        cache.deleteOps(listOf(id))
        return true
    }

    /** Sends everything queued now. */
    suspend fun flush() = lock.withLock { sendAll() }

    /** The network came back. */
    fun retryNow() = schedule(0)

    /** Once the first sync after start caught up, ops sent by an earlier run are in the feed. */
    suspend fun settleSent() {
        cache.deleteOps(cache.listOps().filter { it.sent }.map { it.id })
    }

    private fun schedule(ms: Long) {
        timer?.cancel()
        timer = scope.launch {
            delay(ms)
            runCatching { flush() }
        }
    }

    private suspend fun sendAll() {
        while (true) {
            val batch = cache.listOps().filter { !it.sent }.take(MAX_BATCH)
            if (batch.isEmpty()) return
            val body = OpsRequest(batch.map { OpEnvelope(it.id, it.op) })
            synchronized(inflight) { inflight += batch.map { it.id } }
            val res = try {
                api.post("ops", body, OpsRequest.serializer(), OpsResponse.serializer())
            } catch (e: NotSignedIn) {
                return
            } catch (e: ApiException) {
                if (!e.transient && e.status != 401) {
                    // The server refuses the batch itself (malformed, too large): drop it and say so.
                    fail(batch, e.error?.message ?: "The server refused the change.")
                    continue
                }
                retryLater(batch)
                return
            } catch (e: IOException) {
                retryLater(batch)
                return
            } catch (e: SerializationException) {
                // A proxy or captive portal answered instead of Mael: try again later.
                retryLater(batch)
                return
            } finally {
                synchronized(inflight) { inflight.clear() }
            }
            _offline.value = false
            val byId = batch.associateBy { it.id }.toMutableMap()
            val sent = mutableListOf<QueuedOp>()
            for (r in res.results) {
                val q = byId.remove(r.id) ?: continue
                when (val o = r.outcome) {
                    is OpOutcome.Failed -> fail(listOf(q), o.reason)
                    else -> sent += q
                }
            }
            // Ops the server did not answer stay queued and go out again.
            for (q in sent) cache.putOp(q.copy(sent = true))
            if (sent.isNotEmpty()) {
                runCatching { catchUp() }
                cache.deleteOps(sent.map { it.id })
            }
        }
    }

    private suspend fun retryLater(batch: List<QueuedOp>) {
        for (q in batch) cache.putOp(q.copy(attempts = q.attempts + 1))
        _offline.value = true
        onOffline()
        schedule(BACKOFF[minOf(batch.first().attempts, BACKOFF.size - 1)])
    }

    private suspend fun fail(qs: List<QueuedOp>, reason: String) {
        cache.deleteOps(qs.map { it.id })
        qs.forEach { _failures.tryEmit(OpFailure(it, reason)) }
    }
}
