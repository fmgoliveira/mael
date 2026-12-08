package app.mael.ui.composer

import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.net.MaelJson
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.ResponseBody.Companion.toResponseBody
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

    /** Pictures the page asked the network for (only the person's own may be fetched). */
    private val fetched = java.util.concurrent.CopyOnWriteArrayList<String>()

    /** Serves every picture as a 40 x 20 PNG, as a web host of a signature logo would. */
    private val pictures = okhttp3.OkHttpClient.Builder().addInterceptor { chain ->
        fetched += chain.request().url.toString()
        val png = java.io.ByteArrayOutputStream().also {
            android.graphics.Bitmap.createBitmap(40, 20, android.graphics.Bitmap.Config.ARGB_8888)
                .apply { eraseColor(android.graphics.Color.RED) }
                .compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it)
        }.toByteArray()
        okhttp3.Response.Builder()
            .request(chain.request()).protocol(okhttp3.Protocol.HTTP_1_1).code(200).message("OK")
            .body(png.toResponseBody("image/png".toMediaType()))
            .build()
    }.build()

    @Serializable
    private data class Case(val name: String, val input: BodyParts, val output: DraftBody)

    /** The page's console, so a broken bundle fails with its own error message. */
    private val console = java.util.concurrent.CopyOnWriteArrayList<String>()

    @Before
    fun load() {
        instrumentation.runOnMainSync {
            view = editorWebView(instrumentation.targetContext, bridge, pictures)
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

    /** Runs [script] in the page and returns its JSON-encoded result. */
    private suspend fun js(script: String): String = kotlinx.coroutines.suspendCancellableCoroutine { k ->
        instrumentation.runOnMainSync { view.evaluateJavascript(script) { k.resumeWith(Result.success(it ?: "null")) } }
    }

    @Test
    fun signatureHasNoBackgroundShowsItsPictureAndEditsOnlyItsTextInPlace() = onPage {
        bridge.setTheme(true)
        bridge.setHtml("<p>Thanks!</p>")
        // A signature as email builders make them: a table, inline styles, <font>, a link and a picture
        // (the same shape as the web fixture STYLED_SIGNATURE).
        val signature =
            "<table cellpadding=\"0\" cellspacing=\"0\" style=\"border-collapse:collapse;font-family:Georgia,serif\"><tbody><tr>" +
                "<td style=\"padding:0 12px 0 0;vertical-align:top\"><img src=\"https://cdn.example.test/logo.png\" alt=\"logo\"></td>" +
                "<td style=\"border-left:2px solid #c0392b;padding:0 0 0 12px\">" +
                "<p style=\"margin:0;font-size:16px;font-weight:bold;color:#2c3e50\">Ada Lovelace</p>" +
                "<p style=\"margin:0;font-size:12px\"><font face=\"Courier New\" color=\"#7f8c8d\">Lead Engineer</font> · <i>Analytical Engines</i></p>" +
                "<p style=\"margin:0;font-size:12px\"><a href=\"https://example.com/\" style=\"color:#c0392b;text-decoration:none\">example.com</a></p>" +
                "</td></tr></tbody></table>"
        bridge.insertSignature("s1", signature)
        bridge.setQuote("<p>Earlier</p><img src=\"https://tracker.example.test/pixel.png\">")
        val frameDoc = "document.querySelector('#signature-frame iframe')?.contentDocument"
        val probe = """(() => {
            const d = $frameDoc;
            const img = d?.querySelector('img');
            const f = document.querySelector('#signature-frame iframe');
            // The frame and its page must agree on the colour scheme, or the browser paints the frame opaque.
            const schemes = f && d?.documentElement ? getComputedStyle(f).colorScheme + '/' + getComputedStyle(d.documentElement).colorScheme : '';
            return [img ? img.naturalWidth : -1, d?.body ? getComputedStyle(d.body).backgroundColor : '', document.getElementById('signature').hidden, schemes].join('|');
        })()"""
        var seen = ""
        repeat(60) {
            seen = js(probe).trim('"')
            if (seen.startsWith("40|")) return@repeat
            kotlinx.coroutines.delay(250)
        }
        val (width, background, hidden, schemes) = seen.split('|')
        assertEquals("the signature's picture loads: $seen; console $console", "40", width)
        assertEquals("no background unless the signature sets one", "rgba(0, 0, 0, 0)", background)
        assertEquals("false", hidden)
        assertEquals("the frame takes the app's (dark) scheme, so nothing is painted behind the signature", "dark/dark", schemes)
        assertEquals("only the signature's own picture is fetched, never quoted mail's", listOf("https://cdn.example.test/logo.png"), fetched.distinct())
        val before = MaelJson.decodeFromString<String>(js("$frameDoc.body.innerHTML"))

        // Edit makes the text editable where it is; it stays the chosen signature.
        js("document.getElementById('signature-edit').click()")
        assertEquals("\"true\"", js("$frameDoc.body.contentEditable"))
        assertEquals("\"Done\"", js("document.getElementById('signature-edit').textContent.trim()"))
        assertEquals("false", js("document.getElementById('signature').hidden"))

        // Replace one word, as the keyboard does (an insertText edit inside the frame).
        val edited = kotlinx.coroutines.CompletableDeferred<EditorEvent.Signature>()
        val watch = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch { edited.complete(bridge.signatureEdits.first()) }
        kotlinx.coroutines.delay(100)
        js(
            """(() => {
                const d = $frameDoc;
                const t = d.querySelector('font').firstChild;
                const r = d.createRange();
                r.setStart(t, t.data.indexOf('Engineer'));
                r.setEnd(t, t.data.indexOf('Engineer') + 8);
                d.getSelection().removeAllRanges();
                d.getSelection().addRange(r);
                return d.execCommand('insertText', false, 'Architect');
            })()""",
        )
        val e = edited.await()
        watch.cancel()
        assertEquals("s1", e.id)
        assertEquals("only the word changed; tables, fonts, colours, the link and the picture are as they were", before.replace("Lead Engineer", "Lead Architect"), e.html)

        // The typed body is untouched; the signature keeps its own block, with the new text.
        assertEquals("<p>Thanks!</p>", bridge.getHtml())
        val body = bridge.body(signatureAbove = true, signatureDelimiter = false)
        assertTrue(body.html, body.html.contains("data-mael-signature=\"s1\""))
        assertTrue(body.html, body.html.contains("<font face=\"Courier New\" color=\"#7f8c8d\">Lead Architect</font>"))
        assertFalse(body.html, body.html.contains("Engineer"))

        // A theme change draws the signature again: what was typed stays, and it is still being edited.
        bridge.setTheme(false)
        var again = ""
        repeat(40) {
            again = js("(() => { const d = $frameDoc; return d?.body ? d.body.contentEditable + '|' + d.body.textContent : '' })()").trim('"')
            if (again.startsWith("true|")) return@repeat
            kotlinx.coroutines.delay(100)
        }
        assertTrue(again, again.startsWith("true|") && again.contains("Lead Architect"))
    }
}
