package app.mael.ui.nav

import kotlinx.serialization.Serializable

/** Screens, as type-safe Navigation Compose routes. */
object Routes {
    @Serializable data object Login

    @Serializable data object Inbox

    @Serializable data class Thread(val threadId: String)

    /**
     * Composer; [mode] is `new`, `reply`, `reply_all` or `forward` (with [threadId] and [messageId]), or
     * `draft` with [draftId]. A new message may come prefilled (a share or a mailto: link); [attachments]
     * are `content:` URIs another app shared, uploaded when the composer opens.
     */
    @Serializable
    data class Composer(
        val mode: String = "new",
        val threadId: String? = null,
        val messageId: String? = null,
        val draftId: String? = null,
        val to: String? = null,
        val cc: String? = null,
        val bcc: String? = null,
        val subject: String? = null,
        val body: String? = null,
        val attachments: List<String> = emptyList(),
    )

    /** Search; [q] starts a query (a saved view opens as a search of its filter). */
    @Serializable data class Search(val q: String = "", val title: String = "", val sort: String = "", val group: String = "")

    /** Mail waiting to go out (web `ScheduledList`). */
    @Serializable data object Scheduled

    /** The read-only agenda (today and tomorrow). */
    @Serializable data object Agenda

    @Serializable data object Settings
}
