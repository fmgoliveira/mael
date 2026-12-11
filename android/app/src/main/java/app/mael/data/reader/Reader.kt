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
    /**
     * Drawn on the app's background in the app's colours: plain mail, or (in a dark app) mail that ships a
     * dark theme of its own. Otherwise styled mail keeps its own colours, on a white card in a dark app.
     */
    val native: Boolean,
    /** Styled mail colour-inverted for a dark app (opt-in setting or per-message toggle). */
    val inverted: Boolean = false,
)

private const val PROXY_PREFIX = "/api/v1/img?"

private val DANGEROUS = Regex(
    "<(script|iframe|object|embed|form|noscript|frameset|frame|base|meta|link)\\b[^>]*>(?:.*?</\\1\\s*>)?",
    setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
)
private val EVENT_ATTR = Regex("\\s(on[a-z]+|srcdoc)\\s*=\\s*(\"[^\"]*\"|'[^']*'|[^\\s>]+)", RegexOption.IGNORE_CASE)
private val HELD_IMAGE = Regex("data-mael-src\\s*=\\s*\"([^\"]*)\"", RegexOption.IGNORE_CASE)
private val URL_IN_TEXT = Regex("\\bhttps?://[^\\s<>\"')]+")
private val DARK_STYLE = Regex("<style[^>]*\\bdata-mael-dark\\b[^>]*>(.*?)</style\\s*>", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
private val ANY_STYLE = Regex("<style\\b[^>]*>.*?</style\\s*>", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
private val STYLE_ATTR = Regex("\\sstyle\\s*=\\s*(\"[^\"]*\"|'[^']*')", RegexOption.IGNORE_CASE)
private val STYLED_MARKUP = Regex("<(table|style|center)\\b|\\s(bgcolor|background)\\s*=|<font\\b[^>]*\\scolor\\s*=", RegexOption.IGNORE_CASE)
private val COLOUR_WORD = Regex("color|background|gradient", RegexOption.IGNORE_CASE)

/**
 * Builds the reader document for [body] (web `renderHtml` / `renderText`). [app] is the app's theme, [light] the
 * light one. In a dark app, mail with a dark theme of its own uses it; plain mail takes the app's colours; other
 * styled mail keeps its own colours on a white card, or is colour-inverted when [invert] is on. [card] forces
 * the white card (the mail's own colours) for one message. [fit] below 1 shrinks the whole message so wide,
 * fixed-width mail fits the screen (see [fitFor]). [pinch] above 1 is the person's pinch zoom: the page is scaled as a picture
 * (not CSS zoom, which would re-lay it out narrower and jump between media-query layouts) and pans sideways.
 */
fun readerDocument(
    body: MessageBody,
    allowImages: Boolean,
    origin: HttpUrl,
    app: ReaderColors,
    light: ReaderColors,
    invert: Boolean = false,
    card: Boolean = false,
    fit: Float = 1f,
    pinch: Float = 1f,
): ReaderDocument {
    val html = body.html
    if (html == null) {
        val text = body.text.orEmpty()
        val linked = escapeHtml(text).replace(URL_IN_TEXT) { "<a href=\"${it.value}\">${it.value}</a>" }
        return ReaderDocument(wrap("<div style=\"white-space:pre-wrap\">$linked</div>", origin, allowImages, app, native = true, bare = true), 0, native = true)
    }
    val (prepared, blocked) = prepareHtml(html, allowImages)
    // The message's own dark theme (the server keeps only its dark rules, cleaned) is used when the app is dark.
    val darkCss = DARK_STYLE.find(prepared)?.groupValues?.get(1).orEmpty().replace("<", "")
    var cleaned = prepared.replace(ANY_STYLE, "")
    val ownDark = darkCss.isNotBlank() && app.dark && !card
    val plain = !ownDark && !card && isPlainHtml(cleaned)
    val native = ownDark || plain
    val inverted = !native && invert && app.dark
    // The sender's own fonts and spacing would fight the app's; plain mail takes the app's.
    if (plain) cleaned = cleaned.replace(STYLE_ATTR, "")
    // A dark theme rarely covers everything: dark titles and white wrappers it forgot are fixed up.
    if (ownDark) cleaned = fillDarkGaps(cleaned)
    // White paper behind the text is not design: the message sits on the app's surface, in any theme.
    if (!card && !ownDark && !plain) cleaned = stripPaper(cleaned)
    val extra = buildString {
        if (ownDark) append(darkCss)
        if (fit < 1f) append("html { zoom: $fit; }")
        if (pinch > 1f) append("html { transform: scale($pinch); transform-origin: 0 0; }")
        if (inverted) append(invertCss(app))
    }
    val colors = if (native) app else light
    val bare = native || !app.dark || inverted
    return ReaderDocument(wrap(cleaned, origin, allowImages, colors, native, bare, extra), blocked, native, inverted)
}

/**
 * The zoom that makes a page [pageWidth] px wide fit a view [viewWidth] px wide, or 1 when it fits already. Fixed-width
 * mail (a 600 px table on a 360 px phone) would need sideways panning otherwise. Never shrinks below 40 %.
 */
fun fitFor(pageWidth: Int, viewWidth: Int): Float {
    if (viewWidth <= 0 || pageWidth <= viewWidth + 2) return 1f
    return (viewWidth.toFloat() / pageWidth * 0.995f).coerceAtLeast(0.4f)
}

/**
 * A signature of the person's own, for previews (settings): no card or fill of its own unless its HTML sets
 * one, the app's text colours, and its own https pictures may load (web `SignaturePreview`). Active content
 * is still removed, and the page still runs no script.
 */
fun signatureDocument(html: String, origin: HttpUrl, app: ReaderColors): ReaderDocument {
    val cleaned = html.replace(DANGEROUS, "").replace(EVENT_ATTR, "")
    return ReaderDocument(wrap(cleaned, origin, allowImages = false, t = app, native = true, bare = true, ownImages = true), 0, native = true)
}

private val OWN_IMG = Regex("""<img\b[^>]*?\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)')""", RegexOption.IGNORE_CASE)

/** The https picture addresses in [html] (entities decoded as a page reads them): the person's own pictures. */
fun httpsImageSources(html: String): Set<String> =
    OWN_IMG.findAll(html).mapNotNull { m ->
        m.groupValues[1].ifEmpty { m.groupValues[2] }
            .replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").trim()
            .takeIf { it.startsWith("https://", ignoreCase = true) }
    }.toSet()

/** How a body can look in a dark app: in the app's colours (no choice to make), its own dark theme, or styled mail. */
enum class DarkLook { Plain, OwnDark, Styled }

/** Which [DarkLook] [body] has; the reader offers "Original colours" / "Dark version" for the last two. */
fun darkLook(body: MessageBody): DarkLook {
    val html = body.html ?: return DarkLook.Plain
    if (DARK_STYLE.containsMatchIn(html)) return DarkLook.OwnDark
    return if (isPlainHtml(html.replace(ANY_STYLE, ""))) DarkLook.Plain else DarkLook.Styled
}

/**
 * A message with no styling of its own (no colours, tables or style sheets; images are fine) is "plain": it
 * reads on the app's own background and colours instead of a white card (web `isPlainHtml`).
 */
fun isPlainHtml(html: String): Boolean {
    if (STYLED_MARKUP.containsMatchIn(html)) return false
    return STYLE_ATTR.findAll(html).none { COLOUR_WORD.containsMatchIn(it.groupValues[1]) }
}

/** `#rrggbb` with every channel inverted, so that after the page's invert filter it shows [hex]. */
fun invertHex(hex: String): String {
    val v = hex.removePrefix("#").take(6).toIntOrNull(16) ?: return "#000000"
    return "#%06x".format(0xFFFFFF - v)
}

/** The inverted reader: the whole page flipped (hue kept), its text pre-inverted, images flipped back. */
private fun invertCss(t: ReaderColors): String =
    "html { filter: invert(1) hue-rotate(180deg); } body { color: ${invertHex(t.ink)}; } img { filter: invert(1) hue-rotate(180deg); }"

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
fun readerCsp(origin: HttpUrl, allowImages: Boolean, ownImages: Boolean = false): String {
    val root = origin.newBuilder().encodedPath("/").build().toString().trimEnd('/')
    val img = buildString {
        append("data: $root/api/v1/messages/")
        if (allowImages) append(" $root/api/v1/img")
        if (ownImages) append(" https:")
    }
    return "default-src 'none'; img-src $img; style-src 'unsafe-inline'; font-src data:"
}

/** [bare]: no fill of its own, the message sits on the app's card (always, except a white card in a dark app). */
private fun wrap(
    bodyHtml: String,
    origin: HttpUrl,
    allowImages: Boolean,
    t: ReaderColors,
    native: Boolean,
    bare: Boolean,
    extraCss: String = "",
    ownImages: Boolean = false,
): String = buildString {
    append("<!doctype html><html><head><meta charset=\"utf-8\">")
    append("<meta http-equiv=\"Content-Security-Policy\" content=\"${escapeHtml(readerCsp(origin, allowImages, ownImages))}\">")
    append("<meta name=\"referrer\" content=\"no-referrer\">")
    append("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">")
    append("<title>Message</title><style>")
    append(
        """
        :root { color-scheme: ${if (native && t.dark) "dark" else "light"}; }
        html, body { margin: 0; padding: 0; background: ${if (bare) "transparent" else t.bg}; }
        body { font: 13px/1.5 Arial, Helvetica, sans-serif; color: ${t.ink}; overflow-wrap: anywhere; word-break: break-word; padding: ${if (bare) "0" else "12px"}; }
        body > * { max-width: 100%; }
        img { max-width: 100%; height: auto; }
        table { max-width: 100%; }
        a { color: ${t.accentInk}; }
        pre, code { white-space: pre-wrap; font-family: monospace; }
        img[data-mael-src]:not([src]) { display: inline-block; min-width: 24px; min-height: 24px; background: ${t.bgInset}; outline: 1px dashed ${t.lineStrong}; }
        blockquote { margin: 8px 0 8px 4px; padding-left: 12px; border-left: 3px solid ${t.lineStrong}; color: ${t.inkMuted}; }
        """.trimIndent(),
    )
    append(extraCss)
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
/** [own]: exact https picture addresses of the person's own markup (a signature preview), fetched like proxied ones. */
class ReaderPolicy(private val server: HttpUrl, private val allowImages: Boolean, private val own: Set<String> = emptySet()) {
    private val proxy = server.api("img")
    private val messages = server.api("messages/")

    fun decide(url: String): ReaderRequest {
        val u = url.toHttpUrlOrNull() ?: return ReaderRequest.Blocked
        if (url in own && u.scheme == "https" && u.username.isEmpty() && u.password.isEmpty()) return ReaderRequest.ProxyImage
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
