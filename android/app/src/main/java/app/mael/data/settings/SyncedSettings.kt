package app.mael.data.settings

import app.mael.data.proto.Bundle
import app.mael.data.proto.Setting
import app.mael.ui.inbox.SmartInboxMode
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull

/** How a conversation becomes read (synced `markRead`). */
enum class MarkReadMode { Immediately, Delay, Manual }

/**
 * Settings that follow the person to every device (the web's `SYNCED` list, same keys and
 * defaults). Read from the synced `settings` rows; changed with a `set_setting` op.
 */
data class SyncedSettings(
    val smartInbox: SmartInboxMode = SmartInboxMode.Rows,
    val collapsedGroups: Set<String> = setOf("invitations", "notifications", "newsletters"),
    val hiddenGroups: Set<String> = emptySet(),
    val markRead: MarkReadMode = MarkReadMode.Delay,
    val trustedImageSenders: Set<String> = emptySet(),
    val signatureAbove: Boolean = true,
    val signatureDelimiter: Boolean = false,
    val darkMail: Boolean = false,
    /** Pre-send checks (#119): forgotten attachment, wrong account, unusual recipient. */
    val presendAttachment: Boolean = true,
    val presendAccount: Boolean = true,
    val presendRecipient: Boolean = true,
    /** Offer a download link above this many MB of attachments, and how long a new link works (#120). */
    val shareThresholdMb: Int = 20,
    val shareExpiryDays: Int = 14,
    /** Seconds a sent message can be taken back (server preference, default 10). */
    val undoSeconds: Int = 10,
    /** Accounts whose Gatekeeper holds mail from new senders (server preference `gatekeeper.<account>`). */
    val gatekeeper: Set<String> = emptySet(),
    /** Where mail from blocked senders goes (server preference `gatekeeper.block_action`). */
    val blockToTrash: Boolean = false,
    /** Categories that may notify (server preference `notify.categories`); null means the server's default. */
    val notifyCategories: Set<String>? = null,
    /** What notifies (server preferences `notify.*`): categories, muted accounts, VIPs, quiet hours. */
    val notify: NotifyPolicy = NotifyPolicy(),
    /** Working hours for "Insert availability" (server preferences `calendar.*`, shared with the web). */
    val workDays: List<Int> = listOf(1, 2, 3, 4, 5),
    val workStart: String = "09:00",
    val workEnd: String = "18:00",
    val bufferMin: Int = 0,
    /** IANA zone of those hours; null until a device saves its own. */
    val calendarZone: String? = null,
    /** Bundles switched off (server preference `bundles.<name>` = false); they show as normal rows. */
    val bundlesOff: Set<Bundle> = emptySet(),
) {
    companion object {
        fun from(rows: List<Setting>): SyncedSettings {
            val map = rows.associate { it.key to it.value }
            val d = SyncedSettings()
            return SyncedSettings(
                smartInbox = when (map["smartInbox"].string()) {
                    "tabs" -> SmartInboxMode.Tabs
                    "off" -> SmartInboxMode.Off
                    "rows", "groups" -> SmartInboxMode.Rows
                    else -> d.smartInbox
                },
                collapsedGroups = map["collapsedGroups"].strings() ?: d.collapsedGroups,
                hiddenGroups = map["hiddenGroups"].strings() ?: d.hiddenGroups,
                markRead = when (map["markRead"].string()) {
                    "immediately" -> MarkReadMode.Immediately
                    "manual" -> MarkReadMode.Manual
                    "delay" -> MarkReadMode.Delay
                    else -> d.markRead
                },
                trustedImageSenders = map["trustedImageSenders"].strings()?.map { it.lowercase() }?.toSet() ?: d.trustedImageSenders,
                signatureAbove = map["signatureAbove"].bool() ?: d.signatureAbove,
                signatureDelimiter = map["signatureDelimiter"].bool() ?: d.signatureDelimiter,
                darkMail = map["darkMail"].bool() ?: d.darkMail,
                presendAttachment = map["presendAttachment"].bool() ?: d.presendAttachment,
                presendAccount = map["presendAccount"].bool() ?: d.presendAccount,
                presendRecipient = map["presendRecipient"].bool() ?: d.presendRecipient,
                shareThresholdMb = (map["shareThresholdMb"] as? JsonPrimitive)?.contentOrNull?.toDoubleOrNull()?.toInt() ?: d.shareThresholdMb,
                shareExpiryDays = (map["shareExpiryDays"] as? JsonPrimitive)?.contentOrNull?.toDoubleOrNull()?.toInt() ?: d.shareExpiryDays,
                undoSeconds = (map["undo_seconds"] as? JsonPrimitive)?.contentOrNull?.toDoubleOrNull()?.toInt() ?: d.undoSeconds,
                gatekeeper = map.filter { (k, v) -> k.startsWith(GATEKEEPER) && k != BLOCK_ACTION && v.bool() == true }
                    .keys.map { it.removePrefix(GATEKEEPER) }.toSet(),
                blockToTrash = map[BLOCK_ACTION].string() == "trash",
                notifyCategories = map[NOTIFY_CATEGORIES].strings(),
                notify = NotifyPolicy.from(map),
                workDays = (map[WORK_DAYS] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.intOrNull }?.filter { it in 1..7 }?.takeIf { it.isNotEmpty() } ?: d.workDays,
                workStart = map[WORK_START].string()?.takeIf(::isHm) ?: d.workStart,
                workEnd = map[WORK_END].string()?.takeIf(::isHm) ?: d.workEnd,
                bufferMin = (map[BUFFER_MIN] as? JsonPrimitive)?.intOrNull ?: d.bufferMin,
                calendarZone = map[CALENDAR_ZONE].string()?.takeIf { it.isNotBlank() },
                bundlesOff = Bundle.entries.filter { map[it.settingKey].bool() == false }.toSet(),
            )
        }

        const val UNDO_SECONDS = "undo_seconds"
        const val GATEKEEPER = "gatekeeper."
        const val BLOCK_ACTION = "gatekeeper.block_action"
        const val NOTIFY_CATEGORIES = "notify.categories"
        const val WORK_DAYS = "calendar.work_days"
        const val WORK_START = "calendar.work_start"
        const val WORK_END = "calendar.work_end"
        const val BUFFER_MIN = "calendar.buffer_min"
        const val CALENDAR_ZONE = "calendar.time_zone"

        private fun isHm(s: String) = Regex("""\d{2}:\d{2}""").matches(s)

        private fun JsonElement?.string() = (this as? JsonPrimitive)?.takeIf { it.isString }?.content
        private fun JsonElement?.bool() = (this as? JsonPrimitive)?.booleanOrNull
        private fun JsonElement?.strings() =
            (this as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content }?.toSet()
    }
}
