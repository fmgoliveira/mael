package app.mael.ui.composer

import app.mael.data.proto.DraftAttachment
import app.mael.data.reader.escapeHtml
import java.text.DateFormat
import java.util.Date
import java.util.Locale

// Large attachments sent as download links (#120). Port of web/src/lib/compose/links.ts: the server
// hosts the file and the message carries a block of ordinary paragraphs with the name, size,
// address and expiry (the editor keeps them as they are; the plain-text part shows the full address).

/** One file that went out as a link, for this composing session. */
data class LinkedFile(val id: String, val filename: String, val size: Long, val url: String, val expiresAt: Long)

/** Expiry choices, in days; the server accepts exactly these. */
val EXPIRY_DAYS = listOf(1, 7, 14, 30)
val THRESHOLD_CHOICES_MB = listOf(5, 10, 20, 25, 50)

/** The most one ordinary upload can be; bigger files can only travel as a link. */
const val MAX_ATTACHMENT_BYTES = 30L * 1024 * 1024

fun expiryLabel(days: Int) = if (days == 1) "1 day" else "$days days"

fun bytesText(n: Long): String = when {
    n < 1024 * 1024 -> "${maxOf(1L, Math.round(n / 1024.0))} KB"
    n < 1024L * 1024 * 1024 -> String.format(Locale.ROOT, "%.1f MB", n / 1024.0 / 1024.0)
    else -> String.format(Locale.ROOT, "%.1f GB", n / 1024.0 / 1024.0 / 1024.0)
}

/** The body block for these links, built for a reader in [locale]. */
fun linksBlock(items: List<LinkedFile>, locale: Locale = Locale.getDefault()): String {
    if (items.isEmpty()) return ""
    val fmt = DateFormat.getDateInstance(DateFormat.LONG, locale)
    val rows = items.joinToString("") { f ->
        "<p><strong>${escapeHtml(f.filename)}</strong> (${bytesText(f.size)}, link works until ${escapeHtml(fmt.format(Date(f.expiresAt)))})" +
            "<br><a href=\"${escapeHtml(f.url)}\">${escapeHtml(f.url)}</a></p>"
    }
    return "<p>${if (items.size == 1) "Download link:" else "Download links:"}</p>$rows"
}

/** Attachments that are not inline pictures, and how much they add up to. */
fun attachedBytes(files: List<DraftAttachment>): Long = files.filter { it.contentId == null }.sumOf { it.size }
