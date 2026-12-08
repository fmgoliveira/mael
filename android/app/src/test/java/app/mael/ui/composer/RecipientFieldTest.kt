package app.mael.ui.composer

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RecipientFieldTest {
    @Test fun splitsFinishedAddressesFromTheTypedOne() {
        assertEquals(listOf("a@x.com", "Bob <b@y.com>") to "ca", splitRecipients("a@x.com, Bob <b@y.com>; ca"))
        assertEquals(emptyList<String>() to "ann", splitRecipients("ann"))
        assertEquals(listOf("a@x.com") to "", splitRecipients("a@x.com, "))
    }

    @Test fun joinsThemBack() {
        assertEquals("a@x.com, b@y.com, c", joinRecipients(listOf("a@x.com", "b@y.com"), "c"))
        assertEquals("", joinRecipients(emptyList(), ""))
    }

    @Test fun labelsAndValidity() {
        assertEquals("Bob", recipientLabel("Bob <b@y.com>"))
        assertEquals("a@x.com", recipientLabel("a@x.com"))
        assertEquals("nonsense", recipientLabel("nonsense"))
        assertTrue(isRecipient("a@x.com"))
        assertFalse(isRecipient("nonsense"))
    }
}
