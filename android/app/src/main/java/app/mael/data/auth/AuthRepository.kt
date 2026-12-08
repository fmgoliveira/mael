package app.mael.data.auth

import app.mael.data.net.ApiException
import app.mael.data.net.JsonMedia
import app.mael.data.net.MaelJson
import app.mael.data.net.api
import app.mael.data.net.normalizeServerUrl
import app.mael.data.proto.ApiError
import app.mael.data.proto.LoginRequest
import app.mael.data.proto.Platform
import app.mael.data.proto.RefreshRequest
import app.mael.data.proto.TokenPair
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response

/** Outcome of [AuthRepository.login]. */
sealed interface LoginResult {
    data object Success : LoginResult

    /** The server URL could not be parsed. */
    data object InvalidServerUrl : LoginResult

    /** The server answered with an error ([ApiError.code], e.g. `invalid_credentials`, `rate_limited`). */
    data class Rejected(val code: String, val message: String, val retryAfterSeconds: Long?) : LoginResult

    /** The server could not be reached or did not answer like a Mael server. */
    data class Unreachable(val reason: String) : LoginResult
}

/**
 * Signs this device in and out and keeps its tokens fresh.
 *
 * Access tokens are short-lived; [accessToken] refreshes ahead of expiry and [refresh] rotates the
 * refresh token. A refresh the server refuses (revoked device, reused token) signs the device out.
 */
class AuthRepository(
    private val store: SessionStore,
    private val http: OkHttpClient,
    private val deviceName: String,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val refreshLock = Mutex()

    /** The current session; null when signed out. */
    val session: Flow<Session?> get() = store.session

    /** Signs in with email, password and the current six-digit TOTP code. */
    suspend fun login(serverUrl: String, email: String, password: String, totp: String): LoginResult {
        val base = normalizeServerUrl(serverUrl) ?: return LoginResult.InvalidServerUrl
        val body = LoginRequest(
            email = email.trim(),
            password = password,
            totp = totp.filter(Char::isDigit),
            deviceName = deviceName,
            platform = Platform.Android,
        )
        return try {
            val pair = post(base, "auth/login", MaelJson.encodeToString(LoginRequest.serializer(), body))
            store.save(pair.toSession(base, email.trim()))
            LoginResult.Success
        } catch (e: ApiException) {
            if (e.error != null) {
                LoginResult.Rejected(e.error.code, e.error.message, e.error.retryAfter)
            } else {
                LoginResult.Unreachable("The server answered HTTP ${e.status}. Is this the Mael address?")
            }
        } catch (e: IOException) {
            LoginResult.Unreachable(e.message ?: e.javaClass.simpleName)
        } catch (e: IllegalArgumentException) {
            // Not JSON we understand: probably not a Mael server.
            LoginResult.Unreachable("The answer was not from a Mael server.")
        }
    }

    /**
     * The normalized address of the Mael server at [serverUrl], or null when it is not an address or no
     * Mael server answers `GET /api/v1/health` there with a `status` (web `checkServer`).
     */
    suspend fun checkServer(serverUrl: String): HttpUrl? {
        val base = normalizeServerUrl(serverUrl) ?: return null
        return withContext(Dispatchers.IO) {
            runCatching {
                http.newCall(Request.Builder().url(base.api("health")).build()).execute().use { response ->
                    if (!response.isSuccessful) return@use null
                    val body = MaelJson.parseToJsonElement(response.body.string())
                    val status = (body as? kotlinx.serialization.json.JsonObject)?.get("status")
                    base.takeIf { status is kotlinx.serialization.json.JsonPrimitive && status.isString }
                }
            }.getOrNull()
        }
    }

    /**
     * A usable access token, refreshed first when it expires within [skewMillis]. Null when signed
     * out or when the refresh was refused (the session is then cleared).
     */
    suspend fun accessToken(skewMillis: Long = 30_000): String? {
        val current = store.load() ?: return null
        if (current.accessExpiresAt - skewMillis > now()) return current.accessToken
        return refresh(current.accessToken)
    }

    /**
     * Rotates the tokens. [staleAccessToken] is the token a failed request used: when another
     * caller already refreshed, the newer token is returned without a second refresh. Network
     * errors propagate and keep the session; a refusal clears it.
     */
    suspend fun refresh(staleAccessToken: String?): String? = refreshLock.withLock {
        val current = store.load() ?: return null
        if (staleAccessToken != null && current.accessToken != staleAccessToken) return current.accessToken
        val base = normalizeServerUrl(current.serverUrl) ?: return null
        try {
            val body = MaelJson.encodeToString(RefreshRequest.serializer(), RefreshRequest(current.refreshToken))
            val pair = post(base, "auth/refresh", body)
            val next = pair.toSession(base, current.email)
            store.save(next)
            next.accessToken
        } catch (e: ApiException) {
            if (e.status == 401 || e.status == 403) {
                store.clear()
                null
            } else {
                throw e
            }
        }
    }

    /** Ends the session on the server (best effort) and forgets it here. */
    suspend fun logout() {
        val current = store.load() ?: return
        val base = normalizeServerUrl(current.serverUrl)
        if (base != null) {
            runCatching {
                withContext(Dispatchers.IO) {
                    http.newCall(
                        Request.Builder()
                            .url(base.api("auth/logout"))
                            .header("Authorization", "Bearer ${current.accessToken}")
                            .post(ByteArray(0).toRequestBody(null))
                            .build(),
                    ).execute().close()
                }
            }
        }
        store.clear()
    }

    private suspend fun post(base: HttpUrl, path: String, json: String): TokenPair =
        withContext(Dispatchers.IO) {
            val request = Request.Builder().url(base.api(path)).post(json.toRequestBody(JsonMedia)).build()
            http.newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw response.toApiException()
                MaelJson.decodeFromString(TokenPair.serializer(), response.body.string())
            }
        }

    private fun TokenPair.toSession(base: HttpUrl, email: String) = Session(
        serverUrl = base.toString(),
        email = email,
        deviceId = deviceId,
        accessToken = accessToken,
        accessExpiresAt = now() + accessExpiresIn * 1000,
        refreshToken = refreshToken,
    )
}

/** Reads an [ApiError] body when there is one. */
fun Response.toApiException(): ApiException {
    val error = runCatching { MaelJson.decodeFromString(ApiError.serializer(), body.string()) }.getOrNull()
    return ApiException(code, error)
}
