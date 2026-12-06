package app.mael.ui.components

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/**
 * Line icons in the design-system style: 24 grid, 1.6 stroke, round caps and joins.
 * Hand-drawn stand-ins (no icon library is approved); tint them with `ink-subtle` / `ink` / `accent-ink`.
 */
object MaelIcons {
    val Back = icon("Back", "M19 12H5", "M11 6l-6 6 6 6")
    val Close = icon("Close", "M6 6l12 12", "M18 6L6 18")
    val Compose = icon("Compose", "M4 20h4L19 9l-4-4L4 16z", "M13.5 6.5l4 4")
    val Settings = icon(
        "Settings",
        "M4 7h10", "M18 7h2", "M16 5v4", "M4 17h4", "M12 17h8", "M10 15v4",
    )
    val Done = icon("Done", "M5 12.5l4.5 4.5L19 7.5")
    val Snooze = icon("Snooze", "M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16z", "M12 9v4l2.5 2", "M5 3L2.5 5.5", "M19 3l2.5 2.5")
    val Pin = icon("Pin", "M9 4h6l-1 5 3 3v2H7v-2l3-3z", "M12 14v6")
    val Delete = icon("Delete", "M4 7h16", "M10 11v6", "M14 11v6", "M6 7l1 13h10l1-13", "M9 7V4h6v3")
    val Reply = icon("Reply", "M10 8L5 12l5 4", "M5 12h9a5 5 0 0 1 5 5v1")
    val ReplyAll = icon("Reply all", "M9 8L4 12l5 4", "M13 8l-4 4 4 4", "M9 12h5a5 5 0 0 1 5 5v1")
    val Forward = icon("Forward", "M14 8l5 4-5 4", "M19 12h-9a5 5 0 0 0-5 5v1")
    val More = icon("More", "M6 12h.01", "M12 12h.01", "M18 12h.01")
    val Read = icon("Mark read", "M4 7l8 6 8-6", "M4 6h16v12H4z")
    val Unread = icon("Mark unread", "M4 6h16v12H4z", "M4 7l8 6 8-6", "M19 4.5a1.5 1.5 0 1 0 0 .01")
    val Attach = icon("Attach", "M20 11l-8 8a5 5 0 0 1-7-7l8-8a3.5 3.5 0 0 1 5 5l-8 8a2 2 0 0 1-3-3l7-7")
    val Send = icon("Send", "M4 12l16-8-6 16-3-7z", "M11 13l9-9")
    val Search = icon("Search", "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14z", "M16 16l4 4")
    val Image = icon("Image", "M4 5h16v14H4z", "M4 16l5-5 4 4 2-2 5 5", "M15 9.5a1 1 0 1 0 0-.01")
    val Bold = icon("Bold", "M7 5h6a3.5 3.5 0 0 1 0 7H7z", "M7 12h7a3.5 3.5 0 0 1 0 7H7z")
    val Italic = icon("Italic", "M10 5h8", "M6 19h8", "M14 5l-4 14")
    val Underline = icon("Underline", "M7 4v7a5 5 0 0 0 10 0V4", "M5 20h14")
    val ListBullet = icon("Bulleted list", "M9 6h11", "M9 12h11", "M9 18h11", "M4.5 6h.01", "M4.5 12h.01", "M4.5 18h.01")
    val ListNumber = icon("Numbered list", "M10 6h10", "M10 12h10", "M10 18h10", "M4 5l1.5-1v5", "M4 14.5a1.5 1.5 0 1 1 2.5 1L4 18h3")
    val Link = icon("Link", "M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1", "M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1")
    val Quote = icon("Quote", "M6 8h4v5H6z", "M10 13c0 3-2 4-4 4", "M14 8h4v5h-4z", "M18 13c0 3-2 4-4 4")
    val Signature = icon("Signature", "M3 17c3-6 5-9 6-8s-2 7 0 7 3-5 5-5 1 4 3 4 3-2 4-2", "M3 21h18")

    private fun icon(name: String, vararg paths: String): ImageVector {
        val builder = ImageVector.Builder(
            name = name,
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        )
        for (d in paths) {
            builder.addPath(
                pathData = PathParser().parsePathString(d).toNodes(),
                fill = null,
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 1.6f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        return builder.build()
    }
}
