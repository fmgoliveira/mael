package app.mael.data.mail

import app.mael.data.proto.Category
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Op
import app.mael.data.proto.ThreadSummary
import kotlinx.coroutines.flow.first

/** A fresh id for a label created on this device. */
fun newLabelId(): String = "mb-" + java.util.UUID.randomUUID().toString().replace("-", "")

/** A done action the user can take back from the toast. */
data class Undoable(val message: String, val queueId: String, val inverse: List<Op>)

/**
 * A message for the next screen to show: plain, or with Undo ([long] for a send's undo window).
 * [fromComposer]: the composer closed with it, so the conversation it returns to shows it too (a reply's
 * "Message sent" must not wait until the person is back in the list).
 */
data class Toast(val message: String, val undo: Undoable? = null, val long: Boolean = false, val fromComposer: Boolean = false)

/**
 * Thread actions with their undo. Port of web/src/lib/actions/index.ts: undo withdraws the op if
 * it has not left yet, otherwise sends the inverse (restoring exact labels where needed).
 */
class Actions(private val repo: MailRepository) {
    private fun plural(n: Int, one: String, many: String) = if (n == 1) one else many.replace("{n}", n.toString())

    suspend fun done(ts: List<ThreadSummary>): Undoable? {
        if (ts.isEmpty()) return null
        val ids = ts.map { it.id }
        return Undoable(
            plural(ts.size, "Marked as done", "{n} conversations marked as done"),
            repo.perform(Op.Archive(ids)),
            listOf(Op.Undone(ids)),
        )
    }

    suspend fun notDone(ts: List<ThreadSummary>): Undoable? {
        if (ts.isEmpty()) return null
        val ids = ts.map { it.id }
        return Undoable(
            plural(ts.size, "Moved back to the inbox", "{n} conversations moved back"),
            repo.perform(Op.Undone(ids)),
            listOf(Op.Archive(ids)),
        )
    }

    /** Pins unless every thread is already pinned. No toast: the row visibly moves. */
    suspend fun pin(ts: List<ThreadSummary>, pinned: Boolean = !ts.all { it.pinned }) {
        if (ts.isNotEmpty()) repo.perform(Op.Pin(ts.map { it.id }, pinned))
    }

    /** Marks read when any is unread, else unread. */
    suspend fun markRead(ts: List<ThreadSummary>, read: Boolean = ts.any { it.unread }) {
        if (ts.isNotEmpty()) repo.perform(Op.MarkRead(ts.map { it.id }, read))
    }

    /**
     * Operations that put a conversation back where it was. The server's `label` op refuses system
     * mailboxes (Inbox, Archive, Trash, ...), so the folder it sat in (Inbox, else Archive) comes back with
     * a `move`, and only its own labels (plus taking [remove] off) with a `label` op.
     */
    private fun restoreOps(t: ThreadSummary, remove: List<String>, mb: MailboxIndex): List<Op> {
        val folder = t.labels.firstOrNull { mb.roleOf(it) == MailboxRole.Inbox }
            ?: t.labels.firstOrNull { mb.roleOf(it) == MailboxRole.Archive }
        val own = t.labels.filter { mb.roleOf(it) == MailboxRole.Custom }
        val off = remove.filter { mb.roleOf(it) == MailboxRole.Custom }
        return listOfNotNull(
            folder?.let { Op.Move(listOf(t.id), it) },
            if (own.isNotEmpty() || off.isNotEmpty()) Op.Label(listOf(t.id), add = own, remove = off) else null,
        )
    }

    suspend fun trash(ts: List<ThreadSummary>): Undoable? {
        if (ts.isEmpty()) return null
        val mb = repo.mailboxIndex.first()
        val inverse = ts.flatMap { t ->
            restoreOps(t, emptyList(), mb) + listOfNotNull(if (t.pinned) Op.Pin(listOf(t.id), true) else null)
        }
        return Undoable(
            plural(ts.size, "Moved to Trash", "{n} conversations moved to Trash"),
            repo.perform(Op.Trash(ts.map { it.id })),
            inverse,
        )
    }

    suspend fun snooze(ts: List<ThreadSummary>, until: Long, label: String): Undoable? {
        if (ts.isEmpty()) return null
        val ids = ts.map { it.id }
        return Undoable(
            plural(ts.size, "Snoozed until $label", "{n} conversations snoozed until $label"),
            repo.perform(Op.Snooze(ids, until)),
            listOf(Op.Unsnooze(ids)),
        )
    }

    /** Moves to a folder; undo restores each thread's exact labels. */
    suspend fun move(ts: List<ThreadSummary>, mailboxId: String, name: String): Undoable? {
        if (ts.isEmpty()) return null
        val mb = repo.mailboxIndex.first()
        return Undoable(
            "Moved to $name",
            repo.perform(Op.Move(ts.map { it.id }, mailboxId)),
            ts.flatMap { t -> restoreOps(t, listOf(mailboxId), mb) },
        )
    }

    /** Adds and removes labels. */
    suspend fun label(ts: List<ThreadSummary>, add: List<String>, remove: List<String>): Undoable? {
        if (ts.isEmpty()) return null
        val ids = ts.map { it.id }
        return Undoable("Labels updated", repo.perform(Op.Label(ids, add, remove)), listOf(Op.Label(ids, add = remove, remove = add)))
    }

    /**
     * Creates the label [name] in [accountId] and adds it to [ts], in one batch (the label op uses the new id).
     * Returns the new mailbox id.
     */
    suspend fun createLabel(ts: List<ThreadSummary>, accountId: String, name: String, newId: String): String {
        repo.perform(Op.CreateLabel(newId, accountId, name))
        val mine = ts.filter { it.accountId == accountId }
        if (mine.isNotEmpty()) repo.perform(Op.Label(mine.map { it.id }, add = listOf(newId), remove = emptyList()))
        return newId
    }

    suspend fun setCategory(ts: List<ThreadSummary>, category: Category): Undoable? {
        val moving = ts.filter { it.category != category }
        if (moving.isEmpty()) return null
        val inverse = moving.groupBy { it.category }.map { (prev, list) ->
            Op.SetCategory(list.map { it.id }, prev, applyToSender = true)
        }
        return Undoable(
            "Moved to ${category.name}",
            repo.perform(Op.SetCategory(moving.map { it.id }, category, applyToSender = true)),
            inverse,
        )
    }

    /** Takes an action back. */
    suspend fun undo(u: Undoable) {
        if (repo.cancel(u.queueId)) return
        u.inverse.forEach { repo.perform(it) }
    }
}
