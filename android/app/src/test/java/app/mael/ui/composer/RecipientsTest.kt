package app.mael.ui.composer

import app.mael.data.proto.Address
import app.mael.data.proto.Identity
import app.mael.data.proto.Message
import app.mael.data.proto.MessageFlags
import app.mael.data.proto.MessageHeaders
import org.junit.Assert.assertEquals
import org.junit.Test

/** The same cases as web/src/lib/compose/compose.test.ts. */
class RecipientsTest {
    private val own = setOf("me@example.com", "alias@example.com")
    private fun a(email: String, name: String? = null) = Address(name, email)

    private fun m(
        from: List<Address> = listOf(a("ada@example.com", "Ada")),
        to: List<Address> = listOf(a("me@example.com")),
        cc: List<Address> = emptyList(),
        replyTo: List<Address> = emptyList(),
    ) = Message(
        id = "m1",
        threadId = "t1",
        accountId = "a1",
        mailboxIds = emptyList(),
        headers = MessageHeaders(
            subject = "Hello", from = from, to = to, cc = cc, bcc = emptyList(), replyTo = replyTo,
            date = 0, references = emptyList(),
        ),
        flags = MessageFlags(),
        snippet = "",
        hasAttachments = false,
        size = 0,
    )

    @Test
    fun replyGoesToReplyToElseFrom() {
        assertEquals(listOf("ada@example.com"), replyRecipients(m(), ReplyKind.Reply, own).first.map { it.email })
        assertEquals(
            listOf("list@example.com"),
            replyRecipients(m(replyTo = listOf(a("list@example.com"))), ReplyKind.Reply, own).first.map { it.email },
        )
    }

    @Test
    fun replyAllAddsTheOthersNeverYourselfNeverDuplicates() {
        val msg = m(
            to = listOf(a("me@example.com"), a("bob@example.com")),
            cc = listOf(a("Ada@example.com"), a("carol@example.com"), a("alias@example.com")),
        )
        val (to, cc) = replyRecipients(msg, ReplyKind.ReplyAll, own)
        assertEquals(listOf("ada@example.com", "bob@example.com"), to.map { it.email })
        assertEquals(listOf("carol@example.com"), cc.map { it.email })
    }

    @Test
    fun replyingToYourOwnMessageAnswersThePeopleYouWroteTo() {
        val mine = m(from = listOf(a("me@example.com")), to = listOf(a("bob@example.com")))
        assertEquals(listOf("bob@example.com"), replyRecipients(mine, ReplyKind.Reply, own).first.map { it.email })
        assertEquals(listOf("bob@example.com"), replyRecipients(mine, ReplyKind.ReplyAll, own).first.map { it.email })
    }

    @Test
    fun repliesFromTheAddressTheMessageWasSentTo() {
        fun id(id: String, account: String, email: String, default: Boolean) =
            Identity(id = id, accountId = account, name = "Me", email = email, isDefault = default)
        val ids = listOf(
            id("i1", "a1", "me@example.com", true),
            id("i2", "a1", "alias@example.com", false),
            id("i3", "a2", "me@work.example", true),
        )
        assertEquals("i2", pickIdentity(ids, m(to = listOf(a("alias@example.com"))), "a1")?.id)
        assertEquals("i1", pickIdentity(ids, m(to = listOf(a("x@y.z"))), "a1")?.id)
        assertEquals("i3", pickIdentity(ids, null, "a2")?.id)
    }

    @Test
    fun prefixesSubjectsOnce() {
        assertEquals("Re: Lunch", prefixedSubject("Lunch", ReplyKind.Reply))
        assertEquals("Re: Lunch", prefixedSubject("Re: Re: Lunch", ReplyKind.Reply))
        assertEquals("Fwd: Lunch", prefixedSubject("RE: Lunch", ReplyKind.Forward))
        assertEquals("Fwd: Lunch", prefixedSubject("Fwd: Lunch", ReplyKind.Forward))
    }

    @Test
    fun parsesTypedAndPastedAddresses() {
        val (good, bad) = parseAddresses("Ada <ada@x.com>, \"Grace H\" <g@y.com>; plain@z.org, junk")
        assertEquals(listOf(a("ada@x.com", "Ada"), a("g@y.com", "Grace H"), a("plain@z.org")), good)
        assertEquals(listOf("junk"), bad)
        assertEquals(good, parseAddresses(formatAddresses(good)).first)
    }

    @Test
    fun plainBodiesBecomeEscapedParagraphs() {
        assertEquals("<p>a &lt;b&gt; &amp; c</p><p></p><p>d</p>", plainToHtml("a <b> & c\n\nd"))
    }
}
