package app.mael.ui.composer

import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.net.MaelJson
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The bundled editor (assets/editor) on a real WebView: it loads, the bridge drives it, and it builds
 * byte-for-byte the bodies the web composer builds (web/fixtures/compose-body.json).
 */
@RunWith(AndroidJUnit4::class)
class EditorWebViewTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val bridge = EditorBridge()
    private lateinit var view: WebView

    @Serializable
    private data class Case(val name: String, val input: BodyParts, val output: DraftBody)

    /** The page's console, so a broken bundle fails with its own error message. */
    private val console = java.util.concurrent.CopyOnWriteArrayList<String>()

    @Before
    fun load() {
        instrumentation.runOnMainSync {
            view = editorWebView(instrumentation.targetContext, bridge)
            view.webChromeClient = object : android.webkit.WebChromeClient() {
                override fun onConsoleMessage(m: android.webkit.ConsoleMessage): Boolean {
                    console += "${m.messageLevel()} ${m.sourceId()}:${m.lineNumber()} ${m.message()}"
                    return true
                }
            }
        }
    }

    @After
    fun destroy() {
        bridge.detach()
        instrumentation.runOnMainSync { view.destroy() }
    }

    private fun <T> onPage(block: suspend () -> T): T = runBlocking {
        try {
            withTimeout(20_000) { block() }
        } catch (e: kotlinx.coroutines.TimeoutCancellationException) {
            throw AssertionError("the editor page did not answer; console: $console", e)
        }
    }

    @Test
    fun pageLoadsWithoutErrors() {
        onPage { bridge.getHtml() }
        assertTrue("console errors: $console", console.none { it.startsWith("ERROR") })
    }

    @Test
    fun buildsTheSameBodiesAsTheWeb() {
        val json = instrumentation.context.assets.open("compose-body.json").use { it.readBytes().decodeToString() }
        val cases = MaelJson.decodeFromString(ListSerializer(Case.serializer()), json)
        assertTrue(cases.size >= 4)
        for (c in cases) {
            assertEquals(c.name, c.output, onPage { bridge.draftBody(c.input) })
        }
    }

    @Test
    fun editsAndFormats() = onPage {
        bridge.setHtml("<p>Hello</p>")
        assertEquals("<p>Hello</p>", bridge.getHtml())
        bridge.focus()
        assertTrue(bridge.exec(EditorCommand.Bold))
        bridge.setHtml("<p>x</p>")
        assertFalse("only http, https and mailto links", bridge.exec(EditorCommand.Link, "javascript:alert(1)"))
        assertFalse(bridge.insertImage("https://evil.example/x.png", ""))
    }

    @Test
    fun bodyCarriesTheSignatureAndQuote() = onPage {
        bridge.setHtml("<p>Thanks!</p>")
        bridge.insertSignature("sig1", "<b>Ada</b>")
        bridge.setQuote("<blockquote><p>Original</p></blockquote>")
        val body = bridge.body(signatureAbove = true, signatureDelimiter = true)
        val own = body.html.indexOf("Thanks!")
        val sig = body.html.indexOf("data-mael-signature=\"sig1\"")
        val quote = body.html.indexOf("Original")
        assertTrue(body.html, own in 0 until sig && sig < quote)
        assertTrue(body.text, body.text.contains("-- \nAda"))
        val split = bridge.extractSignature(body.html)
        assertEquals("sig1", split.id)
    }
}
