package app.mael.data.mail

import app.mael.data.proto.Category
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Draft
import app.mael.data.proto.Op
import app.mael.data.proto.ThreadSummary
import app.mael.data.proto.WakeReason
import app.mael.data.proto.threadIds

// Pure helpers shared by the store, the actions and the list. A port of web/src/lib/store/model.ts:
// keep both in step so every client moves a thread the same way the server will.

/** A view id as used in `GET /threads?view=`: `all_inboxes`, `category:people`, `mailbox:<id>`, … */
typealias ViewId = String

val Categories = listOf(Category.People, Category.Invitations, Category.Notifications, Category.Newsletters)

/** Lookup of mailboxes by id and by (account, role). */
class MailboxIndex(mailboxes: Iterable<Mailbox>) {
    private val byId = mailboxes.associateBy { it.id }
    private val byRole = mailboxes.filter { it.role != MailboxRole.Custom }
        .associate { "${it.accountId}:${it.role}" to it.id }

    operator fun get(id: String): Mailbox? = byId[id]
    /** Ids of every mailbox with [role]. */
    fun idsOf(role: MailboxRole): Set<String> = byId.values.filterTo(HashSet()) { it.role == role }.mapTo(HashSet()) { it.id }
    fun roleOf(id: String): MailboxRole? = byId[id]?.role

    /** Mailbox id of [role] in [accountId], when the account has one. */
    fun find(accountId: String, role: MailboxRole): String? = byRole["$accountId:$role"]
    fun hasRole(t: ThreadSummary, role: MailboxRole): Boolean = t.labels.any { byId[it]?.role == role }

    companion object {
        val Empty = MailboxIndex(emptyList())
    }
}

/** Where a thread sorts: its last message, or later when a snooze or reminder brought it back. */
val ThreadSummary.sortKey: Long get() = maxOf(lastDate, sortDate)

/** Newest first, ties broken by id descending, exactly like the server's paging order. */
val ThreadOrder: Comparator<ThreadSummary> =
    compareByDescending<ThreadSummary> { it.sortKey }.thenByDescending { it.id }

private fun inInbox(t: ThreadSummary, mb: MailboxIndex) =
    !t.screened && (mb.hasRole(t, MailboxRole.Inbox) || t.wakeReason == WakeReason.Reminder)

/** Does [t] belong in [view]? Mirrors `mael_store::threads::list_page`. */
fun inView(t: ThreadSummary, view: ViewId, mb: MailboxIndex): Boolean {
    val head = view.substringBefore(':')
    val arg = view.substringAfter(':', "")
    return when (head) {
        "all_inboxes" -> inInbox(t, mb)
        "snoozed" -> t.snoozedUntil != null
        "new_senders" -> t.screened && mb.hasRole(t, MailboxRole.Inbox)
        "account" -> t.accountId == arg
        "mailbox" -> arg in t.labels
        "pinned" -> t.pinned
        "drafts" -> mb.hasRole(t, MailboxRole.Drafts)
        "sent" -> mb.hasRole(t, MailboxRole.Sent)
        "done" -> t.snoozedUntil == null &&
            (mb.hasRole(t, MailboxRole.Archive) || mb.hasRole(t, MailboxRole.Custom)) &&
            !mb.hasRole(t, MailboxRole.Inbox) && !mb.hasRole(t, MailboxRole.Spam) && !mb.hasRole(t, MailboxRole.Trash)
        "spam" -> mb.hasRole(t, MailboxRole.Spam)
        "trash" -> mb.hasRole(t, MailboxRole.Trash)
        "category" -> t.category.name.equals(arg, ignoreCase = true) && inInbox(t, mb)
        else -> false
    }
}

/** [boxes] plus a mailbox for each pending `create_label` not known yet, so it shows (and ticks) at once. */
fun withPendingLabels(boxes: List<Mailbox>, pending: List<Op>): List<Mailbox> {
    val known = boxes.mapTo(HashSet()) { it.id }
    val created = pending.filterIsInstance<Op.CreateLabel>().filter { it.mailboxId !in known }.distinctBy { it.mailboxId }
    if (created.isEmpty()) return boxes
    return boxes + created.map { Mailbox(it.mailboxId, it.accountId, it.name, MailboxRole.Custom, unreadCount = 0, totalCount = 0) }
}

