package app.mael.data.auth

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** A signed-in device: where the server is and the tokens it issued. Stored encrypted only. */
@Serializable
data class Session(
    /** Base URL of the Mael server, ending in `/`. */
    @SerialName("server_url") val serverUrl: String,
    /** The address used to sign in, shown in settings. */
    val email: String,
    @SerialName("device_id") val deviceId: String,
    @SerialName("access_token") val accessToken: String,
    /** Unix milliseconds when [accessToken] stops working. */
    @SerialName("access_expires_at") val accessExpiresAt: Long,
    @SerialName("refresh_token") val refreshToken: String,
) {
    override fun toString() = "Session(serverUrl=$serverUrl, deviceId=$deviceId, ..)"
}
