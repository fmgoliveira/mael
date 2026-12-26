package app.mael.ui.agenda

import app.mael.data.proto.CalendarEvent
import app.mael.data.proto.ConflictRef
import app.mael.data.proto.FreeSlot
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgendaLogicTest {
    private val zone = ZoneId.of("Europe/Lisbon")
    private val uk = Locale.UK

    private fun ms(h: Int, m: Int = 0, dayOffset: Long = 0) =
        ZonedDateTime.of(2027, 1, 12, h, m, 0, 0, zone).plusDays(dayOffset).toInstant().toEpochMilli()

    private fun ev(id: String, start: Long, end: Long, allDay: Boolean = false, tz: String? = null) = CalendarEvent(
        id = id, accountId = "a", calendarId = "c", calendarName = "Cal", color = 1, title = id,
        startMs = start, endMs = end, tz = tz, allDay = allDay,
    )

    @Test fun `today only while something is still to come`() {
        val events = listOf(ev("a", ms(9), ms(10)), ev("b", ms(15), ms(16)), ev("c", ms(10, 0, 1), ms(11, 0, 1)))
        val (today, tomorrow) = agendaFor(events, ms(12), zone)
        assertEquals(listOf("a" to EventState.Past, "b" to EventState.Upcoming), today.timed.map { it.event.id to it.state })
        assertNull(tomorrow)
        val (_, next) = agendaFor(events, ms(17), zone)
        assertEquals(listOf("c"), next?.timed?.map { it.event.id })
    }

    @Test fun `running event and all day on top`() {
        val day = ZonedDateTime.of(2027, 1, 12, 0, 0, 0, 0, ZoneId.of("UTC")).toInstant().toEpochMilli()
        val events = listOf(ev("x", ms(9), ms(11)), ev("ad", day, day + 86_400_000, allDay = true, tz = "UTC"))
        val (today, _) = agendaFor(events, ms(10), zone)
        assertEquals(EventState.Current, today.timed.single().state)
        assertEquals(listOf("ad"), today.allDay.map { it.id })
    }

    @Test fun `all day event stays on its own date in any viewer zone`() {
        val tokyo = ZonedDateTime.of(2027, 1, 12, 0, 0, 0, 0, ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli()
        val e = ev("t", tokyo, tokyo + 86_400_000, allDay = true, tz = "Asia/Tokyo")
        assertTrue(onDay(e, LocalDate.of(2027, 1, 12), zone))
        assertFalse(onDay(e, LocalDate.of(2027, 1, 11), zone))
        assertFalse(onDay(e, LocalDate.of(2027, 1, 13), zone))
    }

    @Test fun `an event across midnight is on both days`() {
        val e = ev("n", ms(23), ms(1, 0, 1))
        assertTrue(onDay(e, LocalDate.of(2027, 1, 12), zone))
        assertTrue(onDay(e, LocalDate.of(2027, 1, 13), zone))
        assertFalse(onDay(e, LocalDate.of(2027, 1, 14), zone))
    }

    @Test fun `conflict line names two and counts the rest`() {
        fun c(t: String, h: Int, allDay: Boolean = false) = ConflictRef(t, ms(h), ms(h + 1), allDay)
        assertEquals("Conflicts with: Planning, 10:00 – 11:00", conflictLine(listOf(c("Planning", 10)), zone, uk))
        assertEquals(
            "Conflicts with: A, 09:00 – 10:00 and B, 10:00 – 11:00 and 2 more",
            conflictLine(listOf(c("A", 9), c("B", 10), c("C", 11), c("D", 12)), zone, uk),
        )
        assertEquals("Conflicts with: Busy, all day", conflictLine(listOf(c("", 0, true)), zone, uk))
    }

    @Test fun `slot text uses the given zone`() {
        val s = ZonedDateTime.of(2027, 1, 12, 10, 0, 0, 0, ZoneId.of("UTC")).toInstant().toEpochMilli()
        assertEquals("Tue 12 Jan, 10:00–10:30", slotText(s, s + 1_800_000, ZoneId.of("Europe/Lisbon"), uk))
        assertEquals("Tue 12 Jan, 19:00–19:30", slotText(s, s + 1_800_000, ZoneId.of("Asia/Tokyo"), uk))
        assertEquals("I'm free at these times (Europe/Lisbon):", availabilityLead("Europe/Lisbon"))
    }

    @Test fun `at most five slots are ticked, one per day first`() {
        fun slot(day: Long, h: Int) = FreeSlot(ms(h, 0, day), ms(h, 30, day))
        val slots = listOf(slot(0, 9), slot(0, 10), slot(0, 11), slot(1, 9), slot(1, 10), slot(2, 9), slot(2, 10), slot(2, 11))
        assertEquals(setOf(0, 1, 3, 4, 5), preselect(slots, zone))
        assertEquals(2, preselect(slots.take(2), zone).size)
        assertTrue(preselect(emptyList(), zone).isEmpty())
    }
}

class EventSheetLogicTest {
    private fun ev(start: Long, end: Long, allDay: Boolean = false) = app.mael.data.proto.CalendarEvent(
        id = "e", accountId = "a", calendarId = "c", calendarName = "Work", color = 1,
        startMs = start, endMs = end, allDay = allDay,
    )
    private val min = 60_000L

    @org.junit.Test fun durations() {
        org.junit.Assert.assertEquals("30 min", durationText(ev(0, 30 * min)))
        org.junit.Assert.assertEquals("1 h", durationText(ev(0, 60 * min)))
        org.junit.Assert.assertEquals("1 h 30 min", durationText(ev(0, 90 * min)))
        org.junit.Assert.assertNull(durationText(ev(0, 24 * 60 * min, allDay = true)))
    }

    @org.junit.Test fun whenTexts() {
        val e = ev(100 * min, 130 * min)
        org.junit.Assert.assertEquals("In 25 min", whenText(e, 75 * min))
        org.junit.Assert.assertEquals("In 1 h 10 min", whenText(e, 30 * min))
        org.junit.Assert.assertEquals("Happening now", whenText(e, 110 * min))
        org.junit.Assert.assertEquals("Ended", whenText(e, 130 * min))
        org.junit.Assert.assertNull(whenText(e, -3 * 24 * 60 * min))
        org.junit.Assert.assertNull(whenText(ev(0, 60 * min, allDay = true), 0))
    }

    @org.junit.Test fun responses() {
        org.junit.Assert.assertNull(responseLabel(app.mael.data.proto.EventResponse.None))
        org.junit.Assert.assertEquals("Maybe", responseLabel(app.mael.data.proto.EventResponse.Tentative))
    }
}
