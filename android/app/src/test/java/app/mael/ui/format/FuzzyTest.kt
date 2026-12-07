package app.mael.ui.format

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FuzzyTest {
    @Test fun `a subsequence matches and anything else does not`() {
        assertTrue(fuzzyScore("wk", "Work") != null)
        assertNull(fuzzyScore("kw", "Work"))
        assertEquals(0.0, fuzzyScore("  ", "Work"))
    }

    @Test fun `prefixes and word starts rank first, ties keep their order`() {
        val names = listOf("Archive", "Receipts/Work", "Work", "Network")
        assertEquals(listOf("Work", "Receipts/Work", "Network"), fuzzyFilter("work", names) { it })
        assertEquals(names, fuzzyFilter("", names) { it })
    }
}
