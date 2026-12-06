package app.mael.data.sync

import app.mael.data.mail.InMemoryMailCache
import app.mael.data.mail.MailRepository
import app.mael.data.mail.testMailboxes
import app.mael.data.mail.thread
import app.mael.data.net.ApiClient
import app.mael.data.net.MaelJson
import app.mael.data.proto.ChangesResponse
import app.mael.data.proto.Deletes
import app.mael.data.proto.Op
import app.mael.data.proto.OpsRequest
import app.mael.data.proto.Upserts
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
/**
 * Sync engine, op queue and repository against a scripted server. The fake server keeps a list
 * of threads, applies archive ops and serves `/changes`, so offline → reconnect is end to end.
 */
class SyncTest {
    private lateinit var server: MockWebServer
    private val cache = InMemoryMailCache()

    /** Server-side truth. */
    @Volatile private var serverThreads = mapOf("t1" to thread("t1", date = 1), "t2" to thread("t2", date = 2))

    @Volatile private var serverState = 10L

    @Volatile private var offline = false
    private val seenOpIds = mutableListOf<String>()

    @Before fun setUp() {
        server = MockWebServer()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val path = request.path!!
                return when {
                    path.startsWith("/api/v1/changes") -> changes(path.substringAfter("since=").substringBefore("&").toLong())
                    path == "/api/v1/ops" -> ops(request.body.readUtf8())
                    else -> MockResponse().setResponseCode(404)
                }
            }
        }
        server.start()
    }

    @After fun tearDown() = server.shutdown()

    private fun changes(since: Long): MockResponse {
        val page = if (since == serverState) {
            ChangesResponse(serverState, false, Upserts(), Deletes())
        } else {
            ChangesResponse(
                serverState,
                false,
                Upserts(mailboxes = testMailboxes, threads = serverThreads.values.toList()),
                Deletes(),
            )
        }
        return MockResponse().setBody(MaelJson.encodeToString(ChangesResponse.serializer(), page))
    }

    private fun ops(body: String): MockResponse {
        val req = MaelJson.decodeFromString(OpsRequest.serializer(), body)
        val results = req.ops.map { env ->
            synchronized(seenOpIds) { seenOpIds += env.id }
            val op = env.op
            if (op is Op.Archive) {
                serverThreads = serverThreads + op.threadIds.associateWith { serverThreads.getValue(it).copy(labels = listOf("ar")) }
                serverState++
            }
            """{"id":"${env.id}","status":"applied"}"""
        }
        return MockResponse().setBody("""{"results":[${results.joinToString(",")}]}""")
    }

    /** [timers] runs the queue's debounce and backoff jobs; pass a never-advanced scope to send only on flush(). */
    private fun TestScope.parts(timers: CoroutineScope = backgroundScope): Triple<SyncEngine, OpQueue, MailRepository> {
        val http = OkHttpClient.Builder().readTimeout(2, TimeUnit.SECONDS).build()
        // Offline: nothing listens on port 1, so calls fail with a connection error like on a phone without network.
        val api = ApiClient(http) { if (offline) "http://127.0.0.1:1/".toHttpUrl() else server.url("/") }
        val engine = SyncEngine(api, cache, backgroundScope, accessToken = { "tok" }, onRevoked = {})
        var n = 0
        val queue = OpQueue(api, cache, timers, catchUp = { engine.syncNow() }, newId = { "op${n++}" })
        return Triple(engine, queue, MailRepository(cache, api, queue))
    }

    @Test fun `first sync fills the cache and later syncs ask from the stored state`() = runTest {
        val (engine) = parts()
        engine.syncNow()
        assertEquals(10L, cache.state())
        assertEquals(2, cache.threads().first().size)
        engine.syncNow()
        assertEquals("/api/v1/changes?since=0&limit=500", server.takeRequest().path)
        assertEquals("/api/v1/changes?since=10&limit=500", server.takeRequest().path)
    }

    @Test fun `410 resets the cache and starts over`() = runTest {
        cache.applyChanges(ChangesResponse(99, false, Upserts(threads = listOf(thread("old"))), Deletes()))
        var first = true
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse =
                if (first) {
                    first = false
                    MockResponse().setResponseCode(410).setBody("""{"code":"resync_required","message":"x"}""")
                } else {
                    changes(0)
                }
        }
        val (engine) = parts()
        engine.syncNow()
        assertEquals(setOf("t1", "t2"), cache.threads().first().map { it.id }.toSet())
        assertEquals("/api/v1/changes?since=99&limit=500", server.takeRequest().path)
        assertEquals("/api/v1/changes?since=0&limit=500", server.takeRequest().path)
    }

    @Test fun `archive offline shows at once, then syncs on reconnect`() = runTest(StandardTestDispatcher()) {
        // Timers on their own scheduler, never advanced: the queue sends only when this test flushes.
        val (engine, queue, repo) = parts(timers = TestScope())
        engine.syncNow()
        assertEquals(listOf("t2", "t1"), repo.view("all_inboxes").first().map { it.id })

        offline = true
        repo.perform(Op.Archive(listOf("t1")))
        // Optimistic: gone from the inbox before the server heard of it.
        assertEquals(listOf("t2"), repo.view("all_inboxes").first().map { it.id })
        queue.flush()
        assertTrue(queue.offline.value)
        assertEquals(1, cache.listOps().size)
        assertEquals(1, cache.listOps().single().attempts)
        assertEquals(listOf("t2"), repo.view("all_inboxes").first().map { it.id })

        offline = false
        queue.flush()

        assertFalse(queue.offline.value)
        assertTrue(cache.listOps().isEmpty())
        assertEquals(listOf("ar"), cache.thread("t1")!!.labels)
        assertEquals(listOf("t2"), repo.view("all_inboxes").first().map { it.id })
        assertEquals(listOf("t1"), repo.view("done").first().map { it.id })
        assertEquals(11L, cache.state())
        // The retry reused the idempotency key.
        assertEquals(listOf("op0"), seenOpIds.distinct())
    }

    @Test fun `a refused op is dropped and reported`() = runTest {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest) = if (request.path == "/api/v1/ops") {
                val id = MaelJson.decodeFromString(OpsRequest.serializer(), request.body.readUtf8()).ops.single().id
                MockResponse().setBody("""{"results":[{"id":"$id","status":"failed","reason":"Thread is gone"}]}""")
            } else {
                changes(0)
            }
        }
        val (_, queue, repo) = parts()
        val failures = mutableListOf<OpFailure>()
        backgroundScope.launchCollect(queue, failures)
        repo.perform(Op.Pin(listOf("t1"), true))
        queue.flush()
        advanceUntilIdle()
        assertTrue(cache.listOps().isEmpty())
        assertEquals("Thread is gone", failures.single().reason)
    }

    @Test fun `undo before sending removes the op without a request`() = runTest(StandardTestDispatcher()) {
        val (_, queue, repo) = parts()
        val id = repo.perform(Op.Archive(listOf("t1")))
        assertTrue(queue.cancel(id))
        advanceUntilIdle()
        assertTrue(cache.listOps().isEmpty())
        assertEquals(0, server.requestCount)
    }
}

private fun CoroutineScope.launchCollect(queue: OpQueue, into: MutableList<OpFailure>) {
    launch(Dispatchers.Unconfined) { queue.failures.collect { into += it } }
}
