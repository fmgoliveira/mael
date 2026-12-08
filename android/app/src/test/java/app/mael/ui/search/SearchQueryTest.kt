package app.mael.ui.search

import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchQueryTest {
    @Test fun operatorsBecomeChips() {
        val (chips, text) = splitQuery("from:ann -is:read \"q1 plan\" budget subject:\"big deal\"")
        assertEquals(listOf("from:ann", "-is:read", "subject:\"big deal\""), chips)
        assertEquals("\"q1 plan\" budget", text)
        assertTrue(isOperator("has:attachment"))
        assertFalse(isOperator("hello:"))
        assertFalse(isOperator("foo:bar"))
    }

    @Test fun joinSkipsEmptyParts() {
        assertEquals("from:ann hello", joinQuery(listOf("from:ann"), " hello "))
        assertEquals("", joinQuery(emptyList(), "  "))
    }

    @Test fun findsTheOperatorBeingTyped() {
        val at = operatorAt("budget -is:un")!!
        assertEquals("-", at.neg)
        assertEquals("is", at.op)
        assertEquals("un", at.q)
        assertEquals(7, at.start)
        assertNull(operatorAt("budget"))
        assertNull(operatorAt("nope:x"))
    }

    @Test fun completesOperatorNames() {
        assertEquals("ha", operatorNameAt("find ha")!!.first)
        assertEquals(listOf("has:"), operatorNames("ha").map { it.token })
        assertEquals(listOf("-is:", "-in:"), operatorNames("-i").map { it.token })
        assertNull(operatorNameAt("from"))
        assertNull(operatorNameAt("zz"))
    }

    @Test fun suggestsValues() {
        val boxes = listOf(
            Mailbox("m1", "a", "Q1 Plans", MailboxRole.Custom, null, 0, 0),
            Mailbox("m2", "a", "Work/q1 plans", MailboxRole.Custom, null, 0, 0),
            Mailbox("m3", "a", "Inbox", MailboxRole.Inbox, null, 0, 0),
        )
        val labels = valueSuggestions("label", "q1", boxes, emptyList(), 0, "-")
        assertEquals(listOf("-label:\"q1 plans\""), labels.map { it.token })
        assertEquals(listOf("is:unread"), valueSuggestions("is", "unr", boxes, emptyList(), 0).map { it.token })
        assertTrue(valueSuggestions("in", "", boxes, emptyList(), 0).any { it.token == "in:inbox" })
        val dates = valueSuggestions("after", "", boxes, emptyList(), 1_800_000_000_000L)
        assertEquals(5, dates.size)
        assertTrue(dates.all { Regex("\\d{4}-\\d{2}-\\d{2}").matches(it.sub!!) })
    }

    @Test fun chipTextIsReadable() {
        assertEquals("not from: ann", chipLabel("-from:ann"))
        assertEquals("subject: big deal", chipLabel("subject:\"big deal\""))
    }
}
