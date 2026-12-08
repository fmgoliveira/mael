package app.mael.data.mail

import app.mael.data.proto.Address
import app.mael.data.proto.Category
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.ThreadSummary

fun mailbox(id: String, role: MailboxRole, account: String = "a1") =
    Mailbox(id = id, accountId = account, name = id, role = role, unreadCount = 0, totalCount = 0)

val testMailboxes = listOf(
    mailbox("in", MailboxRole.Inbox),
    mailbox("ar", MailboxRole.Archive),
    mailbox("tr", MailboxRole.Trash),
    mailbox("sp", MailboxRole.Spam),
    mailbox("work", MailboxRole.Custom),
)

fun thread(
    id: String,
    date: Long = 1_000,
    labels: List<String> = listOf("in"),
    unread: Boolean = true,
    pinned: Boolean = false,
    category: Category = Category.People,
) = ThreadSummary(
    id = id,
    accountId = "a1",
    subject = "Subject $id",
    participants = listOf(Address("Ana", "ana@example.com")),
    snippet = "Snippet $id",
    lastDate = date,
    unread = unread,
    pinned = pinned,
    category = category,
    labels = labels,
    hasAttachments = false,
    messageCount = 1,
)
