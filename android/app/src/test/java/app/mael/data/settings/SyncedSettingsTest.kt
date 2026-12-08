package app.mael.data.settings

import app.mael.data.proto.Setting
import app.mael.ui.inbox.SmartInboxMode
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Test

class SyncedSettingsTest {
    @Test fun `defaults match the web`() {
        val d = SyncedSettings.from(emptyList())
        assertEquals(SmartInboxMode.Rows, d.smartInbox)
        assertEquals(setOf("invitations", "notifications", "newsletters"), d.collapsedGroups)
        assertEquals(MarkReadMode.Delay, d.markRead)
        assertEquals(10, d.undoSeconds)
    }

    @Test fun `synced values are read with the web keys`() {
        val s = SyncedSettings.from(
            listOf(
                Setting("smartInbox", JsonPrimitive("groups")),
                Setting("collapsedGroups", JsonArray(listOf(JsonPrimitive("newsletters")))),
                Setting("markRead", JsonPrimitive("manual")),
                Setting("trustedImageSenders", JsonArray(listOf(JsonPrimitive("Ana@Example.com")))),
                Setting("darkMail", JsonPrimitive(true)),
                Setting("undo_seconds", JsonPrimitive(20)),
            ),
        )
        assertEquals(SmartInboxMode.Rows, s.smartInbox) // legacy "groups"
        assertEquals(setOf("newsletters"), s.collapsedGroups)
        assertEquals(MarkReadMode.Manual, s.markRead)
        assertEquals(setOf("ana@example.com"), s.trustedImageSenders)
        assertEquals(true, s.darkMail)
        assertEquals(20, s.undoSeconds)
    }

    @Test fun `wrong types fall back to defaults`() {
        val s = SyncedSettings.from(listOf(Setting("darkMail", JsonPrimitive("yes")), Setting("smartInbox", JsonPrimitive(3))))
        assertEquals(false, s.darkMail)
        assertEquals(SmartInboxMode.Rows, s.smartInbox)
    }
}

class ServerPreferencesTest {
    @Test fun `server preferences default to off and the server's categories`() {
        val d = SyncedSettings.from(emptyList())
        assertEquals(emptySet<String>(), d.gatekeeper)
        assertEquals(false, d.blockToTrash)
        assertEquals(null, d.notifyCategories)
    }

    @Test fun `gatekeeper, blocked mail and notification categories are read from their keys`() {
        val s = SyncedSettings.from(
            listOf(
                Setting("gatekeeper.acc1", JsonPrimitive(true)),
                Setting("gatekeeper.acc2", JsonPrimitive(false)),
                Setting(SyncedSettings.BLOCK_ACTION, JsonPrimitive("trash")),
                Setting(SyncedSettings.NOTIFY_CATEGORIES, JsonArray(listOf(JsonPrimitive("people"), JsonPrimitive("newsletters")))),
                Setting(SyncedSettings.UNDO_SECONDS, JsonPrimitive(5.0)),
            ),
        )
        assertEquals(setOf("acc1"), s.gatekeeper)
        assertEquals(true, s.blockToTrash)
        assertEquals(setOf("people", "newsletters"), s.notifyCategories)
        assertEquals(5, s.undoSeconds)
    }

    @Test fun `blocked mail goes to spam unless trash is chosen`() {
        assertEquals(false, SyncedSettings.from(listOf(Setting(SyncedSettings.BLOCK_ACTION, JsonPrimitive("spam")))).blockToTrash)
    }

    @Test fun `an empty category list means nothing notifies`() {
        assertEquals(emptySet<String>(), SyncedSettings.from(listOf(Setting(SyncedSettings.NOTIFY_CATEGORIES, JsonArray(emptyList())))).notifyCategories)
    }
}
