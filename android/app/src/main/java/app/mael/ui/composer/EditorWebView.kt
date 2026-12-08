package app.mael.ui.composer

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import java.io.IOException
import okhttp3.OkHttpClient
import okhttp3.Request

/** The origin the editor bundle is served from; it exists only inside this WebView. */
const val EDITOR_ORIGIN = "https://editor.mael.invalid/"

/**
 * Serves the editor bundle (assets/editor, built by `npm run build:editor`) and nothing else: any other
 * request gets an empty 403, and the page can never navigate away. Pure so it can be unit tested.
 */
object EditorAssets {
    private val TYPES = mapOf(
        "html" to "text/html",
        "js" to "text/javascript",
        "css" to "text/css",
        "woff2" to "font/woff2",
    )

    /** The asset path for a request URL, or null when the URL is not part of the bundle. */
    fun assetFor(url: String): String? {
        if (!url.startsWith(EDITOR_ORIGIN)) return null
        val path = url.removePrefix(EDITOR_ORIGIN).substringBefore('?').substringBefore('#').ifEmpty { "index.html" }
        if (path.contains("..") || path.contains('/') || path.contains('\\')) return null
        val ext = path.substringAfterLast('.', "")
        return if (ext in TYPES) "editor/$path" else null
    }

    fun mimeFor(asset: String): String = TYPES[asset.substringAfterLast('.')] ?: "application/octet-stream"
}

/** Receives the page's messages on the WebView's bridge thread. */
private class BridgeInterface(private val bridge: EditorBridge) {
    @JavascriptInterface
    fun post(json: String) = bridge.onMessage(json)
}

private class EditorClient(
    private val context: Context,
    private val bridge: EditorBridge,
    private val images: OkHttpClient?,
) : WebViewClient() {
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
        val url = request.url.toString()
        if (images != null && request.method == "GET" && url in bridge.ownImages) return picture(images, url)
        val asset = (if (request.method == "GET") EditorAssets.assetFor(request.url.toString()) else null) ?: return blocked()
        return try {
            val bytes = context.assets.open(asset).use { it.readBytes() }
            WebResourceResponse(EditorAssets.mimeFor(asset), "utf-8", ByteArrayInputStream(bytes))
        } catch (_: IOException) {
            blocked()
        }
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean = true

    /** A picture of the person's own signature or text: fetched without cookies or referrer, images only. */
    private fun picture(http: OkHttpClient, url: String): WebResourceResponse = try {
        http.newCall(Request.Builder().url(url).get().build()).execute().use { r ->
            val type = r.body.contentType()
            // SVG can carry script; the page never needs more than a few MB for a signature.
            if (!r.isSuccessful || type?.type != "image" || type.subtype.startsWith("svg") || r.body.contentLength() > MAX_PICTURE) {
                return blocked()
            }
            val src = r.body.source()
            if (src.request(MAX_PICTURE + 1)) return blocked()
            WebResourceResponse("${type.type}/${type.subtype}", null, ByteArrayInputStream(src.buffer.readByteArray()))
        }
    } catch (_: Exception) {
        blocked()
    }

    private fun blocked() =
        WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))

    private companion object {
        const val MAX_PICTURE = 5L * 1024 * 1024
    }
}

/**
 * The composer's editor WebView. JavaScript is on (it runs our own bundle only); file and content access,
 * storage, popups and cookies are off, and only the bundle can load, plus, with [images], the https pictures
 * of the person's own signature and text ([EditorBridge.ownImages]); quoted mail's pictures stay blocked.
 */
@SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
fun editorWebView(context: Context, bridge: EditorBridge, images: OkHttpClient? = null): WebView = WebView(context).apply {
    settings.apply {
        javaScriptEnabled = true
        javaScriptCanOpenWindowsAutomatically = false
        setSupportMultipleWindows(false)
        allowFileAccess = false
        allowContentAccess = false
        domStorageEnabled = false
        setGeolocationEnabled(false)
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        cacheMode = WebSettings.LOAD_NO_CACHE
        setSupportZoom(false)
    }
    android.webkit.CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)
    setBackgroundColor(Color.TRANSPARENT)
    webViewClient = EditorClient(context.applicationContext, bridge, images)
    addJavascriptInterface(BridgeInterface(bridge), "MaelBridge")
    val view = this
    // The main looper, not view.post: a view not (yet) in a window holds posted work until it is attached.
    val main = android.os.Handler(android.os.Looper.getMainLooper())
    val runner = ScriptRunner { script, result -> main.post { view.evaluateJavascript(script) { result(it) } } }
    view.tag = runner
    bridge.attach(runner)
    loadUrl(EDITOR_ORIGIN + "index.html")
}
