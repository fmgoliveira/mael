package app.mael.ui.composer

import app.mael.ui.nav.Routes
import java.net.URLDecoder

private val ADDRESS = Regex("""^[^\s@<>]+@[^\s@<>]+$""")

private fun decode(s: String): String = try {
    URLDecoder.decode(s.replace("+", " "), "UTF-8")
} catch (_: IllegalArgumentException) {
    s
}

/**
 * A `mailto:` link as a prefilled composer (RFC 6068; port of web `platform/mailto.ts`): addresses in the
 * path and in `to=`, plus `cc`, `bcc`, `subject` and `body`. Null for any other scheme.
 */
fun parseMailto(url: String): Routes.Composer? {
    val trimmed = url.trim()
    if (!trimmed.startsWith("mailto:", ignoreCase = true)) return null
    val rest = trimmed.substring("mailto:".length)
    val q = rest.indexOf('?')
    fun list(s: String?) = s.orEmpty().split(',').map { decode(it).trim() }.filter { ADDRESS.matches(it) }
    val params = LinkedHashMap<String, String>()
    if (q >= 0) {
        for (part in rest.substring(q + 1).split('&')) {
            val eq = part.indexOf('=')
            val key = (if (eq < 0) part else part.substring(0, eq)).lowercase()
            if (key.isNotEmpty() && key !in params) params[key] = if (eq < 0) "" else part.substring(eq + 1)
        }
    }
    val to = list(if (q >= 0) rest.substring(0, q) else rest) + list(params["to"])
    val cc = list(params["cc"])
    val bcc = list(params["bcc"])
    // Headers cannot carry line breaks: a crafted link must not inject one.
    val subject = params["subject"]?.let { decode(it).replace(Regex("[\r\n]+"), " ").trim() }?.ifEmpty { null }
    val body = params["body"]?.let { decode(it).replace(Regex("\r\n?"), "\n") }
    return Routes.Composer(
        to = to.joinToString(", ").ifEmpty { null },
        cc = cc.joinToString(", ").ifEmpty { null },
        bcc = bcc.joinToString(", ").ifEmpty { null },
        subject = subject,
        body = body,
    )
}

/** At most this many files from one share, and this much shared text. */
const val MAX_SHARED_FILES = 20
const val MAX_SHARED_TEXT = 100_000

/**
 * Whether a shared file may be read: only `content:` URIs of other apps. A `file:` URI, or one of this
 * app's own providers, could make Mael attach its own private files (its database, its tokens).
 */
fun isShareableUri(scheme: String?, authority: String?, ownPackage: String): Boolean =
    scheme.equals("content", ignoreCase = true) &&
        !authority.isNullOrBlank() &&
        authority.split(';').none { it == ownPackage || it.startsWith("$ownPackage.") }
