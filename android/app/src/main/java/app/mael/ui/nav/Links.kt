package app.mael.ui.nav

import android.content.Intent
import app.mael.push.Notifier

/** The screen an intent asks for: a thread from a notification. Null for a plain launch. */
fun routeFor(intent: Intent?): Any? {
    if (intent == null) return null
    return when (intent.action) {
        Notifier.ACTION_OPEN -> intent.getStringExtra(Notifier.EXTRA_THREAD)?.let { Routes.Thread(it) }
        else -> null
    }
}
