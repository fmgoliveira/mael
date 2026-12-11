package app.mael.data.reader

import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

/**
 * Colours the dark theme of a message forgot (port of the colour rules of web `mail/darkmode.ts`).
 *
 * A newsletter's own dark theme (`prefers-color-scheme: dark` rules) usually restyles only the parts its author
 * thought of: a title still carries its inline dark grey, a wrapper still carries its white `bgcolor`. The reader
 * runs no script, so it cannot measure the result; instead [fillDarkGaps] rewrites the colours the message set
 * inline (style attributes, `bgcolor`, `<font color>`): dark text is lightened and light backgrounds are darkened,
 * keeping hue. The message's own dark rules still win where they exist (they are `!important`).
 */
private const val DARK_TEXT_BELOW = 0.3
private const val LIGHT_BG_ABOVE = 0.55
private const val PAPER_ABOVE = 0.9

private val STYLE = Regex("""(\sstyle\s*=\s*)("[^"]*"|'[^']*')""", RegexOption.IGNORE_CASE)
private val BGCOLOR = Regex("""(\sbgcolor\s*=\s*)("[^"]*"|'[^']*')""", RegexOption.IGNORE_CASE)
private val FONT_COLOR = Regex("""(<font\b[^>]*?\scolor\s*=\s*)("[^"]*"|'[^']*')""", RegexOption.IGNORE_CASE)
private val HEX = Regex("""^#([0-9a-f]{3}|[0-9a-f]{6})$""")
private val RGB = Regex("""^rgba?\(\s*(\d{1,3})[\s,]+(\d{1,3})[\s,]+(\d{1,3})\s*(?:[,/]\s*([\d.]+%?)\s*)?\)$""")
private val NAMED = mapOf(
    "white" to 0xFFFFFF, "black" to 0x000000, "whitesmoke" to 0xF5F5F5, "gainsboro" to 0xDCDCDC,
    "lightgray" to 0xD3D3D3, "lightgrey" to 0xD3D3D3, "silver" to 0xC0C0C0, "gray" to 0x808080,
    "grey" to 0x808080, "dimgray" to 0x696969, "navy" to 0x000080, "maroon" to 0x800000,
)

/** `0xRRGGBB` of a plain CSS colour (`#rgb`, `#rrggbb`, `rgb()`, a few names); `null` for anything else or a transparent colour. */
internal fun parseCssColor(input: String): Int? {
    val s = input.trim().lowercase()
    HEX.find(s)?.let { m ->
        val h = m.groupValues[1].let { if (it.length == 3) it.map { c -> "$c$c" }.joinToString("") else it }
        return h.toInt(16)
    }
    RGB.find(s)?.let { m ->
        val alpha = m.groupValues[4].let { if (it.isEmpty()) 1.0 else if (it.endsWith("%")) it.dropLast(1).toDouble() / 100 else it.toDouble() }
        if (alpha < 0.5) return null
        val (r, g, b) = m.groupValues.slice(1..3).map { it.toInt().coerceAtMost(255) }
        return (r shl 16) or (g shl 8) or b
    }
    return NAMED[s]
}

/** Relative luminance 0..1 (WCAG). */
internal fun luminance(rgb: Int): Double {
    fun f(v: Int): Double {
        val c = v / 255.0
        return if (c <= 0.03928) c / 12.92 else ((c + 0.055) / 1.055).pow(2.4)
    }
    return 0.2126 * f(rgb shr 16 and 0xFF) + 0.7152 * f(rgb shr 8 and 0xFF) + 0.0722 * f(rgb and 0xFF)
}

/** The dark-theme version of [rgb]: same hue, lightness flipped and kept in a band that reads on the app (text 64-94 %, backgrounds 7-30 %). */
internal fun remapForDark(rgb: Int, text: Boolean): Int {
    val r = (rgb shr 16 and 0xFF) / 255.0
    val g = (rgb shr 8 and 0xFF) / 255.0
    val b = (rgb and 0xFF) / 255.0
    val mx = max(r, max(g, b))
    val mn = min(r, min(g, b))
    val l = (mx + mn) / 2
    val d = mx - mn
    var h = 0.0
    var s = 0.0
    if (d != 0.0) {
        s = if (l > 0.5) d / (2 - mx - mn) else d / (mx + mn)
        h = 60 * when (mx) {
            r -> (g - b) / d + (if (g < b) 6 else 0)
            g -> (b - r) / d + 2
            else -> (r - g) / d + 4
        }
    }
    val (lo, hi, sat) = if (text) Triple(0.64, 0.94, 0.9) else Triple(0.07, 0.3, 0.75)
    val nl = (1 - l).coerceIn(lo, hi)
    val ns = s * sat
    val a = ns * min(nl, 1 - nl)
    fun f(n: Int): Int {
        val k = (n + h / 30) % 12
        return ((nl - a * max(-1.0, min(min(k - 3, 9 - k), 1.0))) * 255).roundToInt().coerceIn(0, 255)
    }
    return (f(0) shl 16) or (f(8) shl 8) or f(4)
}

