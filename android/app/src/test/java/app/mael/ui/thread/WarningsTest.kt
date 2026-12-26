package app.mael.ui.thread

import app.mael.data.proto.MessageWarning
import app.mael.data.proto.WarningKind
import org.junit.Assert.assertTrue
import org.junit.Test

class WarningsTest {
    @Test
    fun everyKindNamesItsDetailInPlainWords() {
        assertTrue(warningText(MessageWarning(WarningKind.LookalikeDomain, "paypal.com")).contains("paypal.com"))
        assertTrue(warningText(MessageWarning(WarningKind.AuthFailed, "DKIM")).contains("DKIM"))
        assertTrue(warningText(MessageWarning(WarningKind.ReplyToMismatch, "other.net")).contains("other.net"))
        assertTrue(warningText(MessageWarning(WarningKind.DisplayNameSpoof, "a@b.c")).contains("a@b.c"))
    }

    @Test
    fun missingDetailsFallBackToGenericWords() {
        assertTrue(warningText(MessageWarning(WarningKind.ReplyToMismatch, null)).contains("another domain"))
    }
}
