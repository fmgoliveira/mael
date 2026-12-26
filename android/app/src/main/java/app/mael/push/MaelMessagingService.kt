package app.mael.push

import app.mael.MaelApp
import app.mael.widget.WidgetUpdater
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull

/** Receives the server's new-mail pushes (data only) and FCM token changes. */
class MaelMessagingService : FirebaseMessagingService() {
    private val push get() = (application as MaelApp).container.push

    override fun onNewToken(token: String) = push.onNewToken(token)

    /** Runs on a background thread; a high-priority push has a few seconds to fetch and show. */
    override fun onMessageReceived(message: RemoteMessage) {
        val n = NewMail.parse(message.data) ?: return Unit.also { android.util.Log.w("MaelPush", "push ignored: not a new-mail message") }
        // handle() gives up on the fetch after 6 s and shows a plain notification; this is only a backstop.
        runBlocking { withTimeoutOrNull(LIMIT_MS) { push.handle(n) } }
        // New mail is in the cache by now: redraw the widgets (debounced).
        WidgetUpdater.request(applicationContext)
    }

    private companion object {
        const val LIMIT_MS = 9_000L
    }
}
