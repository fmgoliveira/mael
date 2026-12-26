package app.mael.ui.nav

import android.content.Intent
import android.net.Uri
import androidx.core.content.IntentCompat
import app.mael.push.Notifier
import app.mael.ui.composer.MAX_SHARED_FILES
import app.mael.ui.composer.MAX_SHARED_TEXT
import app.mael.ui.composer.isShareableUri
import app.mael.ui.composer.parseMailto

/** Opens a new empty message; sent by the Quick compose widget and the Inbox widget's compose icon. */
const val ACTION_COMPOSE = "app.mael.action.COMPOSE"

/**
 * The screen an intent asks for: a thread from a notification, or a prefilled composer for a share
 * (ACTION_SEND / SEND_MULTIPLE) or a `mailto:` link. Null for a plain launch. [ownPackage] keeps a
 * share from attaching this app's own files.
 */
fun routeFor(intent: Intent?, ownPackage: String): Any? {
    if (intent == null) return null
    return when (intent.action) {
        Notifier.ACTION_OPEN -> intent.getStringExtra(Notifier.EXTRA_THREAD)?.let { Routes.Thread(it) }
        // The widgets' compose button: an empty composer (the default identity is picked there).
        ACTION_COMPOSE -> Routes.Composer()
        Intent.ACTION_SENDTO, Intent.ACTION_VIEW -> intent.data?.toString()?.let(::parseMailto)
        Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE -> shareRoute(intent, ownPackage)
        else -> null
    }
}

private fun shareRoute(intent: Intent, ownPackage: String): Routes.Composer {
    val streams = if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
        IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
    } else {
        listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
    }
    val files = streams.filter { isShareableUri(it.scheme, it.authority, ownPackage) }.take(MAX_SHARED_FILES)
    fun addresses(key: String) = intent.getStringArrayExtra(key)?.filter { it.isNotBlank() }?.joinToString(", ")?.ifEmpty { null }
    val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.take(MAX_SHARED_TEXT)?.ifBlank { null }
    val subject = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.replace(Regex("[\r\n]+"), " ")?.trim()?.ifEmpty { null }
    return Routes.Composer(
        to = addresses(Intent.EXTRA_EMAIL),
        cc = addresses(Intent.EXTRA_CC),
        bcc = addresses(Intent.EXTRA_BCC),
        subject = subject,
        body = text,
        attachments = files.map { it.toString() },
    )
}
