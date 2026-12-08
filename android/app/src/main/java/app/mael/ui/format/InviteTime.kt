package app.mael.ui.format

import app.mael.data.proto.InviteTime
import java.time.DateTimeException
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

// Port of web/src/lib/mail/invite.ts.

private val IsoPattern = Regex("""^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}):(\d{2})(Z)?)?$""")

/**
 * The moment an invitation time refers to, in [viewer]'s zone, or null when it cannot be known: a zone
 * name java.time does not know (Outlook sends Windows names like "W. Europe Standard Time"). A time
 * ending in `Z` is UTC; otherwise it is wall-clock time in its `time_zone`. Floating times (no zone)
 * and whole days are read as the viewer's local time.
 */
fun inviteInstant(t: InviteTime, viewer: ZoneId = ZoneId.systemDefault()): ZonedDateTime? {
    val m = IsoPattern.matchEntire(t.iso) ?: return null
    val g = m.groupValues
    val date = runCatching { LocalDate.of(g[1].toInt(), g[2].toInt(), g[3].toInt()) }.getOrNull() ?: return null
    val wall = if (g[4].isEmpty()) {
        date.atStartOfDay()
    } else {
        runCatching { LocalDateTime.of(date, java.time.LocalTime.of(g[4].toInt(), g[5].toInt(), g[6].toInt())) }.getOrNull() ?: return null
    }
    if (g[7].isNotEmpty()) return wall.atZone(ZoneOffset.UTC).withZoneSameInstant(viewer)
    if (t.allDay || t.timeZone.isNullOrBlank()) return wall.atZone(viewer)
    val zone = try {
        ZoneId.of(t.timeZone)
    } catch (_: DateTimeException) {
        return null
    }
    return wall.atZone(zone).withZoneSameInstant(viewer)
}

/**
 * "Thu, Dec 5, 15:00 – 16:00" in the viewer's zone (time in the locale's short style), or the written
 * wall-clock text with its zone name when the zone is unknown. Empty without a start.
 */
fun formatInviteTime(
    start: InviteTime?,
    end: InviteTime?,
    viewer: ZoneId = ZoneId.systemDefault(),
    locale: Locale = Locale.getDefault(),
): String {
    if (start == null) return ""
    val a = inviteInstant(start, viewer)
        ?: return "${start.iso.replace("T", " ").replace("Z", " UTC")} (${start.timeZone ?: ""})"
    val b = end?.let { inviteInstant(it, viewer) }
    val day = DateTimeFormatter.ofPattern("EEE, MMM d", locale)
    if (start.allDay) {
        // The end of a whole-day event is exclusive: a one-day event ends the next midnight.
        val last = b?.toLocalDate()?.minusDays(1)?.takeIf { it.isAfter(a.toLocalDate()) }
        return if (last != null) "${a.format(day)} – ${last.format(day)}" else a.format(day)
    }
    val time = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale)
    if (b == null) return "${a.format(day)}, ${a.format(time)}"
    return if (a.toLocalDate() == b.toLocalDate()) {
        "${a.format(day)}, ${a.format(time)} – ${b.format(time)}"
    } else {
        "${a.format(day)}, ${a.format(time)} – ${b.format(day)}, ${b.format(time)}"
    }
}
