package app.mael.widget

import android.content.Context
import android.util.Log
import androidx.glance.appwidget.updateAll
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.mael.MaelApp
import app.mael.data.mail.MailboxIndex
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.util.concurrent.TimeUnit

/** Rows the biggest Inbox widget shows. */
const val WIDGET_MAX_ROWS = 8

/** Reads what a widget draws from the local cache (never the network). */
suspend fun loadWidgetState(context: Context, config: WidgetConfig, limit: Int): WidgetState {
    val container = (context.applicationContext as MaelApp).container
    if (container.auth.session.first() == null) return WidgetState.SignedOut
    val mailboxes = container.cache.mailboxes().first()
    val accounts = container.cache.accounts().first()
    val filter = widgetFilter(config, MailboxIndex(mailboxes))
    val threads = container.cache.threads(filter).first()
    val own = container.cache.identities().first().map { it.email.lowercase() }.toSet() +
        accounts.map { it.email.lowercase() }
    val hide = container.prefs.prefs.first().hideWidgetContent
    return buildWidgetState(threads, config, own, hide, limit)
}

/**
 * Redraws every widget, at most once per [MIN_GAP_MS]: a burst of sync pages or pushes becomes one
 * update at the end of the gap. Called after a sync, on a push, on sign-in/out and by the fallback worker.
 */
object WidgetUpdater {
    private const val MIN_GAP_MS = 15_000L
    private var last = 0L
    private var pending: Job? = null
    private val lock = Any()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    fun request(context: Context) {
        val app = context.applicationContext
        synchronized(lock) {
            if (pending?.isActive == true) return
            // At least a second: a burst becomes one redraw, and the app container is built by then.
            val wait = (last + MIN_GAP_MS - System.currentTimeMillis()).coerceAtLeast(1_000)
            pending = scope.launch {
                delay(wait)
                synchronized(lock) { last = System.currentTimeMillis() }
                try {
                    updateAllWidgets(app)
                } catch (e: Exception) {
                    // A widget that cannot draw must never take the sync or push path down.
                    Log.w("MaelWidget", "update failed: ${e.javaClass.simpleName}")
                }
            }
        }
    }

    private suspend fun updateAllWidgets(context: Context) {
        InboxWidget().updateAll(context)
        UnreadWidget().updateAll(context)
        ComposeWidget().updateAll(context)
    }

    /** The 30-minute safety net (WorkManager only, no foreground service). */
    fun scheduleFallback(context: Context) {
        val request = PeriodicWorkRequestBuilder<WidgetRefreshWorker>(30, TimeUnit.MINUTES).build()
        WorkManager.getInstance(context).enqueueUniquePeriodicWork("mael-widgets", ExistingPeriodicWorkPolicy.KEEP, request)
    }
}

class WidgetRefreshWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        WidgetUpdater.request(applicationContext)
        return Result.success()
    }
}
