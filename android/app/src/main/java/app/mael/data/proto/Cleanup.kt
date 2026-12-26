package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Mirrors crates/mael-proto/src/cleanup.rs (newsletter cleanup, issue #117).

/** How the newsletter list is ordered. */
@Serializable
enum class NewsletterSort(val query: String) {
    @SerialName("volume") Volume("volume"),
    @SerialName("open_rate") OpenRate("open_rate"),
    @SerialName("last_received") LastReceived("last_received"),
}

/** One subscription sender with what it sent in the chosen window. */
@Serializable
data class NewsletterSender(
    val email: String,
    val name: String? = null,
    val domain: String,
    val received: Int,
    /** Conversations not in Trash or Spam yet: what moving this sender to Trash would touch. */
    val conversations: Int,
    val read: Int,
    val unread: Int,
    @SerialName("open_rate") val openRate: Double,
    @SerialName("per_month") val perMonth: Double,
    @SerialName("last_received") val lastReceived: Timestamp,
    @SerialName("unsubscribed_at") val unsubscribedAt: Timestamp? = null,
)

@Serializable
data class NewsletterPage(
    val senders: List<NewsletterSender>,
    val total: Int,
    @SerialName("next_cursor") val nextCursor: String? = null,
)

/** What to do with the chosen senders. Moving to Trash is the only way mail is removed. */
@Serializable
data class CleanupRequest(
    val senders: List<String>,
    val unsubscribe: Boolean,
    val trash: Boolean,
    @SerialName("trash_future") val trashFuture: Boolean = false,
)

@Serializable
enum class CleanupStep {
    @SerialName("skipped") Skipped,
    @SerialName("done") Done,
    @SerialName("already") Already,
    @SerialName("page") Page,
    @SerialName("failed") Failed,
}

/** A conversation moved to Trash and the labels it had, so an undo can put it back. */
@Serializable
data class TrashedThread(val id: ThreadId, val labels: List<MailboxId>)

@Serializable
data class CleanupResult(
    val email: String,
    val unsubscribe: CleanupStep,
    @SerialName("page_url") val pageUrl: String? = null,
    val reason: String? = null,
    val trashed: List<TrashedThread>,
    val rule: Boolean,
)

@Serializable
data class CleanupResponse(val results: List<CleanupResult>)