/** Longest label name the server accepts. */
const val MAX_LABEL_NAME = 100

/**
 * Why [name] cannot be a new label in [accountId], or null when it can. Same rules as the server's
 * `labels::name_problem`, plus the name must be new in the account (folders count, case ignored).
 */
fun labelNameProblem(name: String, accountId: String, boxes: List<Mailbox>): String? {
    val trimmed = name.trim()
    return when {
        trimmed.isEmpty() -> "The label needs a name."
        trimmed != name -> "The name can't start or end with a space."
        name.codePointCount(0, name.length) > MAX_LABEL_NAME -> "The name is longer than 100 characters."
        name.any { it.isISOControl() || it == '/' || it == '\\' } -> "The name can't contain / or \\."
        boxes.any { it.accountId == accountId && it.name.equals(name, ignoreCase = true) } -> "A label or folder named $name already exists."
        else -> null
    }
}

/** Applies one op to a thread the way the server will, so the UI can move at once. */
fun applyOp(t: ThreadSummary, op: Op, mb: MailboxIndex, now: Long = System.currentTimeMillis()): ThreadSummary =
    when (op) {
        is Op.Archive -> {
            val labels = t.labels.filter { mb.roleOf(it) != MailboxRole.Inbox }.toMutableList()
            mb.find(t.accountId, MailboxRole.Archive)?.let { if (it !in labels) labels += it }
            t.copy(labels = labels, snoozedUntil = null, wakeReason = null)
        }
        is Op.Undone -> {
            val labels = t.labels.filter { mb.roleOf(it) != MailboxRole.Archive }.toMutableList()
            mb.find(t.accountId, MailboxRole.Inbox)?.let { if (it !in labels) labels += it }
            t.copy(labels = labels)
        }
        is Op.Trash, is Op.Spam -> {
            val target = mb.find(t.accountId, if (op is Op.Trash) MailboxRole.Trash else MailboxRole.Spam)
            t.copy(labels = listOfNotNull(target), pinned = false, snoozedUntil = null, wakeReason = null)
        }
        is Op.Move -> t.copy(labels = listOf(op.mailboxId), snoozedUntil = null, wakeReason = null)
        is Op.Label -> {
            val labels = t.labels.filter { it !in op.remove }.toMutableList()
            op.add.forEach { if (it !in labels) labels += it }
            t.copy(labels = labels)
        }
        is Op.MarkRead ->
            if (t.unread == !op.read && !(op.read && t.wakeReason != null)) {
                t
            } else {
                t.copy(unread = !op.read, wakeReason = if (op.read) null else t.wakeReason)
            }
        is Op.Snooze -> t.copy(
            labels = t.labels.filter { mb.roleOf(it) != MailboxRole.Inbox },
            snoozedUntil = op.until,
            wakeReason = null,
        )
        is Op.Unsnooze -> {
            val inbox = mb.find(t.accountId, MailboxRole.Inbox)
            t.copy(labels = if (inbox != null && inbox !in t.labels) t.labels + inbox else t.labels, snoozedUntil = null)
        }
        is Op.Remind -> t.copy(reminderAt = op.afterDays?.let { now + it * 86_400_000L })
        is Op.SetNote -> op.text.trim().let { n -> if ((t.note ?: "") == n) t else t.copy(note = n.ifEmpty { null }) }
        is Op.Pin -> if (t.pinned == op.pinned) t else t.copy(pinned = op.pinned)
        is Op.SetCategory -> if (t.category == op.category) t else t.copy(category = op.category)
        else -> t
    }

/** Overlays pending ops (oldest first) on the server's truth. */
fun applyPending(base: ThreadSummary, pending: List<Op>, mb: MailboxIndex): ThreadSummary =
    pending.fold(base) { t, op -> if (t.id in op.threadIds) applyOp(t, op, mb) else t }

