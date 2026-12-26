package app.mael.ui.agenda

import app.mael.data.proto.CalendarEvent
import app.mael.data.proto.ConflictRef
import app.mael.data.proto.FreeSlot
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

// Pure helpers of the agenda and "Insert availability" (web `calendar/time.ts`, `conflicts.ts`,
// `availability.ts`): same rules, no clock and no UI, so they can be unit tested.

enum class EventState { Past, Current, Upcoming }

data class TimedEvent(val event: CalendarEvent, val state: EventState)

/** One day of the agenda: all-day events first, then the timed ones in order. */
data class AgendaDay(val day: LocalDate, val allDay: List<CalendarEvent>, val timed: List<TimedEvent>) {
    val isEmpty get() = allDay.isEmpty() && timed.isEmpty()
}

/** The date of an instant in [zone] (UTC when the event names no zone or an unknown one). */
private fun dateIn(ms: Long, zone: String?): LocalDate {
    val z = runCatching { ZoneId.of(zone ?: "UTC") }.getOrDefault(ZoneId.of("UTC"))
    return Instant.ofEpochMilli(ms).atZone(z).toLocalDate()
}

/** Whether [e] is on the local day [day]. All-day events are placed by their date, never shifted by a zone. */
fun onDay(e: CalendarEvent, day: LocalDate, zone: ZoneId): Boolean {
    if (e.allDay) {
        // The end is exclusive: a one-day event ends at the next midnight.
        return !dateIn(e.startMs, e.tz).isAfter(day) && day.isBefore(dateIn(e.endMs, e.tz))
    }
    val from = day.atStartOfDay(zone).toInstant().toEpochMilli()
    val to = day.plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
    return e.startMs < to && e.endMs > from
}

private fun dayOf(events: List<CalendarEvent>, day: LocalDate, now: Long, zone: ZoneId): AgendaDay {
    val here = events.filter { onDay(it, day, zone) }
    return AgendaDay(
        day,
        allDay = here.filter { it.allDay },
        timed = here.filter { !it.allDay }
            .sortedWith(compareBy({ it.startMs }, { it.endMs }))
            .map { TimedEvent(it, if (it.endMs <= now) EventState.Past else if (it.startMs <= now) EventState.Current else EventState.Upcoming) },
    )
}

/**
 * Today, and tomorrow once today has nothing left (every timed event is over, or there are none);
 * `second` is null while today still has something to come.
 */
fun agendaFor(events: List<CalendarEvent>, nowMs: Long, zone: ZoneId): Pair<AgendaDay, AgendaDay?> {
    val today = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate()
    val first = dayOf(events, today, nowMs, zone)
    val over = first.timed.all { it.state == EventState.Past }
    return first to if (over) dayOf(events, today.plusDays(1), nowMs, zone) else null
}

private fun hm(locale: Locale, zone: ZoneId) = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale).withZone(zone)

/** "10:00 – 11:00", or "All day". */
fun timeRange(e: CalendarEvent, zone: ZoneId, locale: Locale = Locale.getDefault()): String {
    if (e.allDay) return "All day"
    val f = hm(locale, zone)
    return "${f.format(Instant.ofEpochMilli(e.startMs))} – ${f.format(Instant.ofEpochMilli(e.endMs))}"
}

private const val MAX_NAMED = 2

/** "Conflicts with: Planning, 10:00 – 11:00 and Lunch, 12:00 – 13:00 and 1 more". */
fun conflictLine(list: List<ConflictRef>, zone: ZoneId, locale: Locale = Locale.getDefault()): String {
    val f = hm(locale, zone)
    fun one(c: ConflictRef): String {
        val title = c.title.trim().ifEmpty { "Busy" }
        return if (c.allDay) "$title, all day" else "$title, ${f.format(Instant.ofEpochMilli(c.startMs))} – ${f.format(Instant.ofEpochMilli(c.endMs))}"
    }
    val shown = list.take(MAX_NAMED).map(::one)
    val more = list.size - shown.size
    return "Conflicts with: ${shown.joinToString(" and ")}${if (more > 0) " and $more more" else ""}"
}

/** "Tue 6 Jan, 10:00–10:30" in [zone]. */
fun slotText(startMs: Long, endMs: Long, zone: ZoneId, locale: Locale = Locale.getDefault()): String {
    val day = DateTimeFormatter.ofPattern("EEE d MMM", locale).withZone(zone).format(Instant.ofEpochMilli(startMs))
    val f = hm(locale, zone)
    return "$day, ${f.format(Instant.ofEpochMilli(startMs))}–${f.format(Instant.ofEpochMilli(endMs))}"
}

/** The lead line of the inserted text: the zone is always named. */
fun availabilityLead(zoneName: String) = "I'm free at these times ($zoneName):"

/** Which slots start out ticked: at most [n], spread over the days (first slot of each day, then second, …). */
fun preselect(slots: List<FreeSlot>, zone: ZoneId, n: Int = 5): Set<Int> {
    val byDay = LinkedHashMap<LocalDate, MutableList<Int>>()
    slots.forEachIndexed { i, s -> byDay.getOrPut(Instant.ofEpochMilli(s.startMs).atZone(zone).toLocalDate()) { mutableListOf() }.add(i) }
    val out = LinkedHashSet<Int>()
    var round = 0
    while (out.size < n) {
        var any = false
        for (list in byDay.values) {
            val i = list.getOrNull(round) ?: continue
            any = true
            if (out.size < n) out.add(i)
        }
        if (!any) break
        round++
    }
    return out
}

/** "30 min", "1 h", "1 h 30 min"; null for all-day events. */
fun durationText(e: CalendarEvent): String? {
    if (e.allDay) return null
    val min = ((e.endMs - e.startMs) / 60_000).toInt().coerceAtLeast(0)
    if (min < 60) return "$min min"
    val h = min / 60
    val m = min % 60
    return if (m == 0) "$h h" else "$h h $m min"
}

/** "Happening now", "Ended", "In 25 min" or "In 2 h 10 min"; null for all-day events and for later days. */
fun whenText(e: CalendarEvent, now: Long): String? {
    if (e.allDay) return null
    if (now >= e.endMs) return "Ended"
    if (now >= e.startMs) return "Happening now"
    val min = ((e.startMs - now + 59_999) / 60_000).toInt()
    if (min >= 24 * 60) return null
    if (min < 60) return "In $min min"
    val h = min / 60
    val m = min % 60
    return if (m == 0) "In $h h" else "In $h h $m min"
}

/** The person's answer to the invitation as a word; null when there is none to show. */
fun responseLabel(r: app.mael.data.proto.EventResponse): String? = when (r) {
    app.mael.data.proto.EventResponse.Accepted -> "Accepted"
    app.mael.data.proto.EventResponse.Tentative -> "Maybe"
    app.mael.data.proto.EventResponse.Declined -> "Declined"
    app.mael.data.proto.EventResponse.NeedsAction -> "Not answered"
    app.mael.data.proto.EventResponse.None -> null
}
