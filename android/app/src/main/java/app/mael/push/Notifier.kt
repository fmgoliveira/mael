package app.mael.push

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.compose.ui.graphics.toArgb
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import app.mael.MainActivity
import app.mael.R
import app.mael.data.proto.Account

/**
 * New-mail notifications: one per thread, grouped by account under a summary, with the buttons chosen in
 * Settings > Notifications (Done, Mark read and an inline Reply unless changed). Tapping opens the thread.
 */
class Notifier(private val context: Context) {
    private val nm = NotificationManagerCompat.from(context)

    /** Creates the "New mail" channel (idempotent), so it shows in the system settings before the first push. */
    fun ensureChannel() {
        val channel = NotificationChannel(CHANNEL, "New mail", NotificationManager.IMPORTANCE_HIGH).apply {
            description = "Mail that passes your notification rules"
        }
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    /** The app may post: permission granted (Android 13+) and notifications not switched off. */
    fun allowed(): Boolean =
        (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) &&
            nm.areNotificationsEnabled()

    /** Shows (or updates) the notification of [n]'s thread. */
    fun show(
        n: NewMail,
        account: Account?,
        text: NotificationText,
        replyable: Boolean,
        buttons: List<NotifyAction> = NotifyAction.DEFAULT,
        quiet: Boolean = false,
        hasCode: Boolean = false,
    ) {
        if (!allowed()) return
        ensureChannel()
        val group = "account:${n.accountId}"
        val builder = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(ACCENT)
            .setContentTitle(text.title)
            .setContentText(text.text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text.bigText))
            .setSubText(account?.email)
            .setCategory(NotificationCompat.CATEGORY_EMAIL)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setGroup(group)
            .setAutoCancel(true)
            .setSilent(quiet)
            .setContentIntent(openThread(n.threadId))
        for (b in notificationButtons(buttons, replyable, hasCode)) {
            if (b == NotifyAction.Reply) {
                val input = RemoteInput.Builder(KEY_REPLY).setLabel("Reply").build()
                builder.addAction(
                    NotificationCompat.Action.Builder(0, b.label, action(b.wire, n, mutable = true))
                        .addRemoteInput(input)
                        .setAllowGeneratedReplies(true)
                        .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                        .setShowsUserInterface(false)
                        .build(),
                )
            } else {
                builder.addAction(0, b.label, action(b.wire, n))
            }
        }
        val summary = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(ACCENT)
            .setContentTitle(account?.email ?: "New mail")
            .setSubText(account?.email)
            .setCategory(NotificationCompat.CATEGORY_EMAIL)
            .setGroup(group)
            .setGroupSummary(true)
            .setAutoCancel(true)
            .build()
        synchronized(cancelled) { cancelled -= threadTag(n.threadId) }
        try {
            nm.notify(threadTag(n.threadId), ID, builder.build())
            nm.notify(group, ID, summary)
        } catch (_: SecurityException) {
            // Permission withdrawn between the check and the post.
        }
    }

    /** Removes a thread's notification (read or archived elsewhere, or opened), and its group when empty. */
    fun cancel(threadId: String) {
        val tag = threadTag(threadId)
        // The active list lags behind cancels just made, so those are remembered here.
        synchronized(cancelled) { cancelled += tag }
        val active = nm.activeNotifications
        val group = active.firstOrNull { it.tag == tag }?.notification?.group
        nm.cancel(tag, ID)
        val left = synchronized(cancelled) {
            active.any { it.tag != group && it.tag !in cancelled && it.notification.group == group }
        }
        if (group != null && !left) nm.cancel(group, ID)
    }

    /** Is the notification of [threadId] still on screen (not opened, swiped away or cancelled)? */
    fun isShown(threadId: String): Boolean {
        val tag = threadTag(threadId)
        if (synchronized(cancelled) { tag in cancelled }) return false
        return nm.activeNotifications.any { it.tag == tag }
    }

    /** Thread tags cancelled by this process (until shown again). */
    private val cancelled = HashSet<String>()

    /** Signed out: nothing of the old session stays on screen. */
    fun cancelAll() = nm.cancelAll()

    private fun openThread(threadId: String): PendingIntent {
        val intent = Intent(context, MainActivity::class.java)
            .setAction(ACTION_OPEN)
            .putExtra(EXTRA_THREAD, threadId)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
        return PendingIntent.getActivity(context, threadId.hashCode(), intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    private fun action(name: String, n: NewMail, mutable: Boolean = false): PendingIntent {
        val intent = Intent(context, NotificationActionReceiver::class.java)
            .setAction(name)
            .putExtra(EXTRA_THREAD, n.threadId)
        // Only the inline reply needs a mutable intent (the system adds the typed text); it is explicit.
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (mutable) PendingIntent.FLAG_MUTABLE else PendingIntent.FLAG_IMMUTABLE)
        return PendingIntent.getBroadcast(context, (name + n.threadId).hashCode(), intent, flags)
    }

    companion object {
        const val CHANNEL = "new_mail"
        const val ID = 1
        const val ACTION_OPEN = "app.mael.action.OPEN_THREAD"
        const val EXTRA_THREAD = "app.mael.extra.THREAD_ID"
        const val KEY_REPLY = "reply"
        private val ACCENT = app.mael.ui.theme.MaelColorsLight.accent.toArgb()

        fun threadTag(threadId: String) = "thread:$threadId"
    }
}