/** The threads of [view] with pending ops overlaid, in display order. */
fun viewThreads(all: List<ThreadSummary>, pending: List<Op>, mb: MailboxIndex, view: ViewId): List<ThreadSummary> {
    val touched = pending.flatMapTo(HashSet()) { it.threadIds }
    return all.asSequence()
        .map { if (it.id in touched) applyPending(it, pending, mb) else it }
        .filter { inView(it, view, mb) }
        .sortedWith(ThreadOrder)
        .toList()
}

/**
 * The part of a view a database can answer without decoding threads: the cache returns every thread
 * that passes (never fewer than the view holds; the view re-checks exactly with [inView]).
 */
data class ThreadFilter(
    val screened: Boolean? = null,
    /** In any of these mailboxes (labels). */
    val inAny: Set<String>? = null,
    /** With [inAny]: or brought back by a reminder. */
    val orReminder: Boolean = false,
    /** Lower-cased category name. */
    val category: String? = null,
    val pinned: Boolean? = null,
    val snoozed: Boolean? = null,
) {
    fun accepts(t: ThreadSummary): Boolean =
        (screened == null || t.screened == screened) &&
            (pinned == null || t.pinned == pinned) &&
            (snoozed == null || (t.snoozedUntil != null) == snoozed) &&
            (category == null || t.category.name.lowercase() == category) &&
            (inAny == null || t.labels.any { it in inAny } || (orReminder && t.wakeReason == WakeReason.Reminder))
}

/** What the cache must read to build [view], or null when only the whole cache can tell (e.g. Done). */
fun filterFor(view: ViewId, mb: MailboxIndex): ThreadFilter? {
    val head = view.substringBefore(':')
    val arg = view.substringAfter(':', "")
    fun role(r: MailboxRole) = mb.idsOf(r)
    return when (head) {
        "all_inboxes" -> ThreadFilter(screened = false, inAny = role(MailboxRole.Inbox), orReminder = true)
        "category" -> ThreadFilter(screened = false, inAny = role(MailboxRole.Inbox), orReminder = true, category = arg.lowercase())
        "snoozed" -> ThreadFilter(snoozed = true)
        "new_senders" -> ThreadFilter(screened = true, inAny = role(MailboxRole.Inbox))
        "mailbox" -> ThreadFilter(inAny = setOf(arg))
        "pinned" -> ThreadFilter(pinned = true)
        "drafts" -> ThreadFilter(inAny = role(MailboxRole.Drafts))
        "sent" -> ThreadFilter(inAny = role(MailboxRole.Sent))
        "spam" -> ThreadFilter(inAny = role(MailboxRole.Spam))
        "trash" -> ThreadFilter(inAny = role(MailboxRole.Trash))
        else -> null
    }
}

/**
 * [next], but with [prev]'s instance for every thread that did not change, and [prev] itself when
 * nothing did: a list row compares its thread by identity, so an unrelated cache write (a sync
 * touching other rows) no longer recomposes every row on screen.
 */
fun keepSame(prev: List<ThreadSummary>, next: List<ThreadSummary>): List<ThreadSummary> {
    if (prev.isEmpty()) return next
    val old = prev.associateBy { it.id }
    var same = prev.size == next.size
    val out = next.mapIndexed { i, t ->
        val o = old[t.id]
        if (o != null && o == t) { if (prev.getOrNull(i) !== o) same = false; o } else { same = false; t }
    }
    return if (same) prev else out
}

/** The server's [drafts] with pending saves, deletes and sends laid over, newest edit first. */
fun overlayDrafts(drafts: List<Draft>, pending: List<Op>): List<Draft> =
    pending.fold(drafts) { list, op ->
        when (op) {
            is Op.SaveDraft -> listOf(op.draft) + list.filter { it.id != op.draft.id }
            is Op.DeleteDraft -> list.filter { it.id != op.draftId }
            is Op.Send -> list.filter { it.id != op.draftId }
            else -> list
        }
    }
