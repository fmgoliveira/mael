package app.mael.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.mael.ui.theme.MaelTheme

/** The brand gold of the mark's dot (web base.css `--brand-gold`; not a design token). */
private val GoldLight = Color(0xFFF0A800)
private val GoldDark = Color(0xFFFFD36B)

/**
 * The Mael lockup (web `Brand.svelte`): three rounded bars of rising height are the "m", "ael" follows in
 * Bricolage Grotesque (as a path), and the gold dot is the unread marker. [mark] draws the bars and dot only.
 */
@Composable
fun Brand(modifier: Modifier = Modifier, height: Dp = 24.dp, mark: Boolean = false, color: Color = MaelTheme.colors.ink) {
    val gold = if (MaelTheme.colors.isDark) GoldDark else GoldLight
    val text = remember { PathParser().parsePathString(MaelLogo.TEXT_PATH).toPath() }
    // The mark alone spans x -1..42 of the lockup's view box.
    val vbWidth = if (mark) MARK_WIDTH else MaelLogo.VIEWBOX_WIDTH
    Canvas(modifier.semantics { contentDescription = "Mael" }.height(height).width(height * (vbWidth / MaelLogo.VIEWBOX_HEIGHT))) {
        val k = size.height / MaelLogo.VIEWBOX_HEIGHT
        scale(k, k, pivot = Offset.Zero) {
            translate(-MaelLogo.VIEWBOX_X, -MaelLogo.VIEWBOX_Y) {
                val r = CornerRadius(3.25f, 3.25f)
                drawRoundRect(color.copy(alpha = color.alpha * 0.6f), Offset(0f, 0f), Size(6.5f, 30f), r)
                drawRoundRect(color.copy(alpha = color.alpha * 0.8f), Offset(12f, 0f), Size(6.5f, 26f), r)
                drawRoundRect(color, Offset(24f, 0f), Size(6.5f, 34f), r)
                drawCircle(gold, 4.2f, Offset(37.6f, -1.5f))
                if (!mark) drawPath(text, color)
            }
        }
    }
}

private const val MARK_WIDTH = 44f
