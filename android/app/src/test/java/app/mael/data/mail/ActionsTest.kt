package app.mael.data.mail

import app.mael.data.net.ApiClient
import app.mael.data.proto.Op
import app.mael.data.sync.OpQueue
import app.mael.ui.inbox.SmartInboxMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ActionsTest {
    private val cache = InMemoryMailCache()

    /** No server: the queue never sends (its timers never run), so ops stay pending. */
    private fun TestScope.actions(): Pair<Actions, MailRepository> {
        val api = ApiClient(OkHttpClient()) { null }
        val queue = OpQueue(api, cache, TestScope(), catchUp = {})
        val repo = MailRepository(cache, api, queue)
        return Actions(repo) to repo
    }

    @Test fun `undo withdraws an op that has not been sent`() = runTest {
        val (actions) = actions()
        val u = actions.done(listOf(thread("t")))!!
        assertEquals(1, cache.listOps().size)
        actions.undo(u)
        assertTrue(cache.listOps().isEmpty())
    }

    @Test fun `undo sends the inverse when the op already left`() = runTest {
        val (actions) = actions()
        val u = actions.done(listOf(thread("t")))!!
        cache.putOp(cache.listOps().single().copy(sent = true))
        actions.undo(u)
        assertEquals(listOf(Op.Archive(listOf("t")), Op.Undone(listOf("t"))), cache.listOps().map { it.op })
    }

    @Test fun `move queues a move and its undo moves back and re-adds the own labels`() = runTest {
        cache.applyChanges(
            app.mael.data.proto.ChangesResponse(1, false, app.mael.data.proto.Upserts(mailboxes = testMailboxes), app.mael.data.proto.Deletes()),
        )
        val (actions) = actions()
        val u = actions.move(listOf(thread("t", labels = listOf("in", "work")), thread("u")), "ar", "Archive")!!
        assertEquals("Moved to Archive", u.message)
        assertEquals(listOf(Op.Move(listOf("t", "u"), "ar")), cache.listOps().map { it.op })
        assertEquals(
            // The server's label op refuses system mailboxes, so the inbox comes back with a move.
            listOf(Op.Move(listOf("t"), "in"), Op.Label(listOf("t"), add = listOf("work"), remove = emptyList()), Op.Move(listOf("u"), "in")),
            u.inverse,
        )
    }

    @Test fun `label undo swaps what was added and removed`() = runTest {
        val (actions) = actions()
        val u = actions.label(listOf(thread("t")), add = listOf("work"), remove = emptyList())!!
        assertEquals(listOf(Op.Label(listOf("t"), listOf("work"), emptyList())), cache.listOps().map { it.op })
        assertEquals(listOf(Op.Label(listOf("t"), add = emptyList(), remove = listOf("work"))), u.inverse)
    }

    @Test fun `creating a label queues it before the label op that uses it`() = runTest {
        val (actions) = actions()
        actions.createLabel(listOf(thread("t"), thread("u")), "a1", "Receipts", "mb-new")
        assertEquals(
            listOf(Op.CreateLabel("mb-new", "a1", "Receipts"), Op.Label(listOf("t", "u"), add = listOf("mb-new"), remove = emptyList())),
            cache.listOps().sortedBy { it.createdAt }.map { it.op },
        )
    }

    @Test fun `delete undo restores exact labels and pin`() = runTest {
        cache.applyChanges(
            app.mael.data.proto.ChangesResponse(1, false, app.mael.data.proto.Upserts(mailboxes = testMailboxes), app.mael.data.proto.Deletes()),
        )
        val (actions) = actions()
        val u = actions.trash(listOf(thread("t", labels = listOf("in", "work"), pinned = true)))!!
        assertEquals(
            listOf(Op.Move(listOf("t"), "in"), Op.Label(listOf("t"), add = listOf("work"), remove = emptyList()), Op.Pin(listOf("t"), true)),
            u.inverse,
        )
    }

    @Test fun `a setting changed here shows before the server echoes it`() = runTest {
        val (_, repo) = actions()
        repo.setSetting("smartInbox", kotlinx.serialization.json.JsonPrimitive("tabs"))
        assertEquals(SmartInboxMode.Tabs, repo.settings.first().smartInbox)
    }
}
