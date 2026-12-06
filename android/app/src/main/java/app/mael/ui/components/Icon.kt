package app.mael.ui.components

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * A [MaelIcons] glyph (web `Icon.svelte`), tinted with the current content colour by default.
 * Decorative unless [label] is given.
 */
@Composable
fun Icon(
    icon: ImageVector,
    modifier: Modifier = Modifier,
    size: Dp = MaelSpacing.space5,
    tint: Color = LocalContentColor.current,
    label: String? = null,
) {
    val a11y = if (label != null) Modifier.semantics { contentDescription = label } else Modifier.clearAndSetSemantics {}
    androidx.compose.material3.Icon(icon, contentDescription = null, modifier = modifier.size(size).then(a11y), tint = tint)
}

/** A small indeterminate ring (busy buttons, loading lists). Still with reduced motion. */
@Composable
fun Spinner(modifier: Modifier = Modifier, color: Color = MaelTheme.colors.inkSubtle) {
    val reduced = MaelTheme.reducedMotion
    val turn by rememberInfiniteTransition(label = "spin").animateFloat(
        0f,
        360f,
        infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart),
        label = "spin",
    )
    Canvas(modifier.size(MaelSpacing.space5)) {
        val w = 2.dp.toPx()
        drawArc(color.copy(alpha = 0.25f), 0f, 360f, false, style = Stroke(w))
        drawArc(color, if (reduced) 0f else turn, 90f, false, style = Stroke(w, cap = StrokeCap.Round))
    }
}