private fun hex(rgb: Int) = "#%06x".format(rgb)

/** A light background in a dark message: paper-white blends into the app, other light fills are darkened. */
private fun darkBackground(value: String): String? {
    val c = parseCssColor(value) ?: return null
    val lum = luminance(c)
    return when {
        lum > PAPER_ABOVE -> "transparent"
        lum > LIGHT_BG_ABOVE -> hex(remapForDark(c, text = false))
        else -> null
    }
}

private fun lightText(value: String): String? {
    val c = parseCssColor(value) ?: return null
    return if (luminance(c) < DARK_TEXT_BELOW) hex(remapForDark(c, text = true)) else null
}

private fun fillDeclarations(style: String): String = style.split(';').joinToString(";") { decl ->
    val i = decl.indexOf(':')
    if (i < 0) return@joinToString decl
    val prop = decl.substring(0, i).trim().lowercase()
    val important = Regex("""\s*!important\s*$""", RegexOption.IGNORE_CASE).containsMatchIn(decl)
    val value = decl.substring(i + 1).replace(Regex("""\s*!important\s*$""", RegexOption.IGNORE_CASE), "").trim()
    val out = when (prop) {
        "color" -> lightText(value)
        "background", "background-color" -> if (value.contains("(") && !value.startsWith("rgb")) null else darkBackground(value)
        else -> null
    } ?: return@joinToString decl
    "${decl.substring(0, i)}:$out${if (important) " !important" else ""}"
}

/** Rewrites the dark text and light backgrounds a message set inline, for a message that has a dark theme of its own. */
fun fillDarkGaps(html: String): String {
    fun quoted(raw: String, f: (String) -> String): String {
        val q = raw.first()
        return q + f(raw.substring(1, raw.length - 1)) + q
    }
    return html
        .replace(STYLE) { m -> m.groupValues[1] + quoted(m.groupValues[2], ::fillDeclarations) }
        .replace(BGCOLOR) { m -> m.groupValues[1] + quoted(m.groupValues[2]) { v -> darkBackground(v) ?: v } }
        .replace(FONT_COLOR) { m -> m.groupValues[1] + quoted(m.groupValues[2]) { v -> lightText(v) ?: v } }
}


private fun paperBackground(value: String): String? {
    val c = parseCssColor(value) ?: return null
    return if (luminance(c) > PAPER_ABOVE) "transparent" else null
}

private fun paperDeclarations(style: String): String = style.split(';').joinToString(";") { decl ->
    val i = decl.indexOf(':')
    if (i < 0) return@joinToString decl
    val prop = decl.substring(0, i).trim().lowercase()
    if (prop != "background" && prop != "background-color") return@joinToString decl
    val value = decl.substring(i + 1).replace(Regex("""\s*!important\s*$""", RegexOption.IGNORE_CASE), "").trim()
    if (value.contains("url(") || value.contains("gradient(")) return@joinToString decl
    val out = paperBackground(value) ?: return@joinToString decl
    "${decl.substring(0, i)}:$out"
}

/** Drops white and near-white backgrounds, which only make a page look like paper: the message sits on the app's surface. */
fun stripPaper(html: String): String {
    fun quoted(raw: String, f: (String) -> String): String {
        val q = raw.first()
        return q + f(raw.substring(1, raw.length - 1)) + q
    }
    return html
        .replace(STYLE) { m -> m.groupValues[1] + quoted(m.groupValues[2], ::paperDeclarations) }
        .replace(BGCOLOR) { m -> m.groupValues[1] + quoted(m.groupValues[2]) { v -> paperBackground(v) ?: v } }
}
