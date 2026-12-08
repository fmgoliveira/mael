package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Mirrors crates/mael-proto/src/library.rs (the parts the app uses).

@Serializable
data class Signature(val id: String, val name: String, val html: String)

@Serializable
data class Template(val id: String, val name: String, val subject: String? = null, val html: String)

@Serializable
enum class ViewGroup {
    @SerialName("none") None,
    @SerialName("sender") Sender,
    @SerialName("label") Label,
    @SerialName("date") Date,
    @SerialName("category") Category,
}

@Serializable
enum class ViewSort {
    @SerialName("date_desc") DateDesc,
    @SerialName("date_asc") DateAsc,
    @SerialName("unread_first") UnreadFirst,
}

@Serializable
data class View(
    val id: String,
    val name: String,
    val icon: String? = null,
    val filter: String,
    @SerialName("group_by") val groupBy: ViewGroup = ViewGroup.None,
    val sort: ViewSort = ViewSort.DateDesc,
    val position: Long,
)

@Serializable
data class ReplyIdentity(@SerialName("identity_id") val identityId: IdentityId)

@Serializable
data class ContactSuggestion(val name: String? = null, val email: String)

@Serializable
data class ContactSuggestions(val suggestions: List<ContactSuggestion>)

/** `POST /search/remote` body: asks the mail providers for older matches. */
@Serializable
data class RemoteSearchRequest(val q: String)

@Serializable
data class RemoteSearchResponse(val imported: Int, val failed: Int)
