package app.mael.ui.composer

import app.mael.data.proto.Address
import app.mael.data.reader.escapeHtml
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

// Template variables (#118). Port of web/src/lib/compose/template-vars.ts: both run the cases in
// web/fixtures/template-vars.json, so change them together.
//
// Syntax: `{{first_name}}` built-ins, `{{?label}}` / `{{?label|default}}` blanks, `\{{` literal braces.
// The single-brace `{first_name}` of the first templates still works for those three names.

/** What the variables are filled from. */
data class VarContext(
    /** First To recipient. */
    val to: Address? = null,
    /** The sending identity. */
    val me: Address? = null,
    val subject: String = "",
    val now: Instant = Instant.now(),
    val locale: Locale = Locale.getDefault(),
    val zone: ZoneId = ZoneId.systemDefault(),
)

/** A value the person has to type before the template can be inserted. */
data class Blank(val key: String, val label: String, val default: String)

enum class VarKind { Builtin, Blank, Unknown }

/** A variable found in a template text, for the editor's chips. */
data class Detected(val token: String, val kind: VarKind)

val BUILTINS = listOf("first_name", "name", "email", "my_name", "my_email", "date", "today", "weekday", "time", "subject")

/** One-line descriptions for the editor's help. */
val BUILTIN_HELP = mapOf(
    "first_name" to "First name of the first recipient",
    "name" to "Full name of the first recipient",
    "email" to "Address of the first recipient",
    "my_name" to "Your name on the sending identity",
    "my_email" to "Your sending address",
    "date" to "Today, long (25 December 2026)",
    "today" to "Today, short (25/12/2026)",
    "weekday" to "Day of the week",
    "time" to "Current time",
    "subject" to "Subject of the message",
)

private sealed interface Piece {
    data class Text(val s: String) : Piece
    data class Var(val name: String) : Piece
    data class Blank(val label: String, val def: String) : Piece
}

// `\{{` | `{{ ?label|default }}` | legacy `{first_name}`. Content may not contain braces, so nested or
// unclosed braces never match and stay as typed.
private val TOKEN = Regex("""\\\{\{|\{\{\s*(\?)?([^{}|]*?)\s*(?:\|([^{}]*))?\}\}|(?<!\{)\{(first_name|name|email)\}(?!\})""")

private fun scan(text: String): List<Piece> {
    val out = mutableListOf<Piece>()
    var last = 0
    for (m in TOKEN.findAll(text)) {
        val at = m.range.first
        if (at > last) out += Piece.Text(text.substring(last, at))
        last = m.range.last + 1
        val g = m.groups
        when {
            m.value == "\\{{" -> out += Piece.Text("{{")
            g[4] != null -> out += Piece.Var(g[4]!!.value)
            g[1] != null -> {
                val label = decodeEntities(g[2]?.value.orEmpty()).trim()
                if (label.isNotEmpty()) out += Piece.Blank(label, decodeEntities(g[3]?.value.orEmpty()))
                else out += Piece.Text(m.value)
            }
            g[2]?.value in BUILTINS -> out += Piece.Var(g[2]!!.value)
            else -> out += Piece.Text(m.value)
        }
    }
    if (last < text.length) out += Piece.Text(text.substring(last))
    return out
}

private val Entities = mapOf("&amp;" to "&", "&lt;" to "<", "&gt;" to ">", "&quot;" to "\"", "&#39;" to "'", "&nbsp;" to " ")

/** Template HTML holds escaped text; the prompt shows and re-escapes plain text. */
private fun decodeEntities(s: String): String = Regex("&(?:amp|lt|gt|quot|#39|nbsp);").replace(s) { Entities[it.value] ?: it.value }

