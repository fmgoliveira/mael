package app.mael.ui.format

import app.mael.data.mail.thread
import app.mael.data.proto.Address
import java.time.ZoneId
import java.time.ZonedDateTime
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FormatTest {
    private val zone = ZoneId.of("Europe/Lisbon")

    // Wednesday 10 June 2026, 10:00.
    private val now = ZonedDateTime.of(2026, 6, 10, 10, 0, 0, 0, zone)
    private fun ms(y: Int, m: Int, d: Int, h: Int = 9) = ZonedDateTime.of(y, m, d, h, 30, 0, 0, zone).toInstant().toEpochMilli()

    @Test fun `list time by age`() {
        val l = Locale.UK
        assertEquals("09:30", listTime(ms(2026, 6, 10), now, l))
        assertEquals("Mon", listTime(ms(2026, 6, 8), now, l))
        assertEquals("1 Jun", listTime(ms(2026, 6, 1), now, l))
        assertEquals("1 Jun 2025", listTime(ms(2025, 6, 1), now, l))
    }

    @Test fun `when text`() {
        val l = Locale.UK
        assertEquals("Today, 18:30", whenText(ms(2026, 6, 10, 18), now, l))
        assertEquals("Tomorrow, 08:30", whenText(ms(2026, 6, 11, 8), now, l))
        assertEquals("Sat 13 Jun, 09:30", whenText(ms(2026, 6, 13), now, l))
    }

    @Test fun `names and initials`() {
        assertEquals("ana", displayName(Address(null, "ana@example.com")))
        assertEquals("AR", initials(Address("Ana Ribeiro", "ana@example.com")))
        assertEquals("BO", initials(Address(null, "bob@example.com")))
    }

    @Test fun `sender text skips own addresses`() {
        val t = thread("t").copy(participants = listOf(Address("Me", "me@x"), Address("Ana Ribeiro", "a@x"), Address("Bo Li", "b@x")))
        assertEquals("Ana, Bo", senderText(t, setOf("me@x")))
        assertEquals("Ana Ribeiro", senderText(t.copy(participants = t.participants.take(2)), setOf("me@x")))
    }

    @Test fun `hue matches the web hash and is never gray`() {
        // Same 31-hash as web/src/lib/format.ts; "a" -> 97 % 8 = 1 -> index 2 (orange).
        assertEquals(Hue.Orange, hueFor("a"))
        for (e in listOf("x@y", "ana@example.com", "")) assertFalse(hueFor(e) == Hue.Gray)
    }

    @Test fun `presets on a Wednesday morning`() {
        val p = presets(now, snooze = true)
        assertEquals(listOf("later", "tomorrow", "weekend", "monday", "month"), p.map { it.id })
        assertEquals(ms(2026, 6, 13, 9) - 30 * 60_000, p[2].at)
        assertTrue(p.zipWithNext().all { (a, b) -> a.at < b.at })
    }

    @Test fun `no weekend or later today when they do not apply`() {
        val saturdayEvening = ZonedDateTime.of(2026, 6, 13, 17, 30, 0, 0, zone)
        assertEquals(listOf("tomorrow", "monday", "month"), presets(saturdayEvening, snooze = true).map { it.id })
        assertEquals(listOf("tomorrow", "monday"), presets(saturdayEvening, snooze = false).map { it.id })
    }
}
