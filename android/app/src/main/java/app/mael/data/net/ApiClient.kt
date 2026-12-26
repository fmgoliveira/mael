package app.mael.data.net

import app.mael.data.auth.toApiException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaTypeOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.source

/**
 * JSON calls to `/api/v1/…` on the signed-in server. [http] adds the bearer token and refreshes it
 * on a 401 (see `AuthInterceptor`); [baseUrl] reads the server URL of the current session.
 */
class ApiClient(
    private val http: OkHttpClient,
    private val baseUrl: suspend () -> HttpUrl?,
) {
    /** Absolute URL of an API path, e.g. `threads?view=x`. Throws [NotSignedIn] when signed out. */
    suspend fun url(path: String): HttpUrl = (baseUrl() ?: throw NotSignedIn()).api(path.removePrefix("/"))

    suspend fun <T> get(path: String, serializer: KSerializer<T>): T = call(Request.Builder().url(url(path)).get(), serializer)

    suspend fun <B, T> post(path: String, body: B, bodySerializer: KSerializer<B>, serializer: KSerializer<T>): T =
        call(Request.Builder().url(url(path)).post(json(body, bodySerializer)), serializer)

    /** `POST` without a body that answers with one. */
    suspend fun <T> postEmpty(path: String, serializer: KSerializer<T>): T =
        call(Request.Builder().url(url(path)).post(ByteArray(0).toRequestBody(null)), serializer)

    suspend fun <B> put(path: String, body: B, bodySerializer: KSerializer<B>) {
        call<Unit>(Request.Builder().url(url(path)).put(json(body, bodySerializer)), null)
    }

    /** `POST` whose answer, if any, is ignored. */
    suspend fun <B> postIgnoring(path: String, body: B, bodySerializer: KSerializer<B>) {
        call<Unit>(Request.Builder().url(url(path)).post(json(body, bodySerializer)), null)
    }

    /** `PUT` that answers with a body. */
    suspend fun <B, T> putFor(path: String, body: B, bodySerializer: KSerializer<B>, serializer: KSerializer<T>): T =
        call(Request.Builder().url(url(path)).put(json(body, bodySerializer)), serializer)

    /** `PATCH` with a JSON body; the answer, if any, is ignored. */
    suspend fun <B> patch(path: String, body: B, bodySerializer: KSerializer<B>) {
        call<Unit>(Request.Builder().url(url(path)).patch(json(body, bodySerializer)), null)
    }

    /** `PATCH` that answers with a body. */
    suspend fun <B, T> patchFor(path: String, body: B, bodySerializer: KSerializer<B>, serializer: KSerializer<T>): T =
        call(Request.Builder().url(url(path)).patch(json(body, bodySerializer)), serializer)

    suspend fun delete(path: String) {
        call<Unit>(Request.Builder().url(url(path)).delete(), null)
    }

    /** Uploads a raw body (a draft attachment): the media type goes in `Content-Type`. */
    suspend fun <T> upload(path: String, bytes: ByteArray, mime: String, serializer: KSerializer<T>): T =
        call(Request.Builder().url(url(path)).post(bytes.toRequestBody(mime.toMediaTypeOrNull())), serializer)

    /**
     * Uploads a big file from a stream, so it is never held in memory ([length] -1 when unknown).
     * For `uploads/large`, whose files can only be shared as a link.
     */
    suspend fun <T> uploadStream(
        path: String,
        length: Long,
        mime: String,
        open: () -> java.io.InputStream,
        serializer: KSerializer<T>,
    ): T {
        val body = object : RequestBody() {
            override fun contentType() = mime.toMediaTypeOrNull()
            override fun contentLength() = length
            override fun writeTo(sink: okio.BufferedSink) {
                open().use { sink.writeAll(it.source()) }
            }
        }
        return call(Request.Builder().url(url(path)).post(body), serializer)
    }

    /** Raw bytes of a download (attachments, images), with the response's media type. */
    suspend fun bytes(path: String): Pair<ByteArray, String?> = withContext(Dispatchers.IO) {
        http.newCall(Request.Builder().url(url(path)).get().build()).execute().use { r ->
            if (!r.isSuccessful) throw r.toApiException()
            r.body.bytes() to r.header("Content-Type")
        }
    }

    /** Opens a WebSocket to an API path (`events`); the scheme follows the server's (ws/wss). */
    suspend fun webSocket(path: String, listener: WebSocketListener): WebSocket =
        http.newWebSocket(Request.Builder().url(url(path)).build(), listener)

    private fun <B> json(body: B, serializer: KSerializer<B>): RequestBody =
        MaelJson.encodeToString(serializer, body).toRequestBody(JsonMedia)

    private suspend fun <T> call(builder: Request.Builder, serializer: KSerializer<T>?): T =
        withContext(Dispatchers.IO) {
            http.newCall(builder.build()).execute().use { r ->
                if (!r.isSuccessful) throw r.toApiException()
                @Suppress("UNCHECKED_CAST")
                if (serializer == null) Unit as T else MaelJson.decodeFromString(serializer, r.body.string())
            }
        }
}

/** No session: the caller should be on the login screen. */
class NotSignedIn : java.io.IOException("Not signed in")
