package app.mael.ui.format

import app.mael.data.proto.Address
import app.mael.data.proto.ThreadSummary
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.temporal.ChronoUnit
import java.util.Locale

// Port of web/src/lib/format.ts and schedule.ts: the same text on every client.

private val formatters = java.util.concurrent.ConcurrentHashMap<Pair<String, Locale>, DateTimeFormatter>()

/** Formatters are costly to build and a list builds one per row, so each pattern is built once per locale. */
private fun formatter(pattern: String?, locale: Locale): DateTimeFormatter =
    formatters.getOrPut((pattern ?: "") to locale) {
        if (pattern == null) DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale)
        else DateTimeFormatter.ofPattern(pattern, locale)
    }

/** List time: clock today, weekday this week, "12 Mar" this year, else with the year. */
fun listTime(epochMs: Long, now: ZonedDateTime = ZonedDateTime.now(), locale: Locale = Locale.getDefault()): String {
    val d = Instant.ofEpochMilli(epochMs).atZone(now.zone)
    val today = now.toLocalDate()
    val day = d.toLocalDate()
    return when {
        !day.isBefore(today) -> d.format(formatter(null, locale))
        !day.isBefore(today.minusDays(6)) -> d.format(formatter("EEE", locale))
        day.year == today.year -> d.format(formatter("d MMM", locale))
        else -> d.format(formatter("d MMM yyyy", locale))
    }
}

/** Full date for message headers. */
fun fullTime(epochMs: Long, zone: ZoneId = ZoneId.systemDefault(), locale: Locale = Locale.getDefault()): String =
    Instant.ofEpochMilli(epochMs).atZone(zone)
        .format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT).withLocale(locale))

/** "Today, 08:00", "Tomorrow, 08:00", "Mon 9 Dec, 08:00": how a snooze or send time is shown. */
fun whenText(epochMs: Long, now: ZonedDateTime = ZonedDateTime.now(), locale: Locale = Locale.getDefault()): String {
    val d = Instant.ofEpochMilli(epochMs).atZone(now.zone)
    val time = d.format(formatter(null, locale))
    val diff = ChronoUnit.DAYS.between(now.toLocalDate(), d.toLocalDate())
    return when {
        diff == 0L -> "Today, $time"
        diff == 1L -> "Tomorrow, $time"
        else -> {
            val pattern = buildString {
                if (diff in 1..6) append("EEE ")
                append("d MMM")
                if (d.year != now.year) append(" yyyy")
            }
            "${d.format(formatter(pattern, locale))}, $time"
        }
    }
}

fun displayName(a: Address?): String {
    if (a == null) return "Unknown"
    return a.name?.trim()?.takeIf { it.isNotEmpty() } ?: a.email.substringBefore('@').ifEmpty { a.email }
}

/** "Ada, Grace" sender text for a row, leaving out the user's own addresses where possible. */
fun senderText(t: ThreadSummary, own: Set<String>): String {
    val others = t.participants.filter { it.email.lowercase() !in own }
    val list = others.ifEmpty { t.participants }
    if (list.size == 1) return displayName(list[0])
    val names = list.take(2).map { displayName(it).split(' ')[0] }
    return names.joinToString(", ") + if (list.size > 2) " +${list.size - 2}" else ""
}

fun initials(a: Address?): String {
    val name = displayName(a)
    val parts = name.split(Regex("[\\s._-]+")).filter { it.isNotEmpty() }
    val letters = if (parts.size > 1) "${parts[0][0]}${parts[1][0]}" else name.take(2)
    return letters.uppercase()
}

/** Label hues in token order (`label-<hue>-bg` / `-ink`). */
enum class Hue { Gray, Brown, Orange, Yellow, Green, Blue, Purple, Pink, Red }

/** A stable label colour for an address; never gray, so avatars are never dull. Same hash as the web. */
fun hueFor(email: String): Hue {
    var h = 0L
    for (c in email) h = (h * 31 + c.code) and 0xFFFFFFFFL
    return Hue.entries[1 + (h % (Hue.entries.size - 1)).toInt()]
}

fun formatBytes(n: Long): String = when {
    n < 1024 -> "$n B"
    n < 1024 * 1024 -> "${Math.round(n / 1024.0)} KB"
    else -> String.format(Locale.ROOT, "%.1f MB", n / 1024.0 / 1024.0)
}

/** A quick time choice for snoozing or sending later. */
data class Preset(val id: String, val label: String, val at: Long)

/**
 * Quick choices, soonest first. "Later today" only when it is more than an hour away; "This
 * weekend" only on weekdays and only for snoozing. Same rules as the web.
 */
fun presets(now: ZonedDateTime, snooze: Boolean): List<Preset> {
    fun at(date: LocalDate, hour: Int) = date.atTime(hour, 0).atZone(now.zone).toInstant().toEpochMilli()
    val today = now.toLocalDate()
    val out = mutableListOf<Preset>()
    val evening = at(today, 18)
    if (evening - now.toInstant().toEpochMilli() > 3_600_000) {
        out += Preset("later", if (snooze) "Later today" else "This evening", evening)
    }
    out += Preset("tomorrow", "Tomorrow morning", at(today.plusDays(1), 8))
    val dow = now.dayOfWeek.value // Monday = 1 … Sunday = 7
    if (snooze && dow in 1..5) out += Preset("weekend", "This weekend", at(today.plusDays((6 - dow).toLong()), 9))
    out += Preset("monday", "Next week", at(today.plusDays((8 - dow).toLong()), 8))
    if (snooze) out += Preset("month", "In a month", at(today.plusMonths(1).withDayOfMonth(1), 8))
    return out.distinctBy { it.at }.sortedBy { it.at }
}
