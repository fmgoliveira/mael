package app.mael.ui.format

import app.mael.data.proto.InviteTime
import java.time.ZoneId
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class InviteTimeTest {
    private val lisbon = ZoneId.of("Europe/Lisbon")
    private val uk = Locale.UK

    private fun t(iso: String, zone: String? = null, allDay: Boolean = false) = InviteTime(iso, zone, allDay)

    @Test fun `UTC time is shown in the viewer's zone`() {
        // 5 Dec is winter: Lisbon is UTC+0; New York is UTC-5.
        assertEquals("Thu, Dec 5, 15:00", formatInviteTime(t("2024-12-05T15:00:00Z"), null, lisbon, uk))
        assertEquals("Thu, Dec 5, 10:00", formatInviteTime(t("2024-12-05T15:00:00Z"), null, ZoneId.of("America/New_York"), uk))
    }

    @Test fun `wall-clock time converts from its zone`() {
        val s = t("2024-12-05T15:00:00", "Europe/Berlin")
        val e = t("2024-12-05T16:00:00", "Europe/Berlin")
        assertEquals("Thu, Dec 5, 14:00 – 15:00", formatInviteTime(s, e, lisbon, uk))
    }

    @Test fun `summer time is applied`() {
        // 1 July: Berlin UTC+2, Lisbon UTC+1.
        assertEquals("Mon, Jul 1, 09:00", formatInviteTime(t("2024-07-01T10:00:00", "Europe/Berlin"), null, lisbon, uk))
    }

    @Test fun `a span over midnight shows both days`() {
        val s = t("2024-12-05T23:00:00Z")
        val e = t("2024-12-06T01:00:00Z")
        assertEquals("Thu, Dec 5, 23:00 – Fri, Dec 6, 01:00", formatInviteTime(s, e, lisbon, uk))
    }

    @Test fun `an unknown zone shows the written time`() {
        val s = t("2024-12-05T15:00:00", "W. Europe Standard Time")
        assertNull(inviteInstant(s, lisbon))
        assertEquals("2024-12-05 15:00:00 (W. Europe Standard Time)", formatInviteTime(s, null, lisbon, uk))
    }

    @Test fun `floating time is the viewer's local time`() {
        assertEquals("Thu, Dec 5, 15:00", formatInviteTime(t("2024-12-05T15:00:00"), null, ZoneId.of("Asia/Tokyo"), uk))
    }

    @Test fun `whole days end the day before the exclusive end`() {
        assertEquals("Thu, Dec 5", formatInviteTime(t("2024-12-05", allDay = true), t("2024-12-06", allDay = true), lisbon, uk))
        assertEquals("Thu, Dec 5 – Sat, Dec 7", formatInviteTime(t("2024-12-05", allDay = true), t("2024-12-08", allDay = true), lisbon, uk))
    }

    @Test fun `no start, no text`() {
        assertEquals("", formatInviteTime(null, null, lisbon, uk))
    }

    @Test fun `garbage is unknown`() {
        assertNull(inviteInstant(t("tomorrow"), lisbon))
    }
}
