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
}
