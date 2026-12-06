package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Mirrors crates/mael-proto/src/auth.rs. Field names are the wire names (snake_case).

/** Kind of client a device is. */
@Serializable
enum class Platform {
    @SerialName("web") Web,
    @SerialName("windows") Windows,
    @SerialName("android") Android,
}

/** Body of `POST /api/v1/auth/login`. */
@Serializable
data class LoginRequest(
    val email: String,
    val password: String,
    val totp: String,
    @SerialName("device_name") val deviceName: String,
    val platform: Platform,
) {
    override fun toString() = "LoginRequest(email=$email, deviceName=$deviceName, platform=$platform, ..)"
}

/** Response of login and refresh. */
@Serializable
data class TokenPair(
    @SerialName("access_token") val accessToken: String,
    @SerialName("access_expires_in") val accessExpiresIn: Long,
    @SerialName("refresh_token") val refreshToken: String,
    @SerialName("device_id") val deviceId: String,
) {
    override fun toString() = "TokenPair(deviceId=$deviceId, ..)"
}

/** Body of `POST /api/v1/auth/refresh`. */
@Serializable
data class RefreshRequest(@SerialName("refresh_token") val refreshToken: String) {
    override fun toString() = "RefreshRequest(..)"
}

/** Generic error body for all non-2xx API responses. */
@Serializable
data class ApiError(
    val code: String,
    val message: String,
    @SerialName("retry_after") val retryAfter: Long? = null,
)

/** Body of `PUT /api/v1/push/token`. */
@Serializable
data class PushTokenRequest(val token: String) {
    override fun toString() = "PushTokenRequest(..)"
}

/** Response of `GET /api/v1/push/status`. */
@Serializable
data class PushStatus(val enabled: Boolean, val registered: Boolean)

/** First message a client sends on `WS /api/v1/events`. */
@Serializable
data class EventsAuth(val token: String) {
    override fun toString() = "EventsAuth(..)"
}
