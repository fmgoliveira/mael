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
    fun signatureHasNoBackgroundShowsItsPictureAndMovesIntoTheText() = onPage {
        bridge.setTheme(true)
        bridge.setHtml("<p>Thanks!</p>")
        bridge.insertSignature("s1", "<p>Ada Lovelace</p><img src=\"https://cdn.example.test/logo.png\" alt=\"logo\">")
        bridge.setQuote("<p>Earlier</p><img src=\"https://tracker.example.test/pixel.png\">")
        val probe = """(() => {
            const d = document.querySelector('#signature-frame iframe')?.contentDocument;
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

        // Edit moves it into the text: the message has no separate signature any more.
        val moved = kotlinx.coroutines.CompletableDeferred<EditorEvent.Signature>()
        val watch = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch { moved.complete(bridge.signatureMoved.first()) }
        kotlinx.coroutines.delay(100)
        js("document.getElementById('signature-edit').click()")
        assertEquals(null, moved.await().id)
        watch.cancel()
        val html = bridge.getHtml()
        assertTrue(html, html.contains("Thanks!") && html.contains("Ada Lovelace") && html.contains("https://cdn.example.test/logo.png"))
        assertEquals("true", js("document.getElementById('signature').hidden").trim('"'))
        val body = bridge.body(signatureAbove = true, signatureDelimiter = false)
        assertFalse(body.html, body.html.contains("data-mael-signature"))
        assertTrue(body.html, body.html.contains("Ada Lovelace"))
    }
}
