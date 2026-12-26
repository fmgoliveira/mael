package app.mael.ui.inbox

import app.mael.data.proto.Bundle
import app.mael.data.proto.Category
import app.mael.data.proto.ThreadSummary
import java.time.DayOfWeek
import java.time.Instant
import java.time.ZoneId
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.time.temporal.WeekFields
import java.util.Locale

// Port of web/src/lib/store/smart.ts: the Smart Inbox as a flat list of entries.

/** How the Smart Inbox shows categories (synced setting `smartInbox`). */
enum class SmartInboxMode { Rows, Tabs, Off }

/** Pinned or a category. */
enum class Group(val title: String, val category: Category?) {
    Pinned("Pinned", null),
    People("People", Category.People),
    Invitations("Invitations", Category.Invitations),
    Notifications("Notifications", Category.Notifications),
    Newsletters("Newsletters", Category.Newsletters),
    ;

    /** The synced key used in `collapsedGroups` / `hiddenGroups`. */
    val key: String get() = name.lowercase()
    /** Every bundle folds into one row, Pinned included (web PR #78). */
    val collapsible: Boolean get() = this != People

    companion object {
        fun of(c: Category) = entries.first { it.category == c }
    }
}

/** One item of the list. */
sealed interface Entry {
    val key: String

    data class Header(
        val group: Group,
        val count: Int,
        val unread: Int,
        val collapsible: Boolean,
        val collapsed: Boolean,
    ) : Entry {
        override val key = "h:${group.key}"
    }

    /** A folded category: one summary row ("GitHub, Revolut and 11 more"). */
    data class Stack(val group: Group, val summary: String, val count: Int, val unread: Int, val ids: List<String>) : Entry {
        override val key = "s:${group.key}"
    }

    /** Two or more automated conversations of one bundle: one row (web `bundle`). The key doubles as the row id. */
    data class BundleRow(
        val bundle: Bundle,
        val summary: String,
        val count: Int,
        val unread: Int,
        val date: Long,
        val expanded: Boolean,
        val ids: List<String>,
    ) : Entry {
        override val key = "b:${bundle.name.lowercase()}"
    }

    /** The "Inbox" label between the bundles and the people mail below them. */
    data class Section(val title: String) : Entry {
        override val key = "sec:${title.lowercase()}"
    }

    /** A small date label ("Today", "Yesterday", "Monday", "Before") above the mail it covers (web `day`). */
    data class Day(val title: String) : Entry {
        override val key = "d:$title"
    }

    data class Thread(val thread: ThreadSummary) : Entry {
        override val key: String = thread.id
    }
}

data class SmartOptions(
    val mode: SmartInboxMode = SmartInboxMode.Rows,
    val collapsed: Set<String> = setOf("invitations", "notifications", "newsletters"),
    val hidden: Set<String> = emptySet(),
    val tab: Category = Category.People,
    /** Put date labels between the dated threads. */
    val dates: Boolean = false,
    /** Bundles the user switched off: their conversations stay normal rows. */
    val bundlesOff: Set<Bundle> = emptySet(),
    /** Bundle row keys (`b:receipts`) currently opened. */
    val expandedBundles: Set<String> = emptySet(),
    val now: Instant = Instant.now(),
    val zone: ZoneId = ZoneId.systemDefault(),
    val locale: Locale = Locale.getDefault(),
)

/**
 * The date section of [epochMs] in local time: Today, Yesterday, the weekday name for earlier days of this week
 * (the week starts on [weekStart]), else "Before". Mirrors web `dayLabel`.
 */
fun dayLabel(epochMs: Long, now: Instant, zone: ZoneId, locale: Locale, weekStart: DayOfWeek): String {
    val today = now.atZone(zone).toLocalDate()
    val day = Instant.ofEpochMilli(epochMs).atZone(zone).toLocalDate()
    val diff = ChronoUnit.DAYS.between(day, today)
    if (diff <= 0) return "Today"
    if (diff == 1L) return "Yesterday"
    val sinceWeekStart = Math.floorMod(today.dayOfWeek.value - weekStart.value, 7)
    return if (diff <= sinceWeekStart) day.dayOfWeek.getDisplayName(TextStyle.FULL, locale) else "Before"
}

/** A bundle needs at least this many conversations to become a row. */
const val BUNDLE_MIN = 2

