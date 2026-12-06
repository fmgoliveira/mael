package app.mael.ui.nav

import kotlinx.serialization.Serializable

/** Screens, as type-safe Navigation Compose routes. */
object Routes {
    @Serializable data object Login

    @Serializable data object Inbox

    @Serializable data class Thread(val threadId: String)

    /** Composer; [mode] is `new`, `reply`, `reply_all` or `forward` (with [messageId]), or a draft. */
    @Serializable
    data class Composer(
        val mode: String = "new",
        val messageId: String? = null,
        val draftId: String? = null,
    )

    @Serializable data object Settings
}
