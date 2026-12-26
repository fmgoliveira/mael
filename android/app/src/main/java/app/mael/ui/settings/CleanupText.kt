package app.mael.ui.settings

import app.mael.data.proto.CleanupResult
import app.mael.data.proto.CleanupStep
import app.mael.data.proto.MailboxId
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.NewsletterSender
import app.mael.data.proto.Op
import app.mael.data.proto.TrashedThread
import kotlin.math.roundToInt

// Port of web/src/lib/cleanup/cleanup.ts: the wording and the undo of the newsletter cleanup.

private fun plural(n: Int, one: String, many: String) = "$n ${if (n == 1) one else many}"

/** The exact question asked before anything moves: "Move 142 conversations from 5 senders to Trash?". */
fun confirmText(senders: List<NewsletterSender>, unsubscribe: Boolean, trash: Boolean, trashFuture: Boolean): String {
    val n = plural(senders.size, "sender", "senders")
    val conversations = senders.sumOf { it.conversations }
    val clauses = mutableListOf<String>()
    if (unsubscribe) clauses += "Unsubscribe from $n"
    if (trash) {
        val moved = plural(conversations, "conversation", "conversations")
        clauses += "${if (clauses.isEmpty()) "Move" else "move"} $moved${if (unsubscribe) "" else " from $n"} to Trash"
    }
    if (trashFuture) clauses += if (trash) "send their future mail to Trash too" else "Send future mail from $n to Trash"
    return clauses.joinToString(" and ") + "?"
}

/** "12 messages · 8% opened · 4 a month". */
fun senderStats(s: NewsletterSender): String {
    val pct = (s.openRate * 100).roundToInt()
    val perMonth = if (s.perMonth >= 10) s.perMonth.roundToInt().toString() else ((s.perMonth * 10).roundToInt() / 10.0).toString().removeSuffix(".0")
    return "${plural(s.received, "message", "messages")} · $pct% opened · $perMonth a month"
}

/** What a cleanup did, for the report. */
data class CleanupSummary(
    val text: String,
    val pages: List<Pair<String, String>>,
    val failed: List<Pair<String, String>>,
    val trashed: List<TrashedThread>,
)

fun summarize(results: List<CleanupResult>): CleanupSummary {
    val trashed = results.flatMap { it.trashed }
    val left = results.count { it.unsubscribe == CleanupStep.Done || it.unsubscribe == CleanupStep.Already }
    val pages = results.mapNotNull { r -> r.pageUrl?.takeIf { r.unsubscribe == CleanupStep.Page }?.let { r.email to it } }
    val failed = results.mapNotNull { r -> r.reason?.let { r.email to it } }
    val bits = buildList {
        if (left > 0) add("Unsubscribed from ${plural(left, "sender", "senders")}")
        if (trashed.isNotEmpty()) add("${plural(trashed.size, "conversation", "conversations")} moved to Trash")
        if (pages.isNotEmpty()) add("${plural(pages.size, "list needs", "lists need")} a web page")
        if (failed.isNotEmpty()) add("${failed.size} could not be finished")
    }
    return CleanupSummary(bits.joinToString(" · ").ifEmpty { "Nothing to do" }, pages, failed, trashed)
}

/**
 * Operations that put trashed conversations back where they were. A conversation's old labels are
 * split: the folder it sat in (Inbox, or Archive) is restored with a `move`, because the server's
 * `label` op refuses system mailboxes; its own labels come back with one `label` op. Conversations
 * with the same labels share ops (at most 100 conversations each).
 */
fun undoOps(trashed: List<TrashedThread>, roles: Map<MailboxId, MailboxRole>): List<Op> =
    trashed.groupBy { it.labels.sorted() }.flatMap { (labels, items) ->
        val system = labels.filter { (roles[it] ?: MailboxRole.Custom) != MailboxRole.Custom }
        val own = labels.filter { it !in system }
        val folder = system.firstOrNull { roles[it] == MailboxRole.Inbox } ?: system.firstOrNull { roles[it] == MailboxRole.Archive }
        items.map { it.id }.chunked(100).flatMap { ids ->
            listOfNotNull(
                folder?.let { Op.Move(ids, it) },
                if (own.isEmpty()) null else Op.Label(ids, add = own, remove = emptyList()),
            )
        }
    }
