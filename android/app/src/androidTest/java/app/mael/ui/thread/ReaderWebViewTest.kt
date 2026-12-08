package app.mael.ui.thread

import android.webkit.WebSettings
import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.proto.MessageBody
import app.mael.data.reader.ReaderPolicy
import app.mael.data.reader.ReaderRequest
import app.mael.data.reader.readerDocument
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** The reader WebView is locked down, and a hostile message executes and loads nothing. */
@RunWith(AndroidJUnit4::class)
class ReaderWebViewTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val server = "https://mail.example.test/".toHttpUrl()

    /** Every trick a hostile message might try. If any script ran, the title changes or a `/js-*` request shows up. */
    private val malicious = """
        <html><head><title>Fixture</title>
        <meta http-equiv="refresh" content="0;url=https://evil.example/refresh">
        <link rel="stylesheet" href="https://evil.example/style.css">
        <base href="https://evil.example/">
        <style>body { background: url(https://evil.example/css-bg.png) }</style>
        </head><body>
        <script>document.title = 'pwned'; fetch('https://evil.example/js-fetch'); location = 'https://evil.example/js-nav';</script>
        <script src="https://evil.example/js-remote.js"></script>
        <img src="https://evil.example/pixel.png" onerror="document.title='pwned'; new Image().src='https://evil.example/js-onerror'">
        <img data-mael-src="/api/v1/img?u=tracker&s=1">
        <svg onload="document.title='pwned'"></svg>
        <body onload="document.title='pwned'">
        <iframe src="https://evil.example/frame"></iframe>
        <iframe srcdoc="<script>parent.document.title='pwned'</script>"></iframe>
        <object data="https://evil.example/object"></object>
        <embed src="https://evil.example/embed">
        <video src="https://evil.example/video.mp4" autoplay></video>
        <form action="https://evil.example/form" method="post"><input name="q" value="x"></form>
        <a id="js" href="javascript:document.title='pwned'">click</a>
        <img src="file:///data/data/app.mael/databases/mael.db">
        <img src="content://app.mael/secret">
        </body></html>
    """.trimIndent()

    private class Loaded(val view: WebView, val client: ReaderClient)

    private fun load(html: String, allowImages: Boolean = false): Loaded {
        val finished = CountDownLatch(1)
        lateinit var loaded: Loaded
        instrumentation.runOnMainSync {
            val view = readerWebView(instrumentation.targetContext)
            val client = ReaderClient(
                ReaderPolicy(server, allowImages),
                OkHttpClient(),
                OkHttpClient(),
                onLink = {},
                onLoaded = { finished.countDown() },
            )
            view.webViewClient = client
            view.loadDataWithBaseURL(server.toString(), html, "text/html", "utf-8", null)
            loaded = Loaded(view, client)
        }
        assertTrue("page never finished loading", finished.await(20, TimeUnit.SECONDS))
        // Give a meta refresh, timers and late subresources time to fire.
        Thread.sleep(2_000)
        instrumentation.waitForIdleSync()
        return loaded
    }

    private fun Loaded.title(): String? {
        var t: String? = null
        instrumentation.runOnMainSync { t = view.title }
        return t
    }

    private fun Loaded.url(): String? {
        var u: String? = null
        instrumentation.runOnMainSync { u = view.url }
        return u
    }

    @Test
    fun settingsAreLockedDown() {
        instrumentation.runOnMainSync {
            val s = readerWebView(instrumentation.targetContext).settings
            assertFalse(s.javaScriptEnabled)
            assertFalse(s.javaScriptCanOpenWindowsAutomatically)
            assertFalse(s.allowFileAccess)
            assertFalse(s.allowContentAccess)
            assertFalse(s.domStorageEnabled)
            assertTrue(s.mediaPlaybackRequiresUserGesture)
            assertEquals(WebSettings.MIXED_CONTENT_NEVER_ALLOW, s.mixedContentMode)
            assertFalse(s.supportMultipleWindows())
        }
    }

    @Test
    fun rawMaliciousFixtureExecutesNothing() {
        // Without the document builder the meta refresh is still there: WebView asks, the client refuses.
        val loaded = load(malicious)
        assertNothingRan(loaded, "Fixture", refusedNavigations = listOf("https://evil.example/refresh"))
    }

    @Test
    fun preparedMaliciousFixtureExecutesNothing() {
        val doc = readerDocument(MessageBody("m1", html = malicious, attachments = emptyList()), false, server, LightReader, LightReader)
        assertNothingRan(load(doc.html), "Message")
    }

    @Test
    fun allowedImagesStillOnlyReachTheProxy() {
        val doc = readerDocument(MessageBody("m1", html = malicious, attachments = emptyList()), true, server, LightReader, LightReader)
        val loaded = load(doc.html, allowImages = true)
        assertNothingRan(loaded, "Message", proxyAllowed = true)
    }

    private fun assertNothingRan(
        loaded: Loaded,
        title: String,
        proxyAllowed: Boolean = false,
        refusedNavigations: List<String> = emptyList(),
    ) {
        assertEquals("wrong page title (requests: ${loaded.client.decisions.toList()})", title, loaded.title())
        // Every attempt reaches the client and is refused (it always returns true); the page must not change.
        assertEquals("unexpected navigation attempts", refusedNavigations, loaded.client.navigations.toList())
        val url = loaded.url()
        val own = url == server.toString() || url == "about:blank" || url.orEmpty().startsWith("data:text/html")
        assertTrue("the reader left its page: $url", own)
        val requests = loaded.client.decisions.toList()
        assertTrue("a script made a request: $requests", requests.none { (u, _) -> "/js-" in u })
        for ((u, d) in requests) {
            val expected = if (proxyAllowed && u.startsWith("${server}api/v1/img?")) ReaderRequest.ProxyImage else ReaderRequest.Blocked
            assertEquals(u, expected, d)
        }
    }
}
