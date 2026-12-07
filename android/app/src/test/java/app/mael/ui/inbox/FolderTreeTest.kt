package app.mael.ui.inbox

import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import org.junit.Assert.assertEquals
import org.junit.Test

class FolderTreeTest {
    private fun mb(id: String, name: String, role: MailboxRole = MailboxRole.Custom, parent: String? = null) =
        Mailbox(id = id, accountId = "a", name = name, role = role, parentId = parent, unreadCount = 0, totalCount = 0)

    @Test fun `system folders come first in role order, custom ones by name`() {
        val out = folderTree(
            listOf(mb("z", "Zeta"), mb("t", "Trash", MailboxRole.Trash), mb("a", "Alpha"), mb("i", "INBOX", MailboxRole.Inbox), mb("s", "Sent", MailboxRole.Sent)),
        )
        assertEquals(listOf("i", "s", "t", "a", "z"), out.map { it.mailbox.id })
        assertEquals(listOf(0, 0, 0, 0, 0), out.map { it.depth })
    }

    @Test fun `parent ids and slash names both nest, with the last part as the label`() {
        val out = folderTree(
            listOf(mb("w", "Work"), mb("c", "Work/Clients"), mb("x", "Acme", parent = "c"), mb("p", "Personal")),
        )
        assertEquals(listOf("p", "w", "c", "x"), out.map { it.mailbox.id })
        assertEquals(listOf(0, 0, 1, 2), out.map { it.depth })
        assertEquals(listOf("Personal", "Work", "Clients", "Acme"), out.map { it.label })
    }

    @Test fun `a folder that is its own parent is still listed once`() {
        val out = folderTree(listOf(mb("s", "Self", parent = "s")))
        assertEquals(listOf("s"), out.map { it.mailbox.id })
    }
}
