package app.mael.ui.inbox

import app.mael.data.mail.thread
import app.mael.data.proto.Address
import app.mael.data.proto.Category
import org.junit.Assert.assertEquals
import org.junit.Test

class SmartInboxTest {
    private val people = thread("p1", category = Category.People)
    private val pinned = thread("pin", pinned = true, category = Category.Newsletters)
    private val news1 = thread("n1", category = Category.Newsletters).copy(participants = listOf(Address("GitHub", "gh@x")))
    private val news2 = thread("n2", unread = false, category = Category.Newsletters).copy(participants = listOf(Address("Revolut", "r@x")))
    private val all = listOf(pinned, news1, people, news2)

    @Test fun `rows put pinned first, folded bundles next, people under an Inbox label`() {
        val out = buildEntries(all, SmartOptions())
        assertEquals(listOf("h:pinned", "pin", "s:newsletters", "sec:inbox", "p1"), out.map { it.key })
        val stack = out[2] as Entry.Stack
        assertEquals("GitHub and Revolut", stack.summary)
        assertEquals(2, stack.count)
        assertEquals(1, stack.unread)
    }

    @Test fun `an unfolded bundle gets a header and its threads`() {
        val out = buildEntries(all, SmartOptions(collapsed = emptySet()))
        assertEquals(listOf("h:pinned", "pin", "h:newsletters", "n1", "n2", "sec:inbox", "p1"), out.map { it.key })
        assertEquals(true, (out[2] as Entry.Header).collapsible)
    }

    @Test fun `pinned folds into one row like the categories`() {
        val out = buildEntries(all, SmartOptions(collapsed = setOf("pinned", "newsletters")))
        assertEquals(listOf("s:pinned", "s:newsletters", "sec:inbox", "p1"), out.map { it.key })
        assertEquals(true, (buildEntries(all, SmartOptions()).first() as Entry.Header).collapsible)
    }

    @Test fun `no Inbox label when nothing is above the people mail`() {
        assertEquals(listOf("p1"), buildEntries(listOf(people), SmartOptions()).map { it.key })
    }

    @Test fun `hidden groups disappear`() {
        val out = buildEntries(all, SmartOptions(hidden = setOf("newsletters", "people")))
        assertEquals(listOf("h:pinned", "pin"), out.map { it.key })
    }

    @Test fun `tabs show pinned and the chosen category`() {
        val out = buildEntries(all, SmartOptions(mode = SmartInboxMode.Tabs, tab = Category.Newsletters))
        assertEquals(listOf("h:pinned", "pin", "n1", "n2"), out.map { it.key })
    }

    @Test fun `off is the plain list`() {
        assertEquals(all.map { it.id }, buildEntries(all, SmartOptions(mode = SmartInboxMode.Off)).map { it.key })
    }

    @Test fun `stack summary counts distinct senders beyond three`() {
        val ts = (1..5).map { thread("t$it").copy(participants = listOf(Address("S$it", "s$it@x"))) }
        assertEquals("S1, S2 and 3 more", stackSummary(ts))
        assertEquals("S1", stackSummary(ts.take(1)))
    }

    // Wednesday 2026-12-09 15:00 in Lisbon.
    private val zone = java.time.ZoneId.of("Europe/Lisbon")
    private val locale = java.util.Locale.UK
    private val now = java.time.ZonedDateTime.of(2026, 12, 9, 15, 0, 0, 0, zone).toInstant()
    private fun at(day: Int, hour: Int = 10) = java.time.ZonedDateTime.of(2026, 12, day, hour, 0, 0, 0, zone).toInstant().toEpochMilli()

    @Test fun `date labels are Today, Yesterday, this week's weekdays, then Before`() {
        val monday = java.time.DayOfWeek.MONDAY
        fun label(ms: Long) = dayLabel(ms, now, zone, locale, monday)
        assertEquals("Today", label(at(9, 1)))
        assertEquals("Yesterday", label(at(8)))
        assertEquals("Monday", label(at(7)))
        assertEquals("Before", label(at(6)))
        assertEquals("Sunday", dayLabel(at(6), now, zone, locale, java.time.DayOfWeek.SUNDAY))
    }

    @Test fun `date labels go in once per run and threads stay in order`() {
        val ts = listOf(
            thread("a", date = at(9)),
            thread("b", date = at(9, 8)),
            thread("c", date = at(8)),
            thread("d", date = at(2)),
        )
        val out = buildEntries(ts, SmartOptions(mode = SmartInboxMode.Off, dates = true, now = now, zone = zone, locale = locale))
        assertEquals(listOf("d:Today", "a", "b", "d:Yesterday", "c", "d:Before", "d"), out.map { it.key })
    }

    private fun ana(id: String, date: Long, name: String, email: String, category: Category = Category.People, labels: List<String> = listOf("in")) =
        thread(id, date = date, category = category, labels = labels).copy(participants = listOf(Address(name, email)))

    @Test fun `a saved view groups by sender in order of the newest thread`() {
        val ts = listOf(ana("1", 9, "Ann", "a@x"), ana("2", 8, "Bob", "b@x"), ana("3", 7, "Ann", "A@x"))
        val out = buildGroupedEntries(ts, app.mael.data.proto.ViewGroup.Sender)
        assertEquals(listOf("g:Sender:a@x", "1", "3", "g:Sender:b@x", "2"), out.map { it.key })
        assertEquals("Ann", (out[0] as Entry.Day).title)
    }

    @Test fun `a saved view groups by category in inbox order`() {
        val ts = listOf(ana("1", 9, "A", "a@x", Category.Newsletters), ana("2", 8, "B", "b@x"), ana("3", 7, "C", "c@x", Category.Newsletters))
        val out = buildGroupedEntries(ts, app.mael.data.proto.ViewGroup.Category)
        assertEquals(listOf("People", "2", "Newsletters", "1", "3"), out.map { (it as? Entry.Day)?.title ?: it.key })
    }

    @Test fun `a saved view groups by label and prefers the ones the person made`() {
        fun box(id: String, name: String, role: app.mael.data.proto.MailboxRole) = id to app.mael.data.proto.Mailbox(id, "a1", name, role, null, 0, 0)
        val boxes = mapOf(box("in", "Inbox", app.mael.data.proto.MailboxRole.Inbox), box("w", "Work", app.mael.data.proto.MailboxRole.Custom))
        val ts = listOf(ana("1", 9, "A", "a@x", labels = listOf("in", "w")), ana("2", 8, "B", "b@x"), ana("3", 7, "C", "c@x", labels = emptyList()))
        val out = buildGroupedEntries(ts, app.mael.data.proto.ViewGroup.Label, boxes)
        assertEquals(listOf("Work", "1", "Inbox", "2", "No label", "3"), out.map { (it as? Entry.Day)?.title ?: it.key })
    }

    @Test fun `a saved view groups by date and names older months`() {
        val ts = listOf(thread("a", date = at(9)), thread("b", date = at(1)), thread("c", date = java.time.ZonedDateTime.of(2025, 3, 3, 10, 0, 0, 0, zone).toInstant().toEpochMilli()))
        val out = buildGroupedEntries(ts, app.mael.data.proto.ViewGroup.Date, now = now, zone = zone, locale = locale)
        assertEquals(listOf("Today", "a", "December", "b", "March 2025", "c"), out.map { (it as? Entry.Day)?.title ?: it.key })
    }

    @Test fun `none keeps a flat list`() {
        assertEquals(listOf("a", "b"), buildGroupedEntries(listOf(thread("a"), thread("b")), app.mael.data.proto.ViewGroup.None).map { it.key })
    }
}
