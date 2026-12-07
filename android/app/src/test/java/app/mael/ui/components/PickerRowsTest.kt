package app.mael.ui.components

import app.mael.data.mail.mailbox
import app.mael.data.mail.thread
import app.mael.data.proto.Account
import app.mael.data.proto.AccountStatus
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Provider
import org.junit.Assert.assertEquals
import org.junit.Test

class PickerRowsTest {
    private val boxes = listOf(
        mailbox("in", MailboxRole.Inbox),
        mailbox("dr", MailboxRole.Drafts),
        mailbox("sn", MailboxRole.Snoozed),
        mailbox("work", MailboxRole.Custom),
        mailbox("clients", MailboxRole.Custom).copy(parentId = "work"),
        mailbox("home", MailboxRole.Custom),
        mailbox("other", MailboxRole.Custom, account = "a2"),
    )
    private val accounts = listOf(Account("a1", "Personal", "a@x", Provider.Imap, 0, AccountStatus.Ok, position = 0))

    @Test fun `move lists the account's folder tree without snoozed and drafts`() {
        val rows = pickerRows(PickerKind.Move, listOf(thread("t")), boxes, accounts, "")
        assertEquals(listOf("in", "work", "clients", "home"), rows.map { it.id })
        assertEquals(listOf(0, 0, 1, 0), rows.map { it.depth })
        assertEquals(listOf(true, false, false, false), rows.map { it.checked })
    }

    @Test fun `labels are only custom ones, checked or partly checked across threads`() {
        val ts = listOf(thread("t", labels = listOf("in", "work", "home")), thread("u", labels = listOf("in", "work")))
        val rows = pickerRows(PickerKind.Label, ts, boxes, accounts, "")
        assertEquals(listOf("work", "clients", "home"), rows.map { it.id })
        assertEquals(listOf(true, false, false), rows.map { it.checked })
        assertEquals(listOf(false, false, true), rows.map { it.partly })
    }

    @Test fun `a query ranks flat`() {
        val rows = pickerRows(PickerKind.Label, listOf(thread("t")), boxes, accounts, "cli")
        assertEquals(listOf("clients"), rows.map { it.id })
        assertEquals(0, rows.single().depth)
    }

    @Test fun `create is offered for a new label name in one account only`() {
        val rows = pickerRows(PickerKind.Label, listOf(thread("t")), boxes, accounts, "work")
        assertEquals(false, offersCreate(PickerKind.Label, "work", rows))
        assertEquals(false, offersCreate(PickerKind.Label, "  ", rows))
        assertEquals(true, offersCreate(PickerKind.Label, "Receipts", pickerRows(PickerKind.Label, listOf(thread("t")), boxes, accounts, "Receipts")))
        assertEquals(false, offersCreate(PickerKind.Move, "Receipts", emptyList()))
        assertEquals("a1", labelAccount(listOf(thread("t"), thread("u"))))
        assertEquals(null, labelAccount(listOf(thread("t"), thread("u").copy(accountId = "a2"))))
    }
}
