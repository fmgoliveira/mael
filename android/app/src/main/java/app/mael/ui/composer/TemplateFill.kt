package app.mael.ui.composer

import app.mael.data.proto.Address
import app.mael.data.reader.escapeHtml

// Port of web/src/lib/library/templates.ts: `{first_name}`, `{name}` and `{email}` from the first recipient.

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

/** Fills `{variable}` placeholders; values are escaped when [html]. A variable with no value is left as typed. */
fun fillTemplate(text: String, p: Address?, html: Boolean): String {
    val vars = mapOf(
        "first_name" to firstName(p),
        "name" to (p?.name.orEmpty().trim().ifEmpty { firstName(p) }),
        "email" to p?.email.orEmpty(),
    )
    return Regex("""\{([a-z_]+)\}""").replace(text) { m ->
        val v = vars[m.groupValues[1]]
        if (v.isNullOrEmpty()) m.value else if (html) escapeHtml(v) else v
    }
}