/** The conversations of each bundle that has enough of them and is switched on, newest first. */
private fun bundleGroups(list: List<ThreadSummary>, o: SmartOptions): Map<Bundle, List<ThreadSummary>> =
    list.filter { it.bundle != null && it.bundle !in o.bundlesOff }
        .groupBy { it.bundle!! }
        .filterValues { it.size >= BUNDLE_MIN }

private fun pushThreads(out: MutableList<Entry>, list: List<ThreadSummary>, o: SmartOptions, bundled: Boolean = false) {
    val weekStart = WeekFields.of(o.locale).firstDayOfWeek
    val groups = if (bundled) bundleGroups(list, o) else emptyMap()
    val placed = HashSet<Bundle>()
    var last = ""
    for (t in list) {
        val b = t.bundle?.takeIf { it in groups }
        if (b != null && b in placed) continue
        if (o.dates) {
            val label = dayLabel(t.lastDate, o.now, o.zone, o.locale, weekStart)
            if (label != last) out += Entry.Day(label)
            last = label
        }
        if (b == null) {
            out += Entry.Thread(t)
            continue
        }
        // The bundle sits where its newest conversation would; opened, its conversations follow.
        placed += b
        val members = groups.getValue(b)
        val row = Entry.BundleRow(b, stackSummary(members), members.size, members.count { it.unread }, members.first().lastDate, false, members.map { it.id })
        val expanded = row.key in o.expandedBundles
        out += row.copy(expanded = expanded)
        if (expanded) members.forEach { out += Entry.Thread(it) }
    }
}

/** "GitHub, Revolut and 11 more" from the first participants of the newest threads. */
fun stackSummary(threads: List<ThreadSummary>): String {
    val names = mutableListOf<String>()
    for (t in threads) {
        val p = t.participants.firstOrNull()
        val name = (p?.name?.takeIf { it.isNotBlank() } ?: p?.email ?: "Unknown").trim()
        if (name !in names) names += name
        if (names.size == 3) break
    }
    val total = threads.map { it.participants.firstOrNull()?.email ?: it.id }.toSet().size
    if (total <= names.size) {
        return if (names.size > 1) names.dropLast(1).joinToString(", ") + " and " + names.last() else names.firstOrNull().orEmpty()
    }
    val shown = names.take(2)
    return "${shown.joinToString(", ")} and ${total - shown.size} more"
}

/** The flat list for a Smart Inbox view; [threads] already sorted newest first. */
fun buildEntries(threads: List<ThreadSummary>, o: SmartOptions): List<Entry> {
    if (o.mode == SmartInboxMode.Off) return mutableListOf<Entry>().also { pushThreads(it, threads, o) }
    val pinned = mutableListOf<ThreadSummary>()
    val byCat = HashMap<Category, MutableList<ThreadSummary>>()
    for (t in threads) {
        if (t.pinned) pinned += t else byCat.getOrPut(t.category) { mutableListOf() } += t
    }
    val out = mutableListOf<Entry>()
    if (o.mode == SmartInboxMode.Tabs) {
        pushGroup(out, Group.Pinned, pinned, o, header = false)
        pushThreads(out, byCat[o.tab].orEmpty(), o, bundled = o.tab == Category.Notifications)
        return out
    }
    pushGroup(out, Group.Pinned, pinned, o, header = false)
    for (g in listOf(Group.Invitations, Group.Notifications, Group.Newsletters)) {
        if (g.key in o.hidden) continue
        pushGroup(out, g, byCat[g.category].orEmpty(), o, header = true)
    }
    if (Group.People.key !in o.hidden) {
        val people = byCat[Category.People].orEmpty()
        // The date labels double as the divider under the bundles.
        if (people.isNotEmpty() && out.isNotEmpty() && !o.dates) out += Entry.Section("Inbox")
        pushThreads(out, people, o)
    }
    return out
}

private fun pushGroup(out: MutableList<Entry>, group: Group, list: List<ThreadSummary>, o: SmartOptions, header: Boolean) {
    if (list.isEmpty()) return
    val unread = list.count { it.unread }
    val collapsed = group.collapsible && group.key in o.collapsed
    if ((header || group == Group.Pinned) && !collapsed) {
        out += Entry.Header(group, list.size, unread, group.collapsible, collapsed)
    }
    if (collapsed) {
        out += Entry.Stack(group, stackSummary(list), list.size, unread, list.map { it.id })
        return
    }
    pushThreads(out, list, o.copy(dates = false), bundled = group == Group.Notifications)
}
