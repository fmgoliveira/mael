package app.mael.push

import app.mael.MaelApp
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
        val n = NewMail.parse(message.data) ?: return
        runBlocking { withTimeoutOrNull(FETCH_MS) { push.handle(n) } }
    }

    private companion object {
        const val FETCH_MS = 8_000L
    }
}
