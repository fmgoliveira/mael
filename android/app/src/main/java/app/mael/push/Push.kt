package app.mael.push

import android.app.Application
import android.util.Log
import app.mael.data.net.ApiException
import app.mael.data.auth.AuthRepository
import app.mael.data.mail.MailRepository
import app.mael.data.net.ApiClient
import app.mael.data.proto.Address
import app.mael.data.proto.PushTokenRequest
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import java.io.IOException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

/** How this phone's last attempt to register for push went (Settings shows it). */
data class PushRegistration(
    /** An FCM token was obtained. */
    val token: Boolean = false,
    /** The server accepted the token. */
    val sent: Boolean = false,
    /** Why the last attempt failed, in plain words; null when it worked or nothing was tried. */
    val error: String? = null,
    val at: Long? = null,
)

/** A push from the server: data only, `{type: new_mail, account_id, thread_id}`, never mail content (PLAN D8). */
data class NewMail(val accountId: String, val threadId: String) {
    companion object {
        private const val MAX_ID = 256

        /** The push's data, or null when it is not a well-formed new-mail push. */
        fun parse(data: Map<String, String>): NewMail? {
            if (data["type"] != "new_mail") return null
            val account = data["account_id"]?.takeIf { it.isNotBlank() && it.length <= MAX_ID } ?: return null
            val thread = data["thread_id"]?.takeIf { it.isNotBlank() && it.length <= MAX_ID } ?: return null
            return NewMail(account, thread)
        }
    }
}

/** What a new-mail notification says. */
data class NotificationText(val title: String, val text: String, val bigText: String)

/** The notification for a thread: who wrote last, the subject, and the snippet when expanded. */
fun notificationText(from: Address?, subject: String, snippet: String): NotificationText {
    val title = from?.name?.takeIf { it.isNotBlank() } ?: from?.email?.takeIf { it.isNotBlank() } ?: "New mail"
    val text = subject.ifBlank { "(no subject)" }
    return NotificationText(title, text, if (snippet.isBlank()) text else "$text\n$snippet")
}

/**
 * Push for this device: registers the FCM token with the server after sign-in and whenever Firebase
 * rotates it, and turns a push into a notification. Push is off when the build has no Firebase
 * project (no google-services.json): then nothing here runs.
 */
class PushManager(
    private val app: Application,
    private val auth: AuthRepository,
    private val api: ApiClient,
    private val mail: MailRepository,
    private val notifier: Notifier,
    private val scope: CoroutineScope,
    /** The notification buttons chosen on this device. */
    private val buttons: suspend () -> List<NotifyAction> = { NotifyAction.DEFAULT },
) {
    /** True when the app was built with a Firebase project. */
    val available: Boolean get() = FirebaseApp.getApps(app).isNotEmpty()

    private val _registration = MutableStateFlow(PushRegistration())

    /** The outcome of the latest registration attempt. */
    val registration: StateFlow<PushRegistration> = _registration.asStateFlow()

    private var retrying: Job? = null

    /**
     * Hands the current token to the server: after sign-in, on every app start and whenever the app
     * comes to the foreground (a build installed over a signed-in app never sees `onNewToken`). A
     * failure is retried after 10s, 1 and 5 minutes; the next start tries again in any case.
     */
    fun onSignedIn() {
        if (!available) return
        notifier.ensureChannel()
        retrying?.cancel()
        retrying = scope.launch {
            for (wait in RETRY_MS) {
                if (wait > 0) delay(wait)
                if (auth.session.first() == null) return@launch
                if (attempt()) return@launch
            }
        }
    }

    /** Hands the current token to the server now (Settings, "Register again"); true when it worked. */
    suspend fun registerNow(): Boolean = available && attempt()

    private suspend fun attempt(): Boolean {
        val token = try {
            currentToken()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w(TAG, "no FCM token: ${e.javaClass.simpleName}")
            _registration.value = PushRegistration(error = "Firebase gave no token (Google Play services offline or missing)", at = System.currentTimeMillis())
            return false
        }
        return try {
            register(token)
            Log.i(TAG, "push token registered with the server")
            _registration.value = PushRegistration(token = true, sent = true, at = System.currentTimeMillis())
            true
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            val why = if (e is ApiException) "the server answered ${e.status} ${e.code}" else "the server could not be reached"
            Log.w(TAG, "push token not registered: $why")
            _registration.value = PushRegistration(token = true, error = why.replaceFirstChar(Char::uppercase), at = System.currentTimeMillis())
            false
        }
    }

    /** Firebase rotated the token. */
    fun onNewToken(token: String) {
        scope.launch {
            if (auth.session.first() == null) return@launch
            try {
                register(token)
                Log.i(TAG, "new push token registered with the server")
                _registration.value = PushRegistration(token = true, sent = true, at = System.currentTimeMillis())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w(TAG, "new push token not registered: ${e.javaClass.simpleName}")
                onSignedIn()
            }
        }
    }

    private suspend fun register(token: String) =
        api.put("push/token", PushTokenRequest(token), PushTokenRequest.serializer())

    private suspend fun currentToken(): String = suspendCancellableCoroutine { cont ->
        FirebaseMessaging.getInstance().token.addOnCompleteListener { task ->
            val token = task.result.takeIf { task.isSuccessful && !it.isNullOrBlank() }
            if (token != null) cont.resume(token) else cont.resumeWithException(task.exception ?: IOException("no FCM token"))
        }
    }

    /**
     * Fetches the thread the push names and shows it, unless it is already read or muted. When the fetch
     * fails or takes longer than [fetchMs] it still says there is mail: a push never ends in silence.
     */
    suspend fun handle(n: NewMail, fetchMs: Long = FETCH_MS) {
        Log.i(TAG, "new-mail push received")
        if (auth.session.first() == null) {
            Log.i(TAG, "no notification: signed out")
            return
        }
        val account = mail.accounts.first().firstOrNull { it.id == n.accountId }
        val generic = suspend {
            notifier.show(n, account, NotificationText("New mail", account?.email.orEmpty(), account?.email.orEmpty()), replyable = false, buttons = buttons())
        }
        val fetched = try {
            withTimeoutOrNull(fetchMs) { mail.refreshThread(n.threadId) } != null
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            false
        }
        if (!fetched) {
            // Offline, slow or the server is busy: say there is mail without saying what.
            Log.i(TAG, "generic notification: the conversation could not be fetched in time")
            generic()
            return
        }
        val thread = mail.thread(n.threadId).first()
        if (thread == null) {
            Log.i(TAG, "generic notification: the conversation is not in the cache")
            generic()
            return
        }
        if (!thread.unread || thread.muted) {
            Log.i(TAG, "no notification: already read or muted")
            notifier.cancel(n.threadId)
            return
        }
        val last = mail.messages(n.threadId).first().maxByOrNull { it.headers.date }
        val text = notificationText(last?.headers?.from?.firstOrNull(), thread.subject, last?.snippet ?: thread.snippet)
        notifier.show(n, account, text, replyable = last != null, buttons = buttons())
    }

    private companion object {
        const val TAG = "MaelPush"

        /** How long the conversation may take to load before a generic notification goes up instead. */
        const val FETCH_MS = 6_000L
        val RETRY_MS = longArrayOf(0, 10_000, 60_000, 300_000)
    }
}
