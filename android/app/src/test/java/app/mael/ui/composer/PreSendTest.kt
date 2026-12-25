package app.mael.ui.composer

import app.mael.data.proto.ComposeWarning
import app.mael.data.proto.ComposeWarningKind
import app.mael.data.proto.DraftAttachment
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Same cases as web/src/lib/compose/presend.test.ts. */
class PreSendTest {
    private val none = emptyList<DraftAttachment>()
    private fun att(contentId: String?) = DraftAttachment("u1", "f.pdf", "application/pdf", 10, contentId)

    @Test fun `flags text that mentions an attachment in English and Portuguese`() {
        for (html in listOf(
            "<p>Please see the attached report.</p>",
            "<p>I have enclosed the contract.</p>",
            "<p>Attachments below.</p>",
            "<p>Segue em anexo o relat\u00f3rio.</p>",
            "<p>Segue anexo o documento.</p>",
            "<p>Anexei a fatura.</p>",
            "<p>Os ficheiros em anexo est\u00e3o corretos.</p>",
            "<p>Em Anexo vai o ficheiro</p>",
        )) assertTrue(html, forgottenAttachment(html, none))
    }

    @Test fun `leaves other text alone`() {
        for (html in listOf("<p>Thanks, talk soon.</p>", "<p>I am unattached to the outcome.</p>", "<p>Sem novidades.</p>"))
            assertFalse(html, forgottenAttachment(html, none))
    }

    @Test fun `a real file silences it but an inline image does not`() {
        val html = "<p>See attached.</p>"
        assertFalse(forgottenAttachment(html, listOf(att(null))))
        assertTrue(forgottenAttachment(html, listOf(att("cid1"))))
    }

    @Test fun `ignores the word inside quoted replies`() {
        assertFalse(forgottenAttachment("<p>Thanks!</p><blockquote><p>I attached the file</p></blockquote>", none))
    }

    @Test fun `only recipient warnings can be trusted`() {
        val typo = describe(ComposeWarning(ComposeWarningKind.RecipientTypo, "jhon@x.test", "john@x.test"))
        assertTrue(typo.text.contains("john@x.test"))
        assertEquals("jhon@x.test", typo.trust)
        assertNull(describe(ComposeWarning(ComposeWarningKind.AccountUsualOther, "a@x", "me@y")).trust)
        assertTrue(describe(ComposeWarning(ComposeWarningKind.RecipientReplyAll, count = 12)).text.contains("12"))
    }
}
