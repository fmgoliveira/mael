package app.mael.ui.composer

import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.yield
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorBridgeTest {
    /** Records scripts and answers each with the next canned result. */
    private class FakePage(vararg results: String?) : ScriptRunner {
        val scripts = mutableListOf<String>()
        private val queue = ArrayDeque(results.toList())
        override fun run(script: String, result: (String?) -> Unit) {
            scripts += script
            result(if (queue.isEmpty()) "null" else queue.removeFirst())
        }
    }

    private fun ready(bridge: EditorBridge, page: FakePage) {
        bridge.attach(page)
        bridge.onMessage("""{"type":"ready"}""")
    }

    @Test
    fun argumentsAreJsonLiteralsNeverSplicedCode() {
        val hostile = "\"); alert(1); (\"" + "</script> \n'"
        val script = EditorBridge.script("setHtml", JsonPrimitive(hostile))
        assertEquals("window.mael.setHtml(${JsonPrimitive(hostile)})", script)
        assertTrue(script.startsWith("window.mael.setHtml(\"\\\"); alert(1);"))
        assertEquals("window.mael.exec(\"link\",null)", EditorBridge.script("exec", JsonPrimitive("link"), JsonNull))
        assertEquals("window.mael.getHtml()", EditorBridge.script("getHtml"))
    }

    @Test(expected = IllegalArgumentException::class)
    fun functionNamesCannotCarryCode() {
        EditorBridge.script("x();alert")
    }

    @Test
    fun callsWaitForTheReadyPage() = runTest {
        val bridge = EditorBridge()
        val page = FakePage("\"<p>hi</p>\"")
        bridge.attach(page)
        val html = async { bridge.getHtml() }
        yield()
        assertTrue("nothing runs before ready", page.scripts.isEmpty())
        bridge.onMessage("""{"type":"ready"}""")
        assertEquals("<p>hi</p>", html.await())
        assertEquals(listOf("window.mael.getHtml()"), page.scripts)
    }

    @Test
    fun releasingAnOldViewKeepsTheNewOne() = runTest {
        val bridge = EditorBridge()
        val old = FakePage()
        val new = FakePage("\"<p>new</p>\"")
        ready(bridge, old)
        ready(bridge, new)
        bridge.detach(old) // the old view's release arrives after the new view attached
        assertEquals("<p>new</p>", bridge.getHtml())
        assertTrue(old.scripts.isEmpty())
    }

    @Test
    fun aReloadedPageIsWaitedForAgain() = runTest {
        val bridge = EditorBridge()
        ready(bridge, FakePage())
        val next = FakePage("true")
        bridge.attach(next) // a new WebView after rotation
        val ok = async { bridge.exec(EditorCommand.Bold) }
        yield()
        assertTrue(next.scripts.isEmpty())
        bridge.onMessage("""{"type":"ready"}""")
        assertTrue(ok.await())
    }

    @Test
    fun resultsAreDecoded() = runTest {
        val bridge = EditorBridge()
        val page = FakePage(
            "true",
            "false",
            """{"html":"<div>x</div>","text":"x"}""",
            """{"id":"s1","html":"<b>Ada</b>","rest":"<p>Hi</p>"}""",
            null,
        )
        ready(bridge, page)
        assertTrue(bridge.exec(EditorCommand.Bold))
        assertFalse(bridge.exec(EditorCommand.Link, "javascript:alert(1)"))
        assertEquals(DraftBody("<div>x</div>", "x"), bridge.body(signatureAbove = true, signatureDelimiter = false))
        assertEquals(SplitSignature("s1", "<b>Ada</b>", "<p>Hi</p>"), bridge.extractSignature("x"))
        assertEquals("", bridge.getHtml()) // a null result (no page) is empty, not a crash
        assertEquals(
            listOf(
                "window.mael.exec(\"bold\",null)",
                "window.mael.exec(\"link\",\"javascript:alert(1)\")",
                "window.mael.body(true,false)",
                "window.mael.extractSignature(\"x\")",
                "window.mael.getHtml()",
            ),
            page.scripts,
        )
    }

    @Test
    fun eventsFromThePageAreParsedAndJunkIsIgnored() = runTest {
        val bridge = EditorBridge()
        bridge.onMessage("""{"type":"state","active":["bold","link"]}""")
        assertEquals(setOf("bold", "link"), bridge.active.value)
        assertEquals(EditorEvent.Change(empty = false), EditorEvent.parse("""{"type":"change","empty":false}"""))
        assertNull(EditorEvent.parse("not json"))
        assertNull(EditorEvent.parse("""{"type":"exec","script":"x"}"""))
        assertNull(EditorEvent.parse("[1,2]"))
    }

    @Test
    fun draftBodyPartsKeepTheirNulls() = runTest {
        val bridge = EditorBridge()
        val page = FakePage("""{"html":"","text":""}""")
        ready(bridge, page)
        bridge.draftBody(BodyParts("", null, "", null, signatureAbove = true, signatureDelimiter = false))
        assertEquals(
            "window.mael.draftBody({\"editorHtml\":\"\",\"signatureId\":null,\"signatureHtml\":\"\",\"quote\":null,\"signatureAbove\":true,\"signatureDelimiter\":false})",
            page.scripts.single(),
        )
    }

    @Test
    fun anInPlaceSignatureEditIsReported() = runTest {
        assertEquals(
            EditorEvent.Signature("s1", "<b>Ada</b> · Looms"),
            EditorEvent.parse("""{"type":"signature","id":"s1","html":"<b>Ada</b> · Looms"}"""),
        )
        // An edit always says what the signature is now.
        assertNull(EditorEvent.parse("""{"type":"signature","id":"s1"}"""))
        val bridge = EditorBridge()
        val edited = async { bridge.signatureEdits.first() }
        yield()
        bridge.onMessage("""{"type":"signature","id":"s1","html":"<i>Ada</i>"}""")
        assertEquals(EditorEvent.Signature("s1", "<i>Ada</i>"), edited.await())
    }

    @Test
    fun onlyThePersonsOwnPicturesMayLoad() = runTest {
        val bridge = EditorBridge()
        bridge.attach(FakePage(null, null, null, null))
        bridge.onMessage("""{"type":"ready"}""")
        bridge.setHtml("""<p>Hi</p><img src="https://a.example/me.png">""")
        bridge.insertSignature("s1", """<img src="https://cdn.example/logo.png">""")
        bridge.setQuote("""<img src="https://tracker.example/pixel.png">""")
        assertEquals(setOf("https://a.example/me.png", "https://cdn.example/logo.png"), bridge.ownImages)
    }
}
