package app.mael.data.settings

import java.time.Instant
import java.time.ZoneId
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull

// Port of web/src/lib/notify/policy.ts and settings.ts. The server (`mael-push::policy`) decides which
// new mail sends a push; these are the synced settings it reads, and how the settings page changes them.

/** A weekly do-not-disturb window in the person's local time (`notify.quiet`). */
data class QuietHours(
    val enabled: Boolean = false,
    /** Minutes after local midnight. */
    val startMin: Int = 22 * 60,
    val endMin: Int = 7 * 60,
    /** Days the window starts on, 0 = Monday … 6 = Sunday. Empty means every day. */
    val days: List<Int> = emptyList(),
    /** Local time minus UTC, in minutes; the server has no zone database, so clients keep it current. */
    val utcOffsetMin: Int = 0,
) {
    /** Whether the window starts on [day] (0 = Monday). */
    fun dayOn(day: Int): Boolean = days.isEmpty() || day in days

    /** The synced value. */
    fun toJson(): JsonObject = JsonObject(
        mapOf(
            "enabled" to JsonPrimitive(enabled),
            "start_min" to JsonPrimitive(startMin),
            "end_min" to JsonPrimitive(endMin),
            "days" to JsonArray(days.map(::JsonPrimitive)),
            "utc_offset_min" to JsonPrimitive(utcOffsetMin),
        ),
    )

    companion object {
        /** Reads `notify.quiet`; missing or malformed fields fall back to the defaults. Null when not an object. */
        fun from(e: JsonElement?): QuietHours? {
            val o = e as? JsonObject ?: return null
            val d = QuietHours()
            fun int(k: String) = (o[k] as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull?.toInt()
            return QuietHours(
                enabled = (o["enabled"] as? JsonPrimitive)?.booleanOrNull == true,
                startMin = int("start_min") ?: d.startMin,
                endMin = int("end_min") ?: d.endMin,
                days = (o["days"] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.takeIf { p -> !p.isString }?.doubleOrNull?.toInt() } ?: emptyList(),
                utcOffsetMin = int("utc_offset_min") ?: 0,
            )
        }
    }
}

/** What may notify, as the synced settings say. */
data class NotifyPolicy(
    val categories: List<String> = DEFAULT_CATEGORIES,
    val mutedAccounts: List<String> = emptyList(),
    /** Lower-cased addresses that always notify. */
    val vips: List<String> = emptyList(),
    /** Null when never set: quiet hours are off. */
    val quiet: QuietHours? = null,
) {
    /** The page's quiet hours: the stored ones, else the defaults (off, 22:00–07:00). */
    val quietOrDefault: QuietHours get() = quiet ?: QuietHours()

    /** `notify.categories` with [category] turned on or off, in the page's order. */
    fun withCategory(category: String, on: Boolean): JsonArray =
        strings(ALL_CATEGORIES.filter { if (it == category) on else it in categories })

    /** `notify.muted_accounts` with [accountId] notifying ([on]) or muted. */
    fun withAccount(accountId: String, on: Boolean): JsonArray {
        val others = mutedAccounts.filter { it != accountId }
        return strings(if (on) others else others + accountId)
    }

    /** `notify.vips` with [email] added (lower-cased, once). */
    fun withVip(email: String): JsonArray {
        val e = email.trim().lowercase()
        return strings(if (e in vips) vips else vips + e)
    }

    /** `notify.vips` without [email]. */
    fun withoutVip(email: String): JsonArray = strings(vips.filter { it != email })

    companion object {
        const val CATEGORIES = "notify.categories"
        const val MUTED_ACCOUNTS = "notify.muted_accounts"
        const val VIPS = "notify.vips"
        const val QUIET = "notify.quiet"

        val DEFAULT_CATEGORIES = listOf("people", "invitations")

        /** Categories in the order the settings page lists them. */
        val ALL_CATEGORIES = listOf("people", "invitations", "notifications", "newsletters")

        /** Reads the policy from the synced settings; malformed values fall back to the defaults. */
        fun from(map: Map<String, JsonElement>): NotifyPolicy = NotifyPolicy(
            categories = map[CATEGORIES].stringList() ?: DEFAULT_CATEGORIES,
            mutedAccounts = map[MUTED_ACCOUNTS].stringList() ?: emptyList(),
            vips = (map[VIPS].stringList() ?: emptyList()).map { it.trim().lowercase() },
            quiet = QuietHours.from(map[QUIET]),
        )

        /** A list of strings, or null when [this] is not an array of strings only. */
        private fun JsonElement?.stringList(): List<String>? {
            val a = this as? JsonArray ?: return null
            return a.map { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content ?: return null }
        }

        private fun strings(list: List<String>) = JsonArray(list.map(::JsonPrimitive))
    }
}

/** A VIP address as typed, lower-cased, or null when it is not an email address (web `addVip`). */
fun normalizeVip(input: String): String? {
    val e = input.trim().lowercase()
    return e.takeIf { Regex("""^[^\s@<>,"]+@[^\s@<>,"]+$""").matches(it) }
}

/**
 * Quiet hours with day [day] (0 = Monday) flipped. Every day selected is stored as "every day" (an empty
 * list), so a new day added later in the week is never left out.
 */
fun QuietHours.toggleDay(day: Int): QuietHours {
    val current = days.ifEmpty { (0..6).toList() }
    val next = if (day in current) current - day else (current + day).sorted()
    return copy(days = if (next.size == 7) emptyList() else next)
}

/** This device's offset from UTC in minutes (positive east of Greenwich) at [at]. */
fun localOffsetMin(zone: ZoneId = ZoneId.systemDefault(), at: Instant = Instant.now()): Int =
    zone.rules.getOffset(at).totalSeconds / 60

/**
 * The `notify.quiet` value to write when this device's offset has moved (daylight saving, travel), or
 * null when nothing needs writing: no quiet hours stored, or the stored offset is current.
 */
fun quietOffsetRefresh(quiet: QuietHours?, offsetMin: Int): JsonObject? =
    quiet?.takeIf { it.utcOffsetMin != offsetMin }?.copy(utcOffsetMin = offsetMin)?.toJson()
