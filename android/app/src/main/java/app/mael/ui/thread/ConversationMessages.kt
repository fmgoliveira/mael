package app.mael.ui.thread

import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Message

/**
 * Messages a conversation shows. A discarded draft (a draft that is only in Trash) is left out,
 * as Gmail does; a conversation that is nothing but discarded drafts still shows them.
 */
fun conversationMessages(messages: List<Message>, mailboxes: List<Mailbox>): List<Message> {
    val trash = mailboxes.filter { it.role == MailboxRole.Trash }.mapTo(HashSet()) { it.id }
    val shown = messages.filter { m ->
        !m.flags.draft || m.mailboxIds.isEmpty() || !m.mailboxIds.all { it in trash }
    }
    return shown.ifEmpty { messages }
}
