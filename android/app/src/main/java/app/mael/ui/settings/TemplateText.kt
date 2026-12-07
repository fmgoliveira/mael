package app.mael.ui.settings

import app.mael.data.reader.escapeHtml

/**
 * Plain paragraphs to HTML, as the web's template editor does: a blank line starts a paragraph, a single
 * newline is a `<br>`. Variables like `{first_name}` pass through untouched.
 */
fun templateHtml(text: String): String =
    text.trim().split(Regex("\n{2,}")).filter { it.isNotBlank() }
        .joinToString("") { p -> "<p>" + escapeHtml(p.trim()).replace("\n", "<br>") + "</p>" }

private val Entities = mapOf("&amp;" to "&", "&lt;" to "<", "&gt;" to ">", "&quot;" to "\"", "&#39;" to "'", "&nbsp;" to " ")

/** HTML back to plain paragraphs for editing (web `toPlainText`, enough for templates). */
fun templateText(html: String): String {
    var s = html
        .replace(Regex("(?i)<br\\s*/?>"), "\n")
        .replace(Regex("(?i)</(p|div|h[1-6]|li|blockquote)>"), "\n\n")
        .replace(Regex("<[^>]*>"), "")
    for ((k, v) in Entities) s = s.replace(k, v)
    return s.lines().joinToString("\n") { it.trimEnd() }.replace(Regex("\n{3,}"), "\n\n").trim()
}
