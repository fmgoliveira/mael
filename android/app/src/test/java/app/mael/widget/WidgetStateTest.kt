package app.mael.widget

import app.mael.data.mail.MailboxIndex
import app.mael.data.mail.mailbox
import app.mael.data.mail.testMailboxes
import app.mael.data.mail.thread
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.ThreadSummary
import java.time.ZoneId
import java.time.ZonedDateTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetStateTest {
    private val now = ZonedDateTime.of(2026, 12, 25, 12, 0, 0, 0, ZoneId.of("UTC"))
    private val all = WidgetConfig()

    private fun build(threads: List<ThreadSummary>, config: WidgetConfig = all, hide: Boolean = false, limit: Int = 8) =
        buildWidgetState(threads, config, own = emptySet(), hide = hide, limit = limit, now = now)

    @Test
    fun newestFirstAndLimited() {
        val s = build(listOf(thread("a", date = 1), thread("b", date = 3), thread("c", date = 2)), limit = 2)
        assertEquals(listOf("b", "c"), s.rows.map { it.threadId })
        assertEquals(3, s.unread) // the count covers every thread, not only the rows shown
    }

    @Test
    fun unreadOnlyKeepsUnreadRowsButCountsAreTheSame() {
        val s = build(listOf(thread("a", unread = false), thread("b")), WidgetConfig(unreadOnly = true))
        assertEquals(listOf("b"), s.rows.map { it.threadId })
        assertEquals(1, s.unread)
    }

    @Test
    fun accountFilterIsExact() {
        val other = thread("x").copy(accountId = "a2")
        val s = build(listOf(thread("a"), other), WidgetConfig(accountId = "a2"))
        assertEquals(listOf("x"), s.rows.map { it.threadId })
    }

    @Test
    fun snoozedMailIsLeftOut() {
        val s = build(listOf(thread("a").copy(snoozedUntil = 9_999_999_999_999), thread("b")))
        assertEquals(listOf("b"), s.rows.map { it.threadId })
    }

    @Test
    fun hiddenContentLeavesOnlyInitialsAndCounts() {
        val s = build(listOf(thread("a")), hide = true)
        val r = s.rows.single()
        assertEquals("", r.sender)
        assertEquals("", r.subject)
        assertEquals("AN", r.initials)
        assertTrue(s.hidden)
        assertEquals(1, s.unread)
    }

    @Test
    fun shownContentHasSenderAndSubject() {
        val r = build(listOf(thread("a"))).rows.single()
        assertEquals("Ana", r.sender)
        assertEquals("Subject a", r.subject)
        assertFalse(r.time.isBlank())
    }

    @Test
    fun emptyInboxHasNoRows() {
        val s = build(emptyList())
        assertTrue(s.rows.isEmpty())
        assertEquals(0, s.unread)
    }

    @Test
    fun filterReadsOnlyTheChosenAccountsInbox() {
        val mb = MailboxIndex(testMailboxes + mailbox("in2", MailboxRole.Inbox, account = "a2"))
        assertEquals(setOf("in", "in2"), widgetFilter(all, mb).inAny)
        assertEquals(setOf("in2"), widgetFilter(WidgetConfig(accountId = "a2"), mb).inAny)
        assertEquals(false, widgetFilter(all, mb).screened)
    }

    @Test
    fun rowsFitTheHeight() {
        assertEquals(1, rowsFor(androidx.compose.ui.unit.Dp(110f)))
        assertEquals(5, rowsFor(androidx.compose.ui.unit.Dp(270f)))
        assertEquals(WIDGET_MAX_ROWS, rowsFor(androidx.compose.ui.unit.Dp(900f)))
    }
}
