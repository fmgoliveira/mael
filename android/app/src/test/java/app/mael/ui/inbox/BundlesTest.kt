package app.mael.ui.inbox

import app.mael.data.mail.thread
import app.mael.data.proto.Bundle
import app.mael.data.proto.Category
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BundlesTest {
    private val r1 = thread("r1", category = Category.Notifications).copy(bundle = Bundle.Receipts, lastDate = 9)
    private val d1 = thread("d1", category = Category.Notifications).copy(bundle = Bundle.Deliveries, lastDate = 8)
    private val r2 = thread("r2", unread = false, category = Category.Notifications).copy(bundle = Bundle.Receipts, lastDate = 7)
    private val x = thread("x", category = Category.Notifications).copy(lastDate = 6)
    private val person = thread("p", category = Category.People).copy(bundle = Bundle.Receipts, lastDate = 5)
    private val all = listOf(r1, d1, r2, x, person)
    private val open = SmartOptions(collapsed = emptySet())

    private fun shape(o: SmartOptions) = buildEntries(all, o).map {
        when (it) {
            is Entry.BundleRow -> "B:${it.bundle}:${it.count}:${it.unread}"
            is Entry.Thread -> it.thread.id
            is Entry.Header -> "H"
            is Entry.Section -> "S"
            else -> it::class.simpleName
        }
    }

    @Test fun `two or more of a bundle become one row where its newest conversation was`() =
        assertEquals(listOf("H", "B:Receipts:2:1", "d1", "x", "S", "p"), shape(open))

    @Test fun `a single conversation of a bundle stays a normal row`() =
        assertFalse(buildEntries(listOf(r1, d1), open).any { it is Entry.BundleRow })

    @Test fun `people are never bundled`() =
        assertFalse(buildEntries(listOf(person, person.copy(id = "p2")), open).any { it is Entry.BundleRow })

    @Test fun `an opened bundle shows its conversations right after it`() =
        assertEquals(
            listOf("H", "B:Receipts:2:1", "r1", "r2", "d1", "x", "S", "p"),
            shape(open.copy(expandedBundles = setOf("b:receipts"))),
        )

    @Test fun `a switched off bundle is shown as normal rows`() =
        assertEquals(listOf("H", "r1", "d1", "r2", "x", "S", "p"), shape(open.copy(bundlesOff = setOf(Bundle.Receipts))))

    @Test fun `the Notifications tab bundles, other tabs do not`() {
        val tabs = open.copy(mode = SmartInboxMode.Tabs)
        assertTrue(shape(tabs.copy(tab = Category.Notifications)).contains("B:Receipts:2:1"))
        assertFalse(shape(tabs.copy(tab = Category.People)).contains("B:Receipts:2:1"))
    }

    @Test fun `search and saved views stay flat`() =
        assertEquals(listOf("r1", "d1", "r2", "x", "p"), shape(open.copy(mode = SmartInboxMode.Off)))

    @Test fun `the row carries every conversation it holds`() {
        val row = buildEntries(all, open).filterIsInstance<Entry.BundleRow>().single()
        assertEquals(listOf("r1", "r2"), row.ids)
        assertEquals("b:receipts", row.key)
    }
}
