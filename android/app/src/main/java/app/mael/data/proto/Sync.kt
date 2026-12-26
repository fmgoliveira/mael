@file:OptIn(ExperimentalSerializationApi::class)

package app.mael.data.proto

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

// Mirrors crates/mael-proto/src/{sync,read}.rs.

@Serializable
data class Upserts(
    val accounts: List<Account> = emptyList(),
    val identities: List<Identity> = emptyList(),
    val mailboxes: List<Mailbox> = emptyList(),
    val threads: List<ThreadSummary> = emptyList(),
    val messages: List<Message> = emptyList(),
    val settings: List<Setting> = emptyList(),
    val signatures: List<Signature> = emptyList(),
    val templates: List<Template> = emptyList(),
    val views: List<View> = emptyList(),
    val outbox: List<ScheduledSend> = emptyList(),
    val rules: List<Rule> = emptyList(),
)

@Serializable
data class Deletes(
    val accounts: List<AccountId> = emptyList(),
    val identities: List<IdentityId> = emptyList(),
    val mailboxes: List<MailboxId> = emptyList(),
    val threads: List<ThreadId> = emptyList(),
    val messages: List<MessageId> = emptyList(),
    val signatures: List<String> = emptyList(),
    val templates: List<String> = emptyList(),
    val views: List<String> = emptyList(),
    val outbox: List<String> = emptyList(),
    val rules: List<String> = emptyList(),
)

/** `GET /api/v1/changes?since=<state>`. */
@Serializable
data class ChangesResponse(
    val state: Long,
    @SerialName("has_more") val hasMore: Boolean,
    val upserts: Upserts,
    val deletes: Deletes,
)

/** Message on `WS /api/v1/events`: never mail data, only "go fetch". */
@Serializable
@JsonClassDiscriminator("t")
sealed interface ServerEvent {
    @Serializable @SerialName("state") data class State(val state: Long) : ServerEvent

    @Serializable
    @SerialName("account_status")
    data class AccountStatusChanged(
        @SerialName("account_id") val accountId: AccountId,
        val status: AccountStatus,
    ) : ServerEvent
}

@Serializable
data class ThreadPage(
    val threads: List<ThreadSummary>,
    @SerialName("next_cursor") val nextCursor: String? = null,
)

@Serializable
data class ThreadDetail(val thread: ThreadSummary, val messages: List<Message>)

@Serializable
data class AttachmentInfo(
    val id: String,
    val filename: String? = null,
    val mime: String,
    val size: Long,
    @SerialName("content_id") val contentId: String? = null,
    val inline: Boolean,
)

@Serializable
enum class UnsubscribeMethod {
    @SerialName("one_click") OneClick,
    @SerialName("mailto") Mailto,
    @SerialName("url") Url,
}

@Serializable
data class UnsubscribeInfo(val method: UnsubscribeMethod, val url: String? = null)

/** Sanitized body: render only in the sandboxed WebView. */
@Serializable
data class MessageBody(
    @SerialName("message_id") val messageId: MessageId,
    val html: String? = null,
    val text: String? = null,
    val attachments: List<AttachmentInfo>,
    val unsubscribe: UnsubscribeInfo? = null,
    val invite: Invite? = null,
)

/** What the organizer's calendar part says. */
@Serializable
enum class InviteMethod {
    @SerialName("request") Request,
    @SerialName("cancel") Cancel,
    @SerialName("reply") Reply,
    @SerialName("other") Other,
}

/** How a person answers an invitation. */
@Serializable
enum class RsvpResponse {
    @SerialName("accepted") Accepted,
    @SerialName("tentative") Tentative,
    @SerialName("declined") Declined,
}

/**
 * A start or end time as the invitation wrote it: `YYYY-MM-DD` for a whole day, else
 * `YYYY-MM-DDTHH:MM:SS`, ending in `Z` when UTC; without `Z` it is wall-clock time in [timeZone].
 */
@Serializable
data class InviteTime(
    val iso: String,
    @SerialName("time_zone") val timeZone: String? = null,
    @SerialName("all_day") val allDay: Boolean,
)

/** A person invited to the event. */
@Serializable
data class InviteAttendee(val address: Address, val status: RsvpResponse? = null)

/** A calendar invitation, cancellation or answer found in a message. */
@Serializable
data class Invite(
    val method: InviteMethod,
    val title: String,
    val start: InviteTime? = null,
    val end: InviteTime? = null,
    val location: String? = null,
    val description: String? = null,
    val organizer: Address? = null,
    val attendees: List<InviteAttendee>,
    val recurring: Boolean,
    @SerialName("my_status") val myStatus: RsvpResponse? = null,
    @SerialName("can_respond") val canRespond: Boolean,
    /** Busy events in the person's calendars that overlap this one (empty without calendar access). */
    val conflicts: List<ConflictRef> = emptyList(),
)

/** `POST /api/v1/messages/{id}/rsvp`. */
@Serializable
data class RsvpRequest(val response: RsvpResponse)

@Serializable
data class DraftList(val drafts: List<Draft>)
