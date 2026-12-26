package app.mael.ui.search

import app.mael.data.proto.Account
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import java.time.Instant
import java.time.ZoneId

/**
 * Port of web/src/lib/search/tokens.ts and suggest.ts: operators turn into chips, and the word being
 * typed suggests operator names and their values. Contacts for `from:` / `to:` come from the server.
 */
val OPERATORS = listOf("from", "to", "subject", "note", "has", "is", "in", "label", "account", "category", "before", "after")

private val OPERATOR_TOKEN = Regex("^-?(from|to|subject|note|has|is|in|label|account|category|before|after):(?:\"[^\"]+\"|\\S+)$", RegexOption.IGNORE_CASE)
private val WORDS = Regex("-?\\w+:\"[^\"]*\"|\"[^\"]*\"|\\S+")

/** True for a complete operator token such as `from:ann`, `-is:read` or `subject:"q1 plan"`. */
fun isOperator(word: String): Boolean = OPERATOR_TOKEN.matches(word)

/** Operator tokens become chips; everything else stays as typed text. */
fun splitQuery(q: String): Pair<List<String>, String> {
    val chips = ArrayList<String>()
    val rest = ArrayList<String>()
    for (m in WORDS.findAll(q)) (if (isOperator(m.value)) chips else rest).add(m.value)
    return chips to rest.joinToString(" ")
}

/** The query a set of chips and text stands for. */
fun joinQuery(chips: List<String>, text: String): String = (chips + text.trim()).filter { it.isNotEmpty() }.joinToString(" ")

/** `-from:ann` → "Not from: ann", for a chip's text. */
fun chipLabel(token: String): String {
    val neg = token.startsWith("-")
    val body = token.removePrefix("-")
    val op = body.substringBefore(':')
    val value = body.substringAfter(':').trim('"')
    return (if (neg) "not " else "") + "$op: $value"
}

private val HINT = mapOf(
    "from" to "Sender",
    "to" to "Recipient",
    "subject" to "Words in the subject",
    "note" to "Words in your private notes",
    "has" to "has:attachment",
    "is" to "Unread, read, starred, pinned, draft",
    "in" to "Folder: inbox, sent, done…",
    "label" to "Your folders and labels",
    "account" to "One account",
    "category" to "People, invitations, notifications, newsletters",
    "before" to "Date (YYYY-MM-DD)",
    "after" to "Date (YYYY-MM-DD)",
)

/** The operator being typed at the end of [text]: `-is:un` → neg "-", op "is", q "un". */
data class OperatorAt(val neg: String, val op: String, val q: String, val start: Int)

private val OP_AT = Regex("(?:^|\\s)(-?)([a-z]+):([^\\s\"]*)$", RegexOption.IGNORE_CASE)
private val NAME_AT = Regex("(?:^|\\s)(-?[a-z]{2,})$", RegexOption.IGNORE_CASE)

fun operatorAt(text: String): OperatorAt? {
    val m = OP_AT.find(text) ?: return null
    val op = m.groupValues[2].lowercase()
    if (op !in OPERATORS) return null
    val start = text.length - m.value.trimStart().length
    return OperatorAt(m.groupValues[1], op, m.groupValues[3], start)
}

/** A word at the end of [text] that starts an operator name (`ha` → `has:`): its start index, or null. */
fun operatorNameAt(text: String): Pair<String, Int>? {
    val m = NAME_AT.find(text) ?: return null
    val word = m.groupValues[1]
    val bare = word.removePrefix("-").lowercase()
    if (OPERATORS.none { it.startsWith(bare) && it != bare }) return null
    return word to (text.length - word.length)
}

data class OperatorName(val token: String, val hint: String)

/** Operator names that complete [word], with what each one is for. */
fun operatorNames(word: String): List<OperatorName> {
    val neg = if (word.startsWith("-")) "-" else ""
    val bare = word.removePrefix("-").lowercase()
    return OPERATORS.filter { it.startsWith(bare) && it != bare }.map { OperatorName("$neg$it:", HINT.getValue(it)) }
}

/** One value suggestion: what the list shows, and the complete token it adds (`label:"q1 plans"`). */
data class ValueSuggestion(val label: String, val sub: String?, val token: String)

private val ROLE_NAMES = mapOf(
    MailboxRole.Inbox to "Inbox",
    MailboxRole.Sent to "Sent",
    MailboxRole.Drafts to "Drafts",
    MailboxRole.Archive to "Done",
    MailboxRole.Snoozed to "Snoozed",
    MailboxRole.Spam to "Spam",
    MailboxRole.Trash to "Trash",
)
private val ROLE_WORDS = mapOf(
    MailboxRole.Inbox to "inbox",
    MailboxRole.Sent to "sent",
    MailboxRole.Drafts to "drafts",
    MailboxRole.Archive to "archive",
    MailboxRole.Snoozed to "snoozed",
    MailboxRole.Spam to "spam",
    MailboxRole.Trash to "trash",
)
private val CATEGORIES = listOf("people", "invitations", "notifications", "newsletters")

private fun quoteIf(v: String) = if (v.any { it.isWhitespace() }) "\"$v\"" else v

private fun day(ms: Long): String =
    Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).toLocalDate().toString()

private data class Candidate(val label: String, val sub: String? = null, val value: String)

private fun customs(mailboxes: List<Mailbox>): List<Candidate> =
    mailboxes.filter { it.role == MailboxRole.Custom }
        .map { it.name.substringAfterLast('/') }
        .distinctBy { it.lowercase() }
        .sortedBy { it.lowercase() }
        .map { Candidate(it, value = it.lowercase()) }

/** Values for [op] matching what was typed so far. Contacts (`from`, `to`) are not here. */
fun valueSuggestions(op: String, q: String, mailboxes: List<Mailbox>, accounts: List<Account>, now: Long, neg: String = ""): List<ValueSuggestion> {
    val all: List<Candidate> = when (op) {
        "has" -> listOf(Candidate("attachment", "Has files attached", "attachment"))
        "is" -> listOf("unread", "read", "starred", "pinned", "draft").map { Candidate(it, value = it) }
        "category" -> CATEGORIES.map { Candidate(it, value = it) }
        "in" -> ROLE_WORDS.map { (role, word) -> Candidate(word, ROLE_NAMES[role]?.takeIf { it.lowercase() != word }, word) } + customs(mailboxes)
        "label" -> customs(mailboxes)
        "account" -> accounts.map { Candidate(it.name, it.email, it.email) }
        "before", "after" -> {
            val d = 86_400_000L
            listOf("Today" to 0L, "Yesterday" to 1L, "A week ago" to 7L, "A month ago" to 30L, "A year ago" to 365L)
                .map { (label, days) -> day(now - days * d).let { Candidate(label, it, it) } }
        }
        else -> emptyList()
    }
    val needle = q.lowercase().removePrefix("\"")
    return all
        .filter { needle.isEmpty() || it.value.lowercase().contains(needle) || it.label.lowercase().contains(needle) || (it.sub ?: "").lowercase().contains(needle) }
        .take(20)
        .map { ValueSuggestion(it.label, it.sub, "$neg$op:${quoteIf(it.value)}") }
}
