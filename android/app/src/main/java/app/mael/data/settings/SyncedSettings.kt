package app.mael.data.settings

import app.mael.data.proto.Setting
import app.mael.ui.inbox.SmartInboxMode
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull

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
    /** Seconds a sent message can be taken back (server preference, default 10). */
    val undoSeconds: Int = 10,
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
                undoSeconds = (map["undo_seconds"] as? JsonPrimitive)?.contentOrNull?.toIntOrNull() ?: d.undoSeconds,
            )
        }

        private fun JsonElement?.string() = (this as? JsonPrimitive)?.takeIf { it.isString }?.content
        private fun JsonElement?.bool() = (this as? JsonPrimitive)?.booleanOrNull
        private fun JsonElement?.strings() =
            (this as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content }?.toSet()
    }
}
