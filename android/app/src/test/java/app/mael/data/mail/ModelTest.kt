package app.mael.data.mail

import app.mael.data.proto.Category
import app.mael.data.proto.Op
import app.mael.data.proto.WakeReason
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelTest {
    private val mb = MailboxIndex(testMailboxes)

    @Test fun `archive leaves the inbox for the archive and clears snooze`() {
        val t = applyOp(thread("t", labels = listOf("in", "work")).copy(snoozedUntil = 5), Op.Archive(listOf("t")), mb)
        assertEquals(listOf("work", "ar"), t.labels)
        assertEquals(null, t.snoozedUntil)
        assertFalse(inView(t, "all_inboxes", mb))
        assertTrue(inView(t, "done", mb))
    }

    @Test fun `undone returns to the inbox`() {
        val t = applyOp(thread("t", labels = listOf("ar")), Op.Undone(listOf("t")), mb)
        assertEquals(listOf("in"), t.labels)
    }

    @Test fun `trash replaces every label and unpins`() {
        val t = applyOp(thread("t", pinned = true), Op.Trash(listOf("t")), mb)
        assertEquals(listOf("tr"), t.labels)
        assertFalse(t.pinned)
    }

    @Test fun `snooze hides from the inbox until woken`() {
        val t = applyOp(thread("t"), Op.Snooze(listOf("t"), 99), mb)
        assertFalse(inView(t, "all_inboxes", mb))
        assertTrue(inView(t, "snoozed", mb))
        assertTrue(inView(applyOp(t, Op.Unsnooze(listOf("t")), mb), "all_inboxes", mb))
    }

    @Test fun `mark read is a no-op when already in that state`() {
        val t = thread("t", unread = false)
        assertSame(t, applyOp(t, Op.MarkRead(listOf("t"), true), mb))
    }

    @Test fun `reading a woken thread clears the wake reason`() {
        val t = thread("t", unread = false).copy(wakeReason = WakeReason.Snooze)
        assertEquals(null, applyOp(t, Op.MarkRead(listOf("t"), true), mb).wakeReason)
    }

    @Test fun `remind sets a date and a reminder brings a thread back`() {
        val t = applyOp(thread("t", labels = listOf("ar")), Op.Remind(listOf("t"), 2), mb, now = 0)
        assertEquals(2 * 86_400_000L, t.reminderAt)
        assertTrue(inView(t.copy(wakeReason = WakeReason.Reminder), "all_inboxes", mb))
    }

    @Test fun `category views keep inbox threads of that category`() {
        val t = thread("t", category = Category.Newsletters)
        assertTrue(inView(t, "category:newsletters", mb))
        assertFalse(inView(t, "category:people", mb))
        assertFalse(inView(t.copy(screened = true), "category:newsletters", mb))
    }

    @Test fun `view order is newest first, sort date counts, ties by id`() {
        val a = thread("a", date = 10)
        val b = thread("b", date = 20)
        val c = thread("c", date = 5).copy(sortDate = 30)
        val d = thread("d", date = 20)
        assertEquals(listOf("c", "d", "b", "a"), viewThreads(listOf(a, b, c, d), emptyList(), mb, "all_inboxes").map { it.id })
    }

    @Test fun `pending ops overlay only the threads they touch, in order`() {
        val pending = listOf(Op.Archive(listOf("a")), Op.Undone(listOf("a")), Op.Pin(listOf("b"), true))
        val out = viewThreads(listOf(thread("a"), thread("b")), pending, mb, "all_inboxes")
        assertEquals(setOf("a", "b"), out.map { it.id }.toSet())
        assertTrue(out.first { it.id == "b" }.pinned)
    }
}
