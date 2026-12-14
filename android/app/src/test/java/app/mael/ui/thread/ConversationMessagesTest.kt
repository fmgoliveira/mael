package app.mael.ui.thread

import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Message
import app.mael.data.proto.MessageFlags
import app.mael.data.proto.MessageHeaders
import org.junit.Assert.assertEquals
import org.junit.Test

class ConversationMessagesTest {
    private val boxes = listOf(MailboxRole.Inbox, MailboxRole.Drafts, MailboxRole.Sent, MailboxRole.Trash).map {
        Mailbox(id = it.name, accountId = "a1", name = it.name, role = it, unreadCount = 0, totalCount = 0)
    }

    private fun m(id: String, draft: Boolean, vararg boxes: MailboxRole) = Message(
        id = id, threadId = "t1", accountId = "a1", mailboxIds = boxes.map { it.name },
        headers = MessageHeaders(
            subject = "Hello", from = emptyList(), to = emptyList(), cc = emptyList(), bcc = emptyList(),
            replyTo = emptyList(), date = 0, references = emptyList(),
        ),
        flags = MessageFlags(draft = draft), snippet = "", hasAttachments = false, size = 0,
    )

    @Test
    fun draftsDiscardedToTrashAreLeftOut() {
        val list = listOf(
            m("m1", false, MailboxRole.Inbox),
            m("d1", true, MailboxRole.Trash),
            m("d2", true, MailboxRole.Drafts),
            m("m2", false, MailboxRole.Sent),
        )
        assertEquals(listOf("m1", "d2", "m2"), conversationMessages(list, boxes).map { it.id })
    }

    @Test
    fun aConversationOfOnlyDiscardedDraftsStillShowsThem() {
        val list = listOf(m("d1", true, MailboxRole.Trash))
        assertEquals(1, conversationMessages(list, boxes).size)
    }
}
