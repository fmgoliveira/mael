package app.mael.data.reader

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DarkFillTest {
    @Test
    fun darkTextIsLightenedAndLightTextIsLeftAlone() {
        val out = fillDarkGaps("""<a style="font-size:20px;color:#252a35">T</a><p style="color:#ffffff">x</p>""")
        val title = Regex("""color:(#[0-9a-f]{6})""").find(out)!!.groupValues[1]
        assertTrue(luminance(parseCssColor(title)!!) > 0.3)
        assertTrue(out.contains("""style="color:#ffffff""""))
        assertTrue(out.contains("font-size:20px"))
    }

    @Test
    fun paperWhiteWrappersBlendIntoTheAppAndOtherLightFillsDarken() {
        val out = fillDarkGaps("""<table bgcolor="#ffffff" style="background-color:#fff"><tr><td style="background:#f0f0eb !important">x</td></tr></table>""")
        assertTrue(out.contains("""bgcolor="transparent""""))
        assertTrue(out.contains("background-color:transparent"))
        val fill = Regex("""background:(#[0-9a-f]{6}) !important""").find(out)!!.groupValues[1]
        assertTrue(luminance(parseCssColor(fill)!!) < 0.1)
    }

    @Test
    fun gradientsPicturesAndMidTonesAreLeftAlone() {
        val h = """<td style="background:linear-gradient(#fff,#eee)">a</td><td style="background:url(x.png)">b</td><td style="background-color:#7a1fa2">c</td>"""
        assertEquals(h, fillDarkGaps(h))
    }

    @Test
    fun stripPaperDropsWhiteBackgroundsOnly() {
        val out = stripPaper("""<table bgcolor="#ffffff" style="background:#fff"><tr><td style="background-color:#e86a33">x</td></tr></table>""")
        assertTrue(out.contains("bgcolor=\"transparent\""))
        assertTrue(out.contains("background:transparent"))
        assertTrue(out.contains("background-color:#e86a33"))
    }

    @Test
    fun fontColourIsFixedToo() {
        assertFalse(fillDarkGaps("""<font color="#111111">x</font>""").contains("#111111"))
    }

    @Test
    fun colourParsing() {
        assertEquals(0xFFFFFF, parseCssColor("#fff"))
        assertEquals(0x1155CC, parseCssColor("#1155CC"))
        assertEquals(0x0A141E, parseCssColor("rgb(10, 20, 30)"))
        assertEquals(null, parseCssColor("transparent"))
        assertEquals(null, parseCssColor("rgba(0,0,0,0)"))
    }

    @Test
    fun aWidePageIsShrunkToTheViewAndANarrowOneIsNot() {
        assertEquals(1f, fitFor(360, 360), 0f)
        assertEquals(1f, fitFor(361, 360), 0f)
        assertEquals(0.597f, fitFor(600, 360), 0.001f)
        assertEquals(0.4f, fitFor(3000, 360), 0f)
        assertEquals(1f, fitFor(600, 0), 0f)
    }
}
