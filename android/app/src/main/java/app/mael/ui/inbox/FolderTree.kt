package app.mael.ui.inbox

import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole

/** One folder of an account's tree: its [depth] and the [label] shown (the last part of "Parent/Child"). */
data class Folder(val mailbox: Mailbox, val depth: Int, val label: String)

private val RoleOrder = listOf(
    MailboxRole.Inbox, MailboxRole.Drafts, MailboxRole.Sent, MailboxRole.Archive,
    MailboxRole.Spam, MailboxRole.Trash, MailboxRole.Custom,
)

/**
 * Folders as a depth-first tree (port of web `folderTree`): `parentId` nests them, and so does a
 * "Parent/Child" name when no parent is set. System folders first, then custom ones by name.
 */
fun folderTree(all: List<Mailbox>): List<Folder> {
    val byId = all.associateBy { it.id }
    val byName = all.associateBy { it.name }
    fun parentOf(m: Mailbox): Mailbox? {
        if (m.role != MailboxRole.Custom) return null
        val p = m.parentId?.let(byId::get)
        if (p != null && p.id != m.id) return p
        val cut = m.name.lastIndexOf('/')
        return if (cut > 0) byName[m.name.substring(0, cut)] else null
    }
    val kids = all.groupBy { parentOf(it)?.id }
    val order = compareBy<Mailbox>({ RoleOrder.indexOf(it.role) }, { it.name })
    val out = mutableListOf<Folder>()
    val seen = HashSet<String>()
    fun walk(key: String?, depth: Int) {
        for (m in kids[key].orEmpty().sortedWith(order)) {
            if (!seen.add(m.id)) continue
            val cut = m.name.lastIndexOf('/')
            out += Folder(m, depth, if (depth > 0 && cut >= 0) m.name.substring(cut + 1) else m.name)
            walk(m.id, depth + 1)
        }
    }
    walk(null, 0)
    return out
}
