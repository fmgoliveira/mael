package app.mael.ui.thread

import app.mael.data.proto.Address
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.MessageFlags
import app.mael.data.proto.MessageHeaders

/** A long, real-looking conversation for the scrolling tests: twelve messages, the newsletter-sized ones open. */
object LongThread {
    /** Story blocks per body (about 250px each). */
    const val stories = 12

    val me: Address = Address("Ada", "ada@example.com")
    val people: List<Address> = listOf(Address("Grace Hopper", "grace@example.com"), Address("The Weekly", "news@weekly.example"), me)

    fun msg(i: Int) = Message(
        id = "m$i", threadId = "t", accountId = "a1", mailboxIds = listOf("in1"),
        headers = MessageHeaders(
            subject = "Long thread", from = listOf(people[i % 3]), to = listOf(me), cc = emptyList(), bcc = emptyList(),
            replyTo = emptyList(), date = 1_700_000_000_000 + i * 3_600_000L, references = emptyList(),
        ),
        flags = MessageFlags(seen = true), snippet = "Sender $i says hello", hasAttachments = false, size = 1000,
    )

    /** A newsletter-sized body: a wide table layout, coloured blocks, image placeholders with fixed sizes, quoted history. */
    fun body(i: Int) = MessageBody(
        messageId = "m$i",
        html = buildString {
            append("<table width=\"100%\" cellpadding=\"0\" style=\"background:#ffffff;font-family:Georgia\"><tr><td style=\"padding:16px\">")
            append("<h1 style=\"color:#1a1a2e\">Issue $i</h1>")
            repeat(stories) { s ->
                append("<table width=\"100%\" style=\"background:${if (s % 2 == 0) "#f3e8ff" else "#e0f2fe"};border-radius:8px;margin:12px 0\"><tr>")
                append("<td width=\"120\"><div style=\"width:120px;height:90px;background:#cbd5e1\"></div></td>")
                append("<td style=\"padding:12px;color:#333333\"><b>Story $s</b><p>")
                append("Compilers, coffee and conferences. ".repeat(8))
                append("</p></td></tr></table>")
            }
            append("<blockquote style=\"border-left:3px solid #ccc;padding-left:8px;color:#666\">")
            repeat(10) { append("<p>&gt; Earlier message line $it, quoted for context.</p>") }
            append("</blockquote></td></tr></table>")
        },
        attachments = emptyList(),
    )

    val count = 12
    val messages = (0 until count).map(::msg)
    val open = setOf(1, 4, 7, 10, 11)

}
