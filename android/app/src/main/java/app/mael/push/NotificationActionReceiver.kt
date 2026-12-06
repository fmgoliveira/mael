package app.mael.push

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.RemoteInput
import app.mael.AppContainer
import app.mael.MaelApp
import app.mael.data.proto.Draft
import app.mael.data.proto.Op
import app.mael.data.proto.ReplyIdentity
import app.mael.ui.composer.ReplyKind
import app.mael.ui.composer.pickIdentity
import app.mael.ui.composer.plainToHtml
import app.mael.ui.composer.prefixedSubject
import app.mael.ui.composer.replyRecipients
import java.util.UUID
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Done, Mark read and Reply from a notification, without opening the app. The op goes into the same
 * queue the app uses, so it reaches the server now, or once the network is back.
 */
class NotificationActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val threadId = intent.getStringExtra(Notifier.EXTRA_THREAD) ?: return
        val action = intent.action ?: return
        val reply = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(Notifier.KEY_REPLY)?.toString()
        val c = (context.applicationContext as MaelApp).container
        val pending = goAsync()
        c.scope.launch {
            try {
                withTimeoutOrNull(BUDGET_MS) {
                    if (c.auth.session.first() == null) return@withTimeoutOrNull
                    val acted = when (action) {
                        Notifier.ACTION_DONE -> c.mail.perform(Op.Archive(listOf(threadId))).let { true }
                        Notifier.ACTION_READ -> c.mail.perform(Op.MarkRead(listOf(threadId), true)).let { true }
                        Notifier.ACTION_REPLY -> !reply.isNullOrBlank() && replyFromNotification(c, threadId, reply)
                        else -> false
                    }
                    if (acted) {
                        c.notifier.cancel(threadId)
                        runCatching { c.queue.flush() }
                    }
                }
            } finally {
                pending.finish()
            }
        }
    }

    private companion object {
        /** Under the ten seconds a receiver gets. */
        const val BUDGET_MS = 9_000L
    }
}

/**
 * Answers the thread's last message with [text] (plain, no quote, no signature: a quick reply from the
 * notification) and marks the thread read. False when the thread is not cached.
 */
suspend fun replyFromNotification(c: AppContainer, threadId: String, text: String): Boolean {
    val m = c.mail.messages(threadId).first().maxByOrNull { it.headers.date } ?: return false
    val identities = c.mail.identities.first().filter { !it.hidden }
    var identity = pickIdentity(identities, m, m.accountId)
    runCatching { c.api.get("messages/${m.id}/reply-identity", ReplyIdentity.serializer()) }
        .getOrNull()?.let { r -> identities.firstOrNull { it.id == r.identityId }?.let { identity = it } }
    val from = identity ?: return false
    val (to, cc) = replyRecipients(m, ReplyKind.Reply, c.mail.ownAddresses.first())
    val draft = Draft(
        id = UUID.randomUUID().toString(),
        identityId = from.id,
        inReplyTo = m.id,
        to = to,
        cc = cc,
        bcc = emptyList(),
        subject = prefixedSubject(m.headers.subject, ReplyKind.Reply),
        bodyHtml = plainToHtml(text),
        bodyText = text,
    )
    c.mail.perform(Op.SaveDraft(draft))
    c.mail.perform(Op.Send(draft.id))
    c.mail.perform(Op.MarkRead(listOf(threadId), true))
    return true
}
