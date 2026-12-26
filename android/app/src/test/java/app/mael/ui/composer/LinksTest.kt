package app.mael.ui.composer

import java.util.Locale
import java.util.TimeZone
import org.junit.Test
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue

class LinksTest {
    @Test
    fun sizesReadNaturally() {
        assertEquals("1 KB", bytesText(10))
        assertEquals("25.0 MB", bytesText(25L * 1024 * 1024))
        assertEquals("1.5 GB", bytesText(1536L * 1024 * 1024))
    }

    @Test
    fun expiryLabels() {
        assertEquals("1 day", expiryLabel(1))
        assertEquals("14 days", expiryLabel(14))
    }

    @Test
    fun blockEscapesNamesAndUrls() {
        val old = TimeZone.getDefault()
        TimeZone.setDefault(TimeZone.getTimeZone("UTC"))
        try {
            val f = LinkedFile("1", "a<b>&.zip", 30L * 1024 * 1024, "https://m.example/s/abc?x=1&y=2", 1_798_156_800_000)
            val html = linksBlock(listOf(f), Locale.UK)
            assertTrue(html.startsWith("<p>Download link:</p>"))
            assertTrue("a&lt;b&gt;&amp;.zip" in html)
            assertTrue("x=1&amp;y=2" in html)
            assertFalse("<b>" in html)
            assertTrue("25 December 2026" in html)
        } finally {
            TimeZone.setDefault(old)
        }
    }

    @Test
    fun emptyAndPlural() {
        assertEquals("", linksBlock(emptyList()))
        val f = LinkedFile("1", "a", 1, "https://m/s/1", 0)
        assertTrue(linksBlock(listOf(f, f)).startsWith("<p>Download links:</p>"))
    }
}
