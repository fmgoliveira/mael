package app.mael.ui.composer

import app.mael.data.proto.ComposeWarning
import app.mael.data.proto.ComposeWarningKind
import app.mael.data.proto.DraftAttachment
import app.mael.ui.settings.templateText

// Pre-send checks (#119). Port of web/src/lib/compose/presend.ts: keep the wording in step.

/** The server may take this long; after that the message goes without its answer. */
const val CHECK_TIMEOUT_MS = 800L

/** One line in the dialog: what is wrong and why it matters. */
data class Finding(val id: String, val text: String, val why: String, val trust: String? = null)

// English and Portuguese. Letters around the word are checked, so "unattached" and "anexos" differ.
private val MENTIONS = Regex(
    """(?<![\p{L}])(attach(?:ed|ment|ments|ing)?|enclosed|enclosure|anex(?:o|os|ei|ou|ado|ada|ados|adas)|em anexo|segue(?:m)? (?:em )?anexo)(?![\p{L}])""",
    setOf(RegexOption.IGNORE_CASE),
)

/** The text the person wrote: quoted replies (`<blockquote>`) are not theirs. The signature is kept apart from the editor. */
private fun written(editorHtml: String): String =
    templateText(Regex("<blockquote\\b[\\s\\S]*?</blockquote>", RegexOption.IGNORE_CASE).replace(editorHtml, " "))

/** Whether the body talks about an attachment while the message carries none (inline images do not count). */
fun forgottenAttachment(editorHtml: String, files: List<DraftAttachment>): Boolean {
    if (files.any { it.contentId == null }) return false
    return MENTIONS.containsMatchIn(written(editorHtml))
}

val AttachmentFinding = Finding(
    "attachment",
    "You mention an attachment, but nothing is attached.",
    "Your message says \u201cattached\u201d, \u201cenclosed\u201d or \u201canexo\u201d.",
)

/** The dialog text of a server warning. */
fun describe(w: ComposeWarning): Finding {
    val r = w.recipient ?: "this address"
    val other = w.other ?: "this address"
    return when (w.kind) {
        ComposeWarningKind.AccountNotAddressed -> Finding(
            "acct-${w.other}",
            "The original was sent to $other, but this reply goes out from another address.",
            "The other person may not recognise the sender, or may reply to the wrong inbox.",
        )
        ComposeWarningKind.AccountUsualOther -> Finding(
            "usual-${w.recipient}",
            "You usually write to $r from $other.",
            "You have not written to them from the address selected in From.",
        )
        ComposeWarningKind.RecipientTypo -> Finding(
            "typo-${w.recipient}",
            "$r is new. Did you mean $other?",
            "You have never written to or heard from this address, and it looks like a known one.",
            trust = w.recipient,
        )
        ComposeWarningKind.RecipientNewDomain -> Finding(
            "domain-${w.recipient}",
            "$r is outside this conversation, which has only been with $other.",
            "Adding someone from another organisation shares the whole thread with them.",
            trust = w.recipient,
        )
        ComposeWarningKind.RecipientReplyAll -> Finding(
            "reply-all",
            "This reply goes to ${w.count ?: "many"} people.",
            "Check that everyone needs to see it.",
        )
    }
}

/** A link that dies before a scheduled message goes out. */
fun expiringFinding(l: LinkedFile): Finding = Finding(
    "expires-${l.filename}",
    "The link to ${l.filename} stops working on ${java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG).format(java.util.Date(l.expiresAt))}, before this message is sent.",
    "The person reading it would find a dead link. Make a new link with a longer expiry.",
)
