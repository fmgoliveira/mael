package app.mael.ui.composer

import app.mael.data.proto.Address
import java.io.File
import java.time.Instant
import java.time.ZoneId
import java.util.Locale
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Runs the cases in web/fixtures/template-vars.json, the same ones web/src/lib/compose/template-vars.test.ts
 * runs. Change the web and Android resolvers together.
 */
class TemplateVarsTest {
    private fun person(o: JsonObject?): Address? =
        o?.let { Address(it["name"]?.jsonPrimitive?.content, it["email"]!!.jsonPrimitive.content) }

    @Test fun `shared fixture cases`() {
        val file = File("../../web/fixtures/template-vars.json")
        val cases = Json.parseToJsonElement(file.readText()).jsonObject["cases"]!!.jsonArray
        for (c in cases) {
            val o = c.jsonObject
            val name = o["name"]!!.jsonPrimitive.content
            val x = o["ctx"]!!.jsonObject
            val ctx = VarContext(
                to = person(x["to"]?.jsonObject),
                me = person(x["me"]?.jsonObject),
                subject = x["subject"]?.jsonPrimitive?.content.orEmpty(),
                now = Instant.parse(x["now"]?.jsonPrimitive?.content ?: "2026-01-01T00:00:00Z"),
                locale = Locale.forLanguageTag(x["locale"]?.jsonPrimitive?.content ?: "en"),
                zone = ZoneId.of(x["timeZone"]?.jsonPrimitive?.content ?: "UTC"),
            )
            val text = o["text"]!!.jsonPrimitive.content
            val expectedBlanks = (o["blanks"] as JsonArray).map {
                val b = it.jsonObject
                Blank(b["key"]!!.jsonPrimitive.content, b["label"]!!.jsonPrimitive.content, b["default"]!!.jsonPrimitive.content)
            }
            val values = o["values"]?.jsonObject?.mapValues { it.value.jsonPrimitive.content } ?: emptyMap()
            assertEquals(name, expectedBlanks, blanksFor(listOf(text), ctx))
            assertEquals(name, o["out"]!!.jsonPrimitive.content, resolveTemplate(text, ctx, values, o["html"]!!.jsonPrimitive.boolean))
        }
    }

    @Test fun `understands Surname, First and falls back to the address`() {
        assertEquals("Ann", firstName(Address("Lee, Ann", "a@x")))
        assertEquals("Ann", firstName(Address(null, "ann.lee@x.test")))
        assertEquals("", firstName(null))
    }

    @Test fun `detect lists built-ins, blanks and flags unknown names once`() {
        assertEquals(
            listOf(
                Detected("first_name", VarKind.Builtin),
                Detected("?Deadline", VarKind.Blank),
                Detected("oops", VarKind.Unknown),
            ),
            detectVariables("{{first_name}} {{?Deadline|Fri}} {{oops}} {{first_name}} \\{{date}}"),
        )
    }

    @Test fun `blanks across subject and body come in order of appearance`() {
        assertEquals(listOf("?A", "?B"), blanksFor(listOf("Re {{?A}}", "{{?B}} {{?A}}"), VarContext()).map { it.key })
    }
}
