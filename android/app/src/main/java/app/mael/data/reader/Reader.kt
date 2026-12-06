package app.mael.data.reader

import app.mael.data.net.api
import app.mael.data.proto.MessageBody
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * Turns a message body into the document shown in the reader WebView (port of web `mail/render.ts`).
 *
 * The server already sanitizes HTML (allow-list, no scripts). This is the second and third wall: the WebView
 * runs with JavaScript off and no file or content access, every request it makes goes through [ReaderPolicy]
 * (which only lets the image proxy and inline images through), and a CSP says the same.
 */

/** Colours of the reader page, as `#rrggbb`. */
data class ReaderColors(
    val bg: String,
    val bgInset: String,
    val accentSoft: String,
    val accentInk: String,
    val ink: String,
    val inkMuted: String,
    val lineStrong: String,
    val dark: Boolean,
)

/** The document for the WebView. */
data class ReaderDocument(
    val html: String,
    /** Remote images held back until the person allows them. */
    val blockedImages: Int,
    /** Drawn in the app's colours (plain text) rather than on a white card (styled HTML). */
    val native: Boolean,
)

private const val PROXY_PREFIX = "/api/v1/img?"

private val DANGEROUS = Regex(
    "<(script|iframe|object|embed|form|noscript|frameset|frame|base|meta|link)\\b[^>]*>(?:.*?</\\1\\s*>)?",
    setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
)
private val EVENT_ATTR = Regex("\\s(on[a-z]+|srcdoc)\\s*=\\s*(\"[^\"]*\"|'[^']*'|[^\\s>]+)", RegexOption.IGNORE_CASE)
private val HELD_IMAGE = Regex("data-mael-src\\s*=\\s*\"([^\"]*)\"", RegexOption.IGNORE_CASE)
private val URL_IN_TEXT = Regex("\\bhttps?://[^\\s<>\"')]+")

/** Builds the reader document for [body]. [light] is used for styled HTML, [app] for plain text. */
fun readerDocument(body: MessageBody, allowImages: Boolean, origin: HttpUrl, app: ReaderColors, light: ReaderColors): ReaderDocument {
    val html = body.html
    return if (html != null) {
        val (cleaned, blocked) = prepareHtml(html, allowImages)
        ReaderDocument(wrap(cleaned, origin, allowImages, light), blocked, native = false)
    } else {
        val text = body.text.orEmpty()
        val linked = escapeHtml(text).replace(URL_IN_TEXT) { "<a href=\"${it.value}\">${it.value}</a>" }
        ReaderDocument(wrap("<div style=\"white-space:pre-wrap\">$linked</div>", origin, allowImages, app), 0, native = true)
    }
}

/**
 * Removes active content (belt and braces: the server already did) and decides what happens to remote images.
 * Returns the HTML and how many images were held back.
 */
internal fun prepareHtml(html: String, allowImages: Boolean): Pair<String, Int> {
    var out = html.replace(DANGEROUS, "").replace(EVENT_ATTR, "")
    var blocked = 0
    out = out.replace(HELD_IMAGE) { m ->
        val url = m.groupValues[1].replace("&amp;", "&")
        when {
            // Only the server's signed proxy URLs may ever load; anything else is dropped outright.
            !url.startsWith(PROXY_PREFIX) -> { blocked++; "" }
            allowImages -> "src=\"${m.groupValues[1]}\""
            else -> { blocked++; m.value }
        }
    }
    return out to blocked
}

/** The Content-Security-Policy of the reader document. */
fun readerCsp(origin: HttpUrl, allowImages: Boolean): String {
    val root = origin.newBuilder().encodedPath("/").build().toString().trimEnd('/')
    val img = buildString {
        append("data: $root/api/v1/messages/")
        if (allowImages) append(" $root/api/v1/img")
    }
    return "default-src 'none'; img-src $img; style-src 'unsafe-inline'; font-src data:"
}

private fun wrap(bodyHtml: String, origin: HttpUrl, allowImages: Boolean, t: ReaderColors): String = buildString {
    append("<!doctype html><html><head><meta charset=\"utf-8\">")
    append("<meta http-equiv=\"Content-Security-Policy\" content=\"${escapeHtml(readerCsp(origin, allowImages))}\">")
    append("<meta name=\"referrer\" content=\"no-referrer\">")
    append("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">")
    append("<title>Message</title><style>")
    append(
        """
        :root { color-scheme: ${if (t.dark) "dark" else "light"}; }
        html, body { margin: 0; padding: 0; background: ${t.bg}; }
        body { font: 15px/1.55 Inter, Roboto, system-ui, sans-serif; color: ${t.ink}; overflow-wrap: anywhere; word-break: break-word; padding: 12px; }
        body > * { max-width: 100%; }
        img { max-width: 100%; height: auto; }
        table { max-width: 100%; }
        a { color: ${t.accentInk}; }
        pre, code { white-space: pre-wrap; font-family: monospace; }
        img[data-mael-src]:not([src]) { display: inline-block; min-width: 24px; min-height: 24px; background: ${t.bgInset}; outline: 1px dashed ${t.lineStrong}; }
        blockquote { margin: 8px 0 8px 4px; padding-left: 12px; border-left: 3px solid ${t.lineStrong}; color: ${t.inkMuted}; }
        """.trimIndent(),
    )
    append("</style></head><body>")
    append(bodyHtml)
    append("</body></html>")
}

fun escapeHtml(s: String): String =
    s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")

/** What the reader does with a request the page makes. */
enum class ReaderRequest {
    /** A remote image through the server's signed proxy (no token needed); only after the person allowed images. */
    ProxyImage,

    /** An inline (`cid:`) image of a message; fetched with the bearer token. */
    InlineImage,

    /** Everything else: answered with an empty 403, so the WebView never touches the network itself. */
    Blocked,
}

/** Decides every request of one reader page. [server] is the signed-in server's base URL. */
class ReaderPolicy(private val server: HttpUrl, private val allowImages: Boolean) {
    private val proxy = server.api("img")
    private val messages = server.api("messages/")

    fun decide(url: String): ReaderRequest {
        val u = url.toHttpUrlOrNull() ?: return ReaderRequest.Blocked
        if (u.scheme != server.scheme || u.host != server.host || u.port != server.port) return ReaderRequest.Blocked
        if (u.username.isNotEmpty() || u.password.isNotEmpty()) return ReaderRequest.Blocked
        val path = u.encodedPath
        if (path == proxy.encodedPath) return if (allowImages) ReaderRequest.ProxyImage else ReaderRequest.Blocked
        if (path.startsWith(messages.encodedPath)) {
            val rest = path.removePrefix(messages.encodedPath).split('/')
            // <message id>/inline/<cid>
            if (rest.size == 3 && rest[0].isNotEmpty() && rest[1] == "inline" && rest[2].isNotEmpty() && u.query == null) {
                return ReaderRequest.InlineImage
            }
        }
        return ReaderRequest.Blocked
    }
}

/**
 * The reader's own document: WebView routes the page given to `loadDataWithBaseURL` through request
 * interception as a main-frame `data:text/html` URL. It is the only main-frame load a reader ever makes
 * (every navigation is refused), so it is let through; a `data:` frame inside the mail is not.
 */
fun isReaderDocument(url: String, mainFrame: Boolean): Boolean = mainFrame && url.startsWith("data:text/html")

/** Links the person taps: opened outside the app, and only these schemes. */
fun isExternalLink(url: String): Boolean {
    val scheme = url.substringBefore(':', "").lowercase()
    return scheme == "https" || scheme == "http" || scheme == "mailto"
}
