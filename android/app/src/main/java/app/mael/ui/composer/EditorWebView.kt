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

private class EditorClient(private val context: Context) : WebViewClient() {
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
        val asset = (if (request.method == "GET") EditorAssets.assetFor(request.url.toString()) else null) ?: return blocked()
        return try {
            val bytes = context.assets.open(asset).use { it.readBytes() }
            WebResourceResponse(EditorAssets.mimeFor(asset), "utf-8", ByteArrayInputStream(bytes))
        } catch (_: IOException) {
            blocked()
        }
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean = true

    private fun blocked() =
        WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))
}

/**
 * The composer's editor WebView. JavaScript is on (it runs our own bundle only); file and content access,
 * storage, popups and cookies are off, and only the bundle can load.
 */
@SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
fun editorWebView(context: Context, bridge: EditorBridge): WebView = WebView(context).apply {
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
    webViewClient = EditorClient(context.applicationContext)
    addJavascriptInterface(BridgeInterface(bridge), "MaelBridge")
    val view = this
    // The main looper, not view.post: a view not (yet) in a window holds posted work until it is attached.
    val main = android.os.Handler(android.os.Looper.getMainLooper())
    val runner = ScriptRunner { script, result -> main.post { view.evaluateJavascript(script) { result(it) } } }
    view.tag = runner
    bridge.attach(runner)
    loadUrl(EDITOR_ORIGIN + "index.html")
}
