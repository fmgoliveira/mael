package app.mael.data.mail

import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Op
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LabelsTest {
    private val boxes = listOf(mailbox("in", MailboxRole.Inbox), mailbox("work", MailboxRole.Custom).copy(name = "Work"))

    @Test fun `names follow the server's rules and must be new in the account`() {
        assertNull(labelNameProblem("Receipts", "a1", boxes))
        assertEquals("The label needs a name.", labelNameProblem("  ", "a1", boxes))
        assertEquals("The name can't start or end with a space.", labelNameProblem(" Receipts", "a1", boxes))
        assertEquals("The name is longer than 100 characters.", labelNameProblem("x".repeat(101), "a1", boxes))
        assertNull(labelNameProblem("x".repeat(100), "a1", boxes))
        assertEquals("The name can't contain / or \\.", labelNameProblem("a/b", "a1", boxes))
        assertEquals("The name can't contain / or \\.", labelNameProblem("a\\b", "a1", boxes))
        assertEquals("The name can't contain / or \\.", labelNameProblem("a\tb", "a1", boxes))
        assertEquals("A label or folder named work already exists.", labelNameProblem("work", "a1", boxes))
        assertEquals("A label or folder named IN already exists.", labelNameProblem("IN", "a1", boxes.map { it.copy(name = it.id) }))
        assertNull(labelNameProblem("Work", "a2", boxes))
    }

    @Test fun `a pending create_label shows as a custom mailbox until the server knows it`() {
        val pending = listOf(Op.CreateLabel("mb-new", "a1", "Receipts"), Op.Label(listOf("t"), listOf("mb-new"), emptyList()))
        val shown = withPendingLabels(boxes, pending)
        assertEquals(listOf("in", "work", "mb-new"), shown.map { it.id })
        assertEquals(MailboxRole.Custom, shown.last().role)
        // Once synced, the server's row wins and no duplicate appears.
        val synced = boxes + mailbox("mb-new", MailboxRole.Custom)
        assertEquals(synced, withPendingLabels(synced, pending))
    }
}
