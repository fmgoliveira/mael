package app.mael.ui.thread

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import app.mael.data.reader.ReaderPolicy
import app.mael.data.reader.ReaderRequest
import app.mael.data.reader.isExternalLink
import app.mael.data.reader.isReaderDocument
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.ByteArrayInputStream

/** Largest image the reader will show (the web reader uses the same cap). */
private const val MAX_IMAGE_BYTES = 5L * 1024 * 1024

/**
 * Locks a WebView down for untrusted mail: no JavaScript, no file or content access, no storage, no popups,
 * no geolocation, no mixed content, no cookies. Every request then goes through [ReaderClient].
 */
@SuppressLint("SetJavaScriptEnabled") // It is set to false; the lint check only looks for the call.
fun lockDown(view: WebView) {
    view.settings.apply {
        javaScriptEnabled = false
        javaScriptCanOpenWindowsAutomatically = false
        setSupportMultipleWindows(false)
        allowFileAccess = false
        allowContentAccess = false
        domStorageEnabled = false
        setGeolocationEnabled(false)
        mediaPlaybackRequiresUserGesture = true
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        cacheMode = WebSettings.LOAD_NO_CACHE
        builtInZoomControls = false
        setSupportZoom(false)
        // Same text size as web and desktop (Gmail's default 13px): the system font scale must not resize mail.
        textZoom = 100
        safeBrowsingEnabled = true
        offscreenPreRaster = true
    }
    CookieManager.getInstance().setAcceptThirdPartyCookies(view, false)
    view.isVerticalScrollBarEnabled = false
    // The conversation scrolls, never the body: no edge glow or stretch of its own.
    view.overScrollMode = android.view.View.OVER_SCROLL_NEVER
    view.isHorizontalScrollBarEnabled = true
    view.isLongClickable = true
    view.setBackgroundColor(Color.TRANSPARENT)
}

/**
 * Answers every request of a reader page itself, so the WebView never reaches the network on its own:
 * proxy images (only once allowed) and inline images are fetched here, everything else gets an empty 403.
 * Taps on links go to [onLink] for http(s) and mailto; nothing ever navigates the reader.
 */
class ReaderClient(
    private val policy: ReaderPolicy,
    private val plainHttp: OkHttpClient,
    private val authHttp: OkHttpClient,
    private val onLink: (String) -> Unit,
    private val onLoaded: (WebView) -> Unit = {},
) : WebViewClient() {
    /** Every request the page made, with the decision; tests read it. */
    val decisions = java.util.concurrent.CopyOnWriteArrayList<Pair<String, ReaderRequest>>()

    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
        val url = request.url.toString()
        // The document we loaded ourselves: WebView serves it from memory.
        if (isReaderDocument(url, request.isForMainFrame)) return null
        val decision = if (request.method == "GET") policy.decide(url) else ReaderRequest.Blocked
        decisions += url to decision
        val client = when (decision) {
            ReaderRequest.ProxyImage -> plainHttp
            ReaderRequest.InlineImage -> authHttp
            ReaderRequest.Blocked -> return blocked()
        }
        return try {
            client.newCall(Request.Builder().url(url).get().build()).execute().use { r ->
                val type = r.body.contentType()
                val length = r.body.contentLength()
                if (!r.isSuccessful || type?.type != "image" || length > MAX_IMAGE_BYTES) return blocked()
                val bytes = r.body.source().let { src ->
                    if (!src.request(MAX_IMAGE_BYTES + 1)) src.buffer.readByteArray() else return blocked()
                }
                WebResourceResponse("${type.type}/${type.subtype}", null, ByteArrayInputStream(bytes))
            }
        } catch (_: Exception) {
            blocked()
        }
    }

    /** Navigations the page attempted (all refused); tests read it. */
    val navigations = java.util.concurrent.CopyOnWriteArrayList<String>()

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        val url = request.url.toString()
        navigations += url
        if (request.hasGesture() && isExternalLink(url)) onLink(url)
        return true
    }

    override fun onPageFinished(view: WebView, url: String?) = onLoaded(view)

    private fun blocked() =
        WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))
}

/**
 * A WebView whose vertical scroll is set only by its [ReaderTouchFrame] (the conversation scrolls, not the
 * body): any scroll of its own, say from the start of a drag, snaps back to [pinnedY]. Sideways panning of
 * wide mail stays free.
 */
class PinnedWebView(context: Context) : WebView(context) {
    var pinnedY = 0
        set(value) {
            field = value
            if (scrollY != value) scrollTo(scrollX, value)
        }

    /** Width of the laid-out page in px (wider than the view for fixed-width mail). */
    fun pageWidth(): Int = computeHorizontalScrollRange()

    override fun onScrollChanged(l: Int, t: Int, oldl: Int, oldt: Int) {
        super.onScrollChanged(l, t, oldl, oldt)
        if (t != pinnedY) scrollTo(l, pinnedY)
    }
}

/** A locked-down reader WebView. */
fun readerWebView(context: Context): PinnedWebView = PinnedWebView(context).also(::lockDown)
