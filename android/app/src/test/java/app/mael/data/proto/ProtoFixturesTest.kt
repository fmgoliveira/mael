package app.mael.data.proto

import app.mael.data.net.MaelJson
import java.io.File
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Decodes the Rust-generated fixtures (crates/mael-proto/tests/fixtures) into the Kotlin types and
 * re-encodes them. The result must equal the fixture, except that Kotlin omits `null` fields
 * (serde reads a missing `Option` as `None`), so nulls in objects are dropped before comparing.
 */
class ProtoFixturesTest {
    private val dir: File = generateSequence(File("").absoluteFile) { it.parentFile }
        .map { File(it, "crates/mael-proto/tests/fixtures") }
        .first { it.isDirectory }

    private fun <T> check(name: String, serializer: KSerializer<T>): T {
        val fixture = MaelJson.parseToJsonElement(File(dir, "$name.json").readText())
        val value = MaelJson.decodeFromJsonElement(serializer, fixture)
        val again = MaelJson.encodeToJsonElement(serializer, value)
        assertEquals(name, dropNulls(fixture), again)
        return value
    }

    private fun dropNulls(e: JsonElement): JsonElement = when (e) {
        is JsonObject -> JsonObject(e.filterValues { it !is JsonNull }.mapValues { dropNulls(it.value) })
        is JsonArray -> JsonArray(e.map(::dropNulls))
        else -> e
    }

    @Test fun `every fixture has a Kotlin check`() {
        val covered = setOf(
            "changes_response", "ops_request", "ops_response", "thread_page", "thread_detail",
            "message_body", "server_events", "draft_list", "token_pair", "status_response",
        )
        val files = dir.listFiles { f -> f.extension == "json" }!!.map { it.nameWithoutExtension }.toSet()
        assertEquals(files, covered)
    }

    @Test fun status() {
        val s = check("status_response", StatusResponse.serializer())
        assertEquals(AttentionLevel.Error, s.attention.level)
        assertEquals(BackfillState.Paused, s.accounts.single().backfill)
        assertEquals(null, s.server.blobBytes)
    }

    @Test fun changes() {
        val c = check("changes_response", ChangesResponse.serializer())
        assertTrue(c.hasMore)
        assertEquals(WakeReason.Snooze, c.upserts.threads.single().wakeReason)
        assertEquals(Action.Done, c.upserts.rules.single().actions[1])
    }

    @Test fun ops() {
        val r = check("ops_request", OpsRequest.serializer())
        assertEquals(23, r.ops.size)
        assertEquals(Op.CreateLabel("mb-new", "a1", "Receipts"), r.ops.first { it.op is Op.CreateLabel }.op)
        assertEquals(OpEnvelope("o0", Op.Archive(listOf("t1", "t2"))), r.ops.first())
    }

    @Test fun opResults() {
        val r = check("ops_response", OpsResponse.serializer())
        assertEquals(OpOutcome.Pending, r.results[1].outcome)
        assertEquals(OpOutcome.Failed("Thread is gone"), r.results[2].outcome)
    }

    @Test fun reads() {
        check("thread_page", ThreadPage.serializer())
        check("thread_detail", ThreadDetail.serializer())
        val body = check("message_body", MessageBody.serializer())
        val invite = body.invite!!
        assertEquals(InviteMethod.Request, invite.method)
        assertEquals(RsvpResponse.Tentative, invite.myStatus)
        assertEquals("Europe/Lisbon", invite.end?.timeZone)
        assertEquals(RsvpResponse.Tentative, invite.attendees.single().status)
        check("draft_list", DraftList.serializer())
        check("token_pair", TokenPair.serializer())
    }

    @Test fun `rsvp request encodes snake_case`() {
        assertEquals(
            """{"response":"declined"}""",
            MaelJson.encodeToString(RsvpRequest.serializer(), RsvpRequest(RsvpResponse.Declined)),
        )
    }

    @Test fun events() {
        val events = check("server_events", ListSerializer(ServerEvent.serializer()))
        assertEquals(ServerEvent.State(7), events[0])
    }
}
