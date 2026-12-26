package app.mael.widget

import app.mael.data.mail.MailboxIndex
import app.mael.data.mail.ThreadFilter
import app.mael.data.mail.ThreadOrder
import app.mael.data.proto.Address
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.ThreadSummary
import app.mael.data.mail.sortKey
import app.mael.ui.format.initials
import app.mael.ui.format.listTime
import app.mael.ui.format.senderText
import java.time.ZonedDateTime

/** Which mail one widget shows; chosen when it is added (see [WidgetConfigActivity]). */
data class WidgetConfig(
    /** An account id, or null for all accounts. */
    val accountId: String? = null,
    /** Only unread conversations (the Smart Inbox's unread view) instead of the whole inbox. */
    val unreadOnly: Boolean = false,
)

/** One conversation in the inbox widget. [sender] and [subject] are blank when content is hidden. */
data class WidgetRow(
    val threadId: String,
    val sender: String,
    val initials: String,
    val subject: String,
    val time: String,
    val unread: Boolean,
)

/** What a widget draws. Built from the local cache only, so a widget never waits for the network. */
sealed interface WidgetState {
    /** No session: the widget invites the person to sign in. */
    data object SignedOut : WidgetState

    /** [unread] is the number of unread conversations in the chosen mailbox and accounts. */
    data class Ready(val unread: Int, val rows: List<WidgetRow>, val hidden: Boolean) : WidgetState
}

/** The cache query behind a widget: the Inbox of the chosen account (or all), no screened-out mail. */
fun widgetFilter(config: WidgetConfig, mb: MailboxIndex): ThreadFilter {
    val inboxes = if (config.accountId == null) {
        mb.idsOf(MailboxRole.Inbox)
    } else {
        setOfNotNull(mb.find(config.accountId, MailboxRole.Inbox))
    }
    return ThreadFilter(screened = false, inAny = inboxes, orReminder = config.accountId == null)
}

/**
 * Turns the cache's threads into what the widgets draw. The filter is a superset, so the account and
 * unread conditions are re-checked here exactly. With [hide], senders and subjects are left out and
 * only initials and counts remain.
 */
fun buildWidgetState(
    threads: List<ThreadSummary>,
    config: WidgetConfig,
    own: Set<String>,
    hide: Boolean,
    limit: Int,
    now: ZonedDateTime = ZonedDateTime.now(),
): WidgetState.Ready {
    val mine = threads.filter { (config.accountId == null || it.accountId == config.accountId) && it.snoozedUntil == null }
        .sortedWith(ThreadOrder)
    val unread = mine.count { it.unread }
    val shown = (if (config.unreadOnly) mine.filter { it.unread } else mine).take(limit)
    val rows = shown.map { t ->
        val first: Address? = t.participants.firstOrNull { it.email.lowercase() !in own } ?: t.participants.firstOrNull()
        WidgetRow(
            threadId = t.id,
            sender = if (hide) "" else senderText(t, own),
            initials = initials(first),
            subject = if (hide) "" else t.subject.ifBlank { "(no subject)" },
            time = listTime(t.sortKey, now),
            unread = t.unread,
        )
    }
    return WidgetState.Ready(unread, rows, hide)
}
