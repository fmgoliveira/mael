package app.mael.data.sync

import app.mael.data.mail.MailCache
import app.mael.data.net.ApiClient
import app.mael.data.net.ApiException
import app.mael.data.net.MaelJson
import app.mael.data.net.NotSignedIn
import app.mael.data.proto.ChangesResponse
import app.mael.data.proto.EventsAuth
import app.mael.data.proto.ServerEvent
import java.io.IOException
import kotlinx.serialization.SerializationException
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

/** Close code the server uses on the events socket for a revoked or invalid session. */
const val CLOSE_UNAUTHORIZED = 4401

private val BACKOFF = longArrayOf(1_000, 2_000, 4_000, 8_000, 15_000, 30_000)

/**
 * Keeps the [MailCache] equal to the server. Port of web/src/lib/sync/engine.ts: fetches
 * `/changes` until caught up, listens on `WS /events` while the app is in the foreground, retries
 * with backoff and starts over on `410 resync_required`.
 */
class SyncEngine(
    private val api: ApiClient,
    private val cache: MailCache,
    private val scope: CoroutineScope,
    /** A usable access token, or null when the session is gone (refused refresh). */
    private val accessToken: suspend () -> String?,
    /** The device was revoked: sign out. */
    private val onRevoked: suspend () -> Unit,
    /** Called after each page is stored. */
    private val onPage: suspend (ChangesResponse) -> Unit = {},
    private val pageSize: Int = 500,
) {
    private val lock = Mutex()
    private val again = AtomicBoolean(false)
    private var retries = 0
    private var retryJob: Job? = null
    private var reconnectJob: Job? = null
    private var socket: WebSocket? = null
    private var realtime = false
    private var revokedStrikes = 0

    private val _syncing = MutableStateFlow(false)

    /** A pull is running. */
    val syncing: StateFlow<Boolean> = _syncing

    private val _online = MutableStateFlow(true)

    /** The last pull reached the server. */
    val online: StateFlow<Boolean> = _online

    /** Fetches changes until caught up. Calls made meanwhile coalesce into one extra pass. */
    suspend fun syncNow() {
        again.set(true)
        lock.withLock {
            while (again.getAndSet(false)) {
                _syncing.value = true
                try {
                    pull()
                    _online.value = true
                    retries = 0
                } catch (e: NotSignedIn) {
                    return
                } catch (e: ApiException) {
                    if (e.status == 401) return // the auth layer signs out by itself
                    _online.value = false
                    scheduleRetry()
                    return
                } catch (e: IOException) {
                    _online.value = false
                    scheduleRetry()
                    return
                } catch (e: SerializationException) {
                    // Not an answer from Mael (captive portal, proxy page): treat as offline.
                    _online.value = false
                    scheduleRetry()
                    return
                } finally {
                    _syncing.value = false
                }
            }
        }
    }

    /** One complete pull for background work; throws on failure so the worker can retry. */
    suspend fun syncOnce() = lock.withLock { pull() }

    private suspend fun pull() {
        var state = cache.state()
        while (true) {
            val page = try {
                api.get("changes?since=$state&limit=$pageSize", ChangesResponse.serializer())
            } catch (e: ApiException) {
                if (e.status == 410) {
                    cache.resetSynced()
                    state = 0
                    continue
                }
                throw e
            }
            cache.applyChanges(page)
            state = page.state
            onPage(page)
            if (!page.hasMore) return
        }
    }

    private fun scheduleRetry() {
        if (!realtime) return
        retryJob?.cancel()
        val wait = BACKOFF[minOf(retries++, BACKOFF.size - 1)]
        retryJob = scope.launch {
            delay(wait)
            syncNow()
        }
    }

    /** Foreground: open the events socket and pull now. */
    fun start() {
        if (realtime) return
        realtime = true
        connect()
        scope.launch { syncNow() }
    }

    /** Background: close the socket; WorkManager takes over. */
    fun stop() {
        realtime = false
        retryJob?.cancel()
        reconnectJob?.cancel()
        socket?.close(1000, null)
        socket = null
    }

    private fun connect() {
        if (!realtime) return
        scope.launch {
            val ws = try {
                api.webSocket("events", Listener())
            } catch (e: NotSignedIn) {
                return@launch
            }
            socket = ws
        }
    }

    private inner class Listener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            scope.launch {
                val token = accessToken() ?: return@launch
                webSocket.send(MaelJson.encodeToString(EventsAuth.serializer(), EventsAuth(token)))
            }
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            val event = runCatching { MaelJson.decodeFromString(ServerEvent.serializer(), text) }.getOrNull() ?: return
            retries = 0
            revokedStrikes = 0
            if (event is ServerEvent.State) {
                scope.launch { if (event.state != cache.state()) syncNow() }
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(code, null)
            closed(webSocket, code)
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = closed(webSocket, 0)

        private fun closed(webSocket: WebSocket, code: Int) {
            if (socket !== webSocket) return
            socket = null
            if (code == CLOSE_UNAUTHORIZED) {
                // The token may merely have expired: refresh and try once more before concluding revocation.
                scope.launch {
                    val token = runCatching { accessToken() }.getOrElse { reconnectLater(false); return@launch }
                    if (token == null) onRevoked() else reconnectLater(true)
                }
            } else {
                scope.launch { reconnectLater(false) }
            }
        }
    }

    private suspend fun reconnectLater(afterAuthClose: Boolean) {
        if (!realtime) return
        if (afterAuthClose) {
            // Two auth closes in a row with a token that refreshes fine: revoked but not yet 401.
            if (++revokedStrikes >= 2) {
                revokedStrikes = 0
                onRevoked()
                return
            }
        } else {
            revokedStrikes = 0
        }
        reconnectJob?.cancel()
        val wait = if (afterAuthClose) 0 else BACKOFF[minOf(retries++, BACKOFF.size - 1)]
        reconnectJob = scope.launch {
            delay(wait)
            connect()
            syncNow()
        }
    }
}
