package app.mael.push

import app.mael.data.proto.Address
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PushTest {
    @Test
    fun parsesTheServersNewMailPush() {
        assertEquals(
            NewMail("acc1", "thr1"),
            NewMail.parse(mapOf("type" to "new_mail", "account_id" to "acc1", "thread_id" to "thr1")),
        )
    }

    @Test
    fun ignoresOtherOrBrokenPushes() {
        assertNull(NewMail.parse(emptyMap()))
        assertNull(NewMail.parse(mapOf("type" to "other", "account_id" to "a", "thread_id" to "t")))
        assertNull(NewMail.parse(mapOf("type" to "new_mail", "account_id" to "a")))
        assertNull(NewMail.parse(mapOf("type" to "new_mail", "account_id" to " ", "thread_id" to "t")))
        assertNull(NewMail.parse(mapOf("type" to "new_mail", "account_id" to "a", "thread_id" to "t".repeat(300))))
    }

    @Test
    fun notificationSaysWhoAndWhat() {
        assertEquals(
            NotificationText("Ada", "Lunch?", "Lunch?\nAre you free"),
            notificationText(Address("Ada", "ada@x.com"), "Lunch?", "Are you free"),
        )
        assertEquals("ada@x.com", notificationText(Address(null, "ada@x.com"), "", "").title)
        assertEquals(NotificationText("New mail", "(no subject)", "(no subject)"), notificationText(null, " ", ""))
    }
}
