package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Mirrors the settings-side shapes of crates/mael-proto (accounts, identities, devices, OAuth, rules).

/** A signed-in device (`GET /api/v1/auth/devices`). */
@Serializable
data class Device(
    val id: String,
    val name: String,
    val platform: Platform,
    @SerialName("created_at") val createdAt: Timestamp,
    @SerialName("last_seen_at") val lastSeenAt: Timestamp? = null,
    val current: Boolean = false,
)

/** Body of `PATCH /api/v1/accounts/{id}`: only the fields given change. */
@Serializable
data class AccountPatch(val name: String? = null, val color: Int? = null)

/** Body of `PUT /api/v1/accounts/order`. */
@Serializable
data class ReorderAccountsRequest(val ids: List<AccountId>)

@Serializable
enum class ConnectionSecurity {
    @SerialName("tls") Tls,
    @SerialName("starttls") StartTls,
    @SerialName("plain") Plain,
}

/** IMAP and SMTP details of a new account. */
@Serializable
data class ImapSettings(
    @SerialName("imap_host") val imapHost: String,
    @SerialName("imap_port") val imapPort: Int,
    @SerialName("imap_security") val imapSecurity: ConnectionSecurity,
    @SerialName("smtp_host") val smtpHost: String,
    @SerialName("smtp_port") val smtpPort: Int,
    @SerialName("smtp_security") val smtpSecurity: ConnectionSecurity,
    val username: String,
    val password: String,
) {
    override fun toString() = "ImapSettings($imapHost:$imapPort, $smtpHost:$smtpPort, ..)"
}

/** Body of `POST /api/v1/accounts`. */
@Serializable
data class CreateAccountRequest(
    val provider: Provider,
    val name: String,
    @SerialName("sender_name") val senderName: String? = null,
    val email: String,
    val color: Int? = null,
    val imap: ImapSettings? = null,
)

/** Which OAuth providers the server has credentials for. */
@Serializable
data class OAuthProviders(val google: Boolean = false, val microsoft: Boolean = false)

@Serializable
data class OAuthStartRequest(@SerialName("account_id") val accountId: AccountId? = null)

@Serializable
data class OAuthStartResponse(val url: String)

/** Body of `PATCH /api/v1/identities/{id}`; an empty signature id clears it. */
@Serializable
data class IdentityPatch(
    val name: String? = null,
    @SerialName("is_default") val isDefault: Boolean? = null,
    @SerialName("signature_new") val signatureNew: String? = null,
    @SerialName("signature_reply") val signatureReply: String? = null,
    val hidden: Boolean? = null,
)

/** Body of `POST /api/v1/accounts/{id}/identities`. */
@Serializable
data class IdentityCreate(val name: String, val email: String)

/** Answer of `POST /api/v1/rules/test`. */
@Serializable
data class RuleTest(val matches: Int)

/** Body of `POST /api/v1/rules/order`. */
@Serializable
data class RuleOrder(val ids: List<String>)
