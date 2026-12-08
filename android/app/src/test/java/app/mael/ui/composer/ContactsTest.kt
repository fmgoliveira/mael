package app.mael.ui.composer

import app.mael.data.proto.Address
import app.mael.data.proto.Category
import app.mael.data.proto.ThreadSummary
import org.junit.Assert.assertEquals
import org.junit.Test

/** Same cases as the web's `contacts` tests, plus the field completion. */
class ContactsTest {
    private fun thread(id: String, people: List<Address>, last: Long) = ThreadSummary(
        id = id, accountId = "a", subject = "", participants = people, snippet = "", lastDate = last,
        unread = false, pinned = false, category = Category.People, labels = emptyList(), hasAttachments = false, messageCount = 1,
    )

    private val book = buildContacts(
        listOf(
            thread("1", listOf(Address("Ada Lovelace", "ada@x.com"), Address(null, "me@example.com")), 100),
            thread("2", listOf(Address(null, "ada@x.com")), 300),
            thread("3", listOf(Address("Grace Hopper", "grace@navy.mil")), 200),
        ),
        setOf("me@example.com"),
    )

    @Test fun `collects participants, merges by address and skips yourself`() {
        assertEquals(2, book.size)
        assertEquals(Contact("Ada Lovelace", "ada@x.com", 2, 300), book.first { it.email == "ada@x.com" })
    }

    @Test fun `suggests by name word or address, excluding chosen ones`() {
        assertEquals(listOf("ada@x.com"), suggest(book, "love", emptySet()).map { it.email })
        assertEquals(listOf("grace@navy.mil"), suggest(book, "gr", emptySet()).map { it.email })
        assertEquals(listOf("grace@navy.mil"), suggest(book, "a", setOf("ada@x.com")).map { it.email })
        assertEquals(emptyList<Contact>(), suggest(book, "", emptySet()))
    }

    @Test fun `completes the address being typed`() {
        assertEquals("gr", typedToken("Ada <ada@x.com>, gr"))
        assertEquals("Ada <ada@x.com>, Grace Hopper <grace@navy.mil>, ", completeToken("Ada <ada@x.com>, gr", Address("Grace Hopper", "grace@navy.mil")))
        assertEquals("ada@x.com, ", completeToken("lee", Address("Lee, Ann", "ada@x.com")))
        assertEquals(parseAddresses(completeToken("a", Address("Ada", "ada@x.com"))).first, listOf(Address("Ada", "ada@x.com")))
    }
}
