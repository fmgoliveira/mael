package app.mael.data.net

import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * Turns what a person typed on the login screen into the server's base URL.
 *
 * `mail.example.com` becomes `https://mail.example.com/`; a trailing `/api/v1` or slash is dropped;
 * `http://` is kept for a server on the local network or the emulator host (`10.0.2.2`).
 * Returns null when the text is not a usable URL.
 */
fun normalizeServerUrl(input: String): HttpUrl? {
    var text = input.trim()
    if (text.isEmpty()) return null
    if (!text.contains("://")) text = "https://$text"
    text = text.trimEnd('/')
    if (text.endsWith("/api/v1")) text = text.removeSuffix("/api/v1")
    val url = text.toHttpUrlOrNull() ?: return null
    if (url.host.isEmpty()) return null
    return url.newBuilder().query(null).fragment(null).build().let {
        if (it.encodedPath.endsWith("/")) it else it.newBuilder().addPathSegment("").build()
    }
}

/** `base` + `api/v1/` + [path] (path without a leading slash, may contain a query). */
fun HttpUrl.api(path: String): HttpUrl =
    requireNotNull(resolve("api/v1/$path")) { "bad API path" }
