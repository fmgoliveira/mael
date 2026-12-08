package app.mael.data.settings

import app.mael.data.proto.Setting
import java.time.Instant
import java.time.ZoneId
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NotifyPolicyTest {
    private fun strings(vararg s: String) = JsonArray(s.map(::JsonPrimitive))
    private fun JsonArray.values() = map { it.jsonPrimitive.content }

    @Test fun `defaults when nothing is stored`() {
        val p = SyncedSettings.from(emptyList()).notify
        assertEquals(listOf("people", "invitations"), p.categories)
        assertEquals(emptyList<String>(), p.mutedAccounts)
        assertEquals(emptyList<String>(), p.vips)
        assertNull(p.quiet)
        assertEquals(QuietHours(enabled = false, startMin = 1320, endMin = 420, days = emptyList(), utcOffsetMin = 0), p.quietOrDefault)
    }

    @Test fun `reads the synced settings`() {
        val p = SyncedSettings.from(
            listOf(
                Setting(NotifyPolicy.CATEGORIES, strings("newsletters")),
                Setting(NotifyPolicy.MUTED_ACCOUNTS, strings("a2")),
                Setting(NotifyPolicy.VIPS, strings(" Boss@Example.com ")),
                Setting(
                    NotifyPolicy.QUIET,
                    JsonObject(
                        mapOf(
                            "enabled" to JsonPrimitive(true),
                            "start_min" to JsonPrimitive(1380),
                            "end_min" to JsonPrimitive(360),
                            "days" to JsonArray(listOf(JsonPrimitive(0), JsonPrimitive(4))),
                            "utc_offset_min" to JsonPrimitive(60),
                        ),
                    ),
                ),
            ),
        ).notify
        assertEquals(listOf("newsletters"), p.categories)
        assertEquals(listOf("a2"), p.mutedAccounts)
        assertEquals(listOf("boss@example.com"), p.vips)
        assertEquals(QuietHours(true, 1380, 360, listOf(0, 4), 60), p.quiet)
    }

    @Test fun `malformed values fall back`() {
        val p = NotifyPolicy.from(
            mapOf(
                NotifyPolicy.CATEGORIES to JsonPrimitive("people"),
                NotifyPolicy.VIPS to JsonArray(listOf(JsonPrimitive(3))),
                NotifyPolicy.QUIET to JsonObject(mapOf("enabled" to JsonPrimitive("yes"), "start_min" to JsonPrimitive("x"))),
            ),
        )
        assertEquals(NotifyPolicy.DEFAULT_CATEGORIES, p.categories)
        assertEquals(emptyList<String>(), p.vips)
        assertEquals(QuietHours(), p.quiet)
        assertNull(NotifyPolicy.from(mapOf(NotifyPolicy.QUIET to JsonPrimitive(1))).quiet)
    }

    @Test fun `categories are written in page order`() {
        val p = NotifyPolicy(categories = listOf("invitations", "people"))
        assertEquals(listOf("people", "invitations", "newsletters"), p.withCategory("newsletters", true).values())
        assertEquals(listOf("invitations"), p.withCategory("people", false).values())
        assertEquals(emptyList<String>(), NotifyPolicy(categories = emptyList()).withCategory("people", false).values())
    }

    @Test fun `accounts are muted and unmuted once`() {
        val p = NotifyPolicy(mutedAccounts = listOf("a1"))
        assertEquals(listOf("a1", "a2"), p.withAccount("a2", false).values())
        assertEquals(listOf("a1"), p.withAccount("a1", false).values())
        assertEquals(emptyList<String>(), p.withAccount("a1", true).values())
    }

    @Test fun `vips are lower-case and unique`() {
        val p = NotifyPolicy(vips = listOf("ana@example.com"))
        assertEquals(listOf("ana@example.com", "bo@example.com"), p.withVip(" Bo@Example.COM").values())
        assertEquals(listOf("ana@example.com"), p.withVip("ANA@example.com").values())
        assertEquals(emptyList<String>(), p.withoutVip("ana@example.com").values())
        assertEquals("bo@example.com", normalizeVip("  Bo@Example.com "))
        assertNull(normalizeVip("bo"))
        assertNull(normalizeVip("Bo <bo@example.com>"))
        assertNull(normalizeVip("a@b@c"))
    }

    @Test fun `quiet hours are written in the server's shape`() {
        val j = QuietHours(true, 1320, 420, listOf(5, 6), -300).toJson()
        assertEquals(true, j["enabled"]!!.jsonPrimitive.content.toBoolean())
        assertEquals(1320, j["start_min"]!!.jsonPrimitive.int)
        assertEquals(420, j["end_min"]!!.jsonPrimitive.int)
        assertEquals(listOf(5, 6), j["days"]!!.jsonArray.map { it.jsonPrimitive.int })
        assertEquals(-300, j["utc_offset_min"]!!.jsonPrimitive.int)
        assertEquals(setOf("enabled", "start_min", "end_min", "days", "utc_offset_min"), j.keys)
        assertEquals(QuietHours(true, 1320, 420, listOf(5, 6), -300), QuietHours.from(j))
    }

    @Test fun `days toggle, and all seven become every day`() {
        val every = QuietHours()
        val noSunday = every.toggleDay(6)
        assertEquals(listOf(0, 1, 2, 3, 4, 5), noSunday.days)
        assertEquals(false, noSunday.dayOn(6))
        assertEquals(emptyList<Int>(), noSunday.toggleDay(6).days)
        assertEquals(listOf(2), QuietHours(days = listOf(2, 4)).toggleDay(4).days)
        assertEquals(listOf(1, 2), QuietHours(days = listOf(2)).toggleDay(1).days)
    }

    @Test fun `offset follows the zone and daylight saving`() {
        val lisbon = ZoneId.of("Europe/Lisbon")
        assertEquals(0, localOffsetMin(lisbon, Instant.parse("2026-12-08T12:00:00Z")))
        assertEquals(60, localOffsetMin(lisbon, Instant.parse("2026-07-01T12:00:00Z")))
        assertEquals(330, localOffsetMin(ZoneId.of("Asia/Kolkata"), Instant.parse("2026-07-01T12:00:00Z")))
    }

    @Test fun `offset is refreshed only when stored quiet hours differ`() {
        assertNull(quietOffsetRefresh(null, 60))
        assertNull(quietOffsetRefresh(QuietHours(utcOffsetMin = 60), 60))
        val next = quietOffsetRefresh(QuietHours(enabled = true, utcOffsetMin = 0, days = listOf(1)), 60)!!
        assertEquals(QuietHours(enabled = true, utcOffsetMin = 60, days = listOf(1)), QuietHours.from(next))
    }
}
