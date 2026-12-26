package app.mael.ui.settings

import app.mael.data.proto.CleanupResult
import app.mael.data.proto.CleanupStep
import app.mael.data.proto.NewsletterSender
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Op
import app.mael.data.proto.TrashedThread
import org.junit.Assert.assertEquals
import org.junit.Test

class CleanupTextTest {
    private fun sender(email: String = "daily@a.example", conversations: Int = 10, received: Int = 12, openRate: Double = 1.0 / 12, perMonth: Double = 4.0) =
        NewsletterSender(email, null, "a.example", received, conversations, 1, 11, openRate, perMonth, 0)

    private val five = List(5) { i -> sender("s$i@x.example", conversations = if (i == 0) 102 else 10) }

    @Test fun `a move to Trash states exact counts`() =
        assertEquals("Move 142 conversations from 5 senders to Trash?", confirmText(five, unsubscribe = false, trash = true, trashFuture = false))

    @Test fun `the question says what else happens`() {
        assertEquals("Unsubscribe from 1 sender and move 102 conversations to Trash?", confirmText(five.take(1), true, true, false))
        assertEquals("Unsubscribe from 2 senders?", confirmText(five.take(2), true, false, false))
        assertEquals(
            "Move 112 conversations from 2 senders to Trash and send their future mail to Trash too?",
            confirmText(five.take(2), false, true, true),
        )
    }

    @Test fun `stats read like a sentence`() {
        assertEquals("12 messages · 8% opened · 4 a month", senderStats(sender()))
        assertEquals("1 message · 100% opened · 0.3 a month", senderStats(sender(received = 1, openRate = 1.0, perMonth = 0.33)))
    }

    @Test fun `a summary counts what happened and keeps problems apart`() {
        val s = summarize(
            listOf(
                CleanupResult("a@x.example", CleanupStep.Done, trashed = listOf(TrashedThread("t1", emptyList())), rule = false),
                CleanupResult("b@x.example", CleanupStep.Page, pageUrl = "https://x.example/leave", trashed = emptyList(), rule = false),
                CleanupResult("c@x.example", CleanupStep.Failed, reason = "no unsubscribe option", trashed = emptyList(), rule = false),
            ),
        )
        assertEquals("Unsubscribed from 1 sender · 1 conversation moved to Trash · 1 list needs a web page · 1 could not be finished", s.text)
        assertEquals(listOf("b@x.example" to "https://x.example/leave"), s.pages)
        assertEquals(listOf("c@x.example" to "no unsubscribe option"), s.failed)
    }

    private val roles = mapOf(
        "inbox" to MailboxRole.Inbox, "archive" to MailboxRole.Archive, "trash" to MailboxRole.Trash, "news" to MailboxRole.Custom,
    )

    @Test fun `undo moves each conversation back to its folder and re-adds its own labels`() {
        val ops = undoOps(
            listOf(TrashedThread("t1", listOf("inbox")), TrashedThread("t2", listOf("inbox")), TrashedThread("t3", listOf("archive", "news"))),
            roles,
        )
        assertEquals(
            listOf<Op>(
                Op.Move(listOf("t1", "t2"), "inbox"),
                Op.Move(listOf("t3"), "archive"),
                Op.Label(listOf("t3"), listOf("news"), emptyList()),
            ),
            ops,
        )
    }

    @Test fun `big groups are split`() =
        assertEquals(3, undoOps(List(250) { TrashedThread("t$it", listOf("inbox")) }, roles).size)
}