/** First name from a display name, or a readable guess from the address (`ann.lee@x` → `Ann`). */
fun firstName(p: Address?): String {
    if (p == null) return ""
    val name = p.name.orEmpty().trim()
    if (name.isNotEmpty()) {
        // "Lee, Ann" is a surname first; take what follows the comma.
        val parts = if (',' in name) name.split(',').reversed().joinToString(" ") else name
        return parts.trim().split(Regex("""\s+""")).firstOrNull().orEmpty()
    }
    val word = p.email.substringBefore('@').split(Regex("[._+-]")).firstOrNull().orEmpty()
    return word.replaceFirstChar { it.uppercaseChar() }
}

private fun fmt(c: VarContext, f: DateTimeFormatter): String = f.withLocale(c.locale).withZone(c.zone).format(c.now)

/** Value of a built-in, or "" when it is not known yet (it then becomes a blank). */
private fun builtin(name: String, c: VarContext): String = when (name) {
    "first_name" -> firstName(c.to)
    "name" -> c.to?.name.orEmpty().trim().ifEmpty { firstName(c.to) }
    "email" -> c.to?.email.orEmpty()
    "my_name" -> c.me?.name.orEmpty().trim()
    "my_email" -> c.me?.email.orEmpty()
    "date" -> fmt(c, DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG))
    "today" -> fmt(c, DateTimeFormatter.ofLocalizedDate(FormatStyle.SHORT))
    "weekday" -> fmt(c, DateTimeFormatter.ofPattern("EEEE"))
    "time" -> fmt(c, DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT))
    "subject" -> c.subject.trim()
    else -> ""
}

private fun humanize(name: String): String = name.replace('_', ' ').replaceFirstChar { it.uppercaseChar() }

/** What still needs typing for these texts (subject and body), in order of appearance, one per key. */
fun blanksFor(texts: List<String>, ctx: VarContext): List<Blank> {
    val seen = LinkedHashMap<String, Blank>()
    for (text in texts) for (p in scan(text)) {
        when (p) {
            is Piece.Blank -> seen.getOrPut("?" + p.label) { Blank("?" + p.label, p.label, p.def) }
            is Piece.Var -> if (builtin(p.name, ctx).isEmpty()) seen.getOrPut(p.name) { Blank(p.name, humanize(p.name), "") }
            is Piece.Text -> Unit
        }
    }
    return seen.values.toList()
}

/**
 * Fills the variables. [values] answers the blanks by key; a missing answer falls back to the default
 * (or nothing). Values are escaped when [html], so a name cannot inject markup.
 */
fun resolveTemplate(text: String, ctx: VarContext, values: Map<String, String>, html: Boolean): String {
    fun put(v: String) = if (html) escapeHtml(v) else v
    return scan(text).joinToString("") { p ->
        when (p) {
            is Piece.Text -> p.s
            is Piece.Blank -> put(values["?" + p.label] ?: p.def)
            is Piece.Var -> put(builtin(p.name, ctx).ifEmpty { values[p.name].orEmpty() })
        }
    }
}

private val UNKNOWN = Regex("""(?<!\\)\{\{\s*([^{}?|\s][^{}|]*?)\s*(?:\|[^{}]*)?\}\}""")

/** Variables used in a text, for the editor's chips: known names, blanks, and unknown ones to flag. */
fun detectVariables(text: String): List<Detected> {
    val out = LinkedHashMap<String, Detected>()
    for (p in scan(text)) when (p) {
        is Piece.Var -> out.putIfAbsent(p.name, Detected(p.name, VarKind.Builtin))
        is Piece.Blank -> out.putIfAbsent("?" + p.label, Detected("?" + p.label, VarKind.Blank))
        is Piece.Text -> Unit
    }
    for (m in UNKNOWN.findAll(text)) {
        val name = m.groupValues[1]
        if (name !in BUILTINS) out.putIfAbsent(name, Detected(name, VarKind.Unknown))
    }
    return out.values.toList()
}

/** Plausible values for "Preview with sample values". */
fun sampleContext() = VarContext(
    to = Address("Ada Lovelace", "ada@example.com"),
    me = Address("Francisco", "me@example.com"),
    subject = "Quarterly plan",
)
