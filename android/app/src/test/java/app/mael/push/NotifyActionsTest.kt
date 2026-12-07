package app.mael.push

import app.mael.data.proto.Op
import java.time.ZoneId
import java.time.ZonedDateTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NotifyActionsTest {
    @Test fun `nothing stored means Done, Mark read and Reply`() {
        assertEquals(listOf(NotifyAction.Done, NotifyAction.MarkRead, NotifyAction.Reply), NotifyAction.parse(null))
    }

    @Test fun `stored choices keep their order, drop unknowns and repeats, and stop at three`() {
        assertEquals(
            listOf(NotifyAction.Done, NotifyAction.Delete, NotifyAction.Reply),
            NotifyAction.parse("Done,Nope,Delete,Done,Reply,Spam"),
        )
        assertEquals(emptyList<NotifyAction>(), NotifyAction.parse(""))
    }

    @Test fun `format and parse round-trip`() {
        val chosen = listOf(NotifyAction.Snooze, NotifyAction.Pin)
        assertEquals(chosen, NotifyAction.parse(NotifyAction.format(chosen)))
    }

    @Test fun `reply is left out when the message cannot be answered from the notification`() {
        val chosen = listOf(NotifyAction.Done, NotifyAction.Reply, NotifyAction.Delete)
        assertEquals(chosen, notificationButtons(chosen, replyable = true))
        assertEquals(listOf(NotifyAction.Done, NotifyAction.Delete), notificationButtons(chosen, replyable = false))
    }

    @Test fun `each button queues its op`() {
        val now = ZonedDateTime.of(2026, 12, 7, 14, 0, 0, 0, ZoneId.of("Europe/Lisbon"))
        assertEquals(Op.Archive(listOf("t")), notificationOp(NotifyAction.Done, "t", now))
        assertEquals(Op.MarkRead(listOf("t"), true), notificationOp(NotifyAction.MarkRead, "t", now))
        assertEquals(Op.Trash(listOf("t")), notificationOp(NotifyAction.Delete, "t", now))
        assertEquals(Op.Pin(listOf("t"), true), notificationOp(NotifyAction.Pin, "t", now))
        assertEquals(Op.Spam(listOf("t")), notificationOp(NotifyAction.Spam, "t", now))
        val tomorrow8 = ZonedDateTime.of(2026, 12, 8, 8, 0, 0, 0, now.zone).toInstant().toEpochMilli()
        assertEquals(Op.Snooze(listOf("t"), tomorrow8), notificationOp(NotifyAction.Snooze, "t", now))
        assertNull(notificationOp(NotifyAction.Reply, "t", now))
    }

    @Test fun `every button has its own intent action`() {
        assertEquals(NotifyAction.entries.size, NotifyAction.entries.map { it.wire }.toSet().size)
        NotifyAction.entries.forEach { assertEquals(it, NotifyAction.fromWire(it.wire)) }
    }
}
