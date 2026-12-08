package app.mael.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.unit.DpOffset
import app.mael.ui.theme.MaelColors
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelShadowLayer
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * The window: `bg-canvas` under two faint corner glows (web `body`: `glow-a` top left, `glow-b` bottom
 * right, each fading out at 65% of its radius). Panels float on top of it.
 */
fun Modifier.canvasBackground(colors: MaelColors): Modifier = drawBehind {
    drawRect(colors.bgCanvas)
    // The web's glows are 1000x720 and 940x700 CSS px ellipses; on a phone they cover the screen's long side.
    val ra = maxOf(size.width, size.height) * 0.95f
    drawRect(
        Brush.radialGradient(
            0f to colors.glowA,
            0.65f to colors.glowA.copy(alpha = 0f),
            center = Offset.Zero,
            radius = ra,
        ),
    )
    val rb = maxOf(size.width, size.height) * 0.9f
    drawRect(
        Brush.radialGradient(
            0f to colors.glowB,
            0.65f to colors.glowB.copy(alpha = 0f),
            center = Offset(size.width, size.height),
            radius = rb,
        ),
    )
}

/** A token shadow (`shadow-sm`, `shadow-pop`, `shadow-window`): every layer, like CSS `box-shadow`. */
fun Modifier.maelShadow(layers: List<MaelShadowLayer>, shape: Shape): Modifier =
    layers.asReversed().fold(this) { m, l ->
        m.dropShadow(shape, Shadow(radius = l.blur, spread = l.spread, color = l.color, offset = DpOffset(l.x, l.y)))
    }

/**
 * The floating main panel (web `main`): `bg-panel` (see-through), `radius-lg`, a 1px `line` ring and
 * `shadow-sm`. On phones it fills the screen below the app bar, so its corners only show at the top.
 */
fun Modifier.panel(colors: MaelColors, shape: Shape = RoundedCornerShape(MaelRadius.radiusLg)): Modifier =
    this
        .maelShadow(colors.shadowSm, shape)
        .clip(shape)
        .background(colors.bgPanel, shape)
        .border(MaelSpacing.space1 / 4, colors.line, shape)

/** A raised surface for menus, popovers and sheets: `bg-raised`, `shadow-pop`. */
fun Modifier.popSurface(colors: MaelColors, shape: Shape = RoundedCornerShape(MaelRadius.radiusLg)): Modifier =
    this
        .maelShadow(colors.shadowPop, shape)
        .clip(shape)
        .background(colors.bgRaised, shape)

/** Soft card (web `.s-card`, message cards): `ink` at 3.5% with a hairline `line` ring. */
fun Modifier.softCard(colors: MaelColors, shape: Shape = RoundedCornerShape(MaelRadius.radiusLg)): Modifier =
    this
        .clip(shape)
        .background(colors.softFill, shape)
        .border(MaelSpacing.space1 / 4, colors.line, shape)

/** The app's window: canvas gradient behind [content]. */
@Composable
fun Canvas(modifier: Modifier = Modifier, content: @Composable BoxScope.() -> Unit) {
    Box(modifier.canvasBackground(MaelTheme.colors), content = content)
}

/** A see-through panel holding a screen's content (web `main`). */
@Composable
fun Panel(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(MaelRadius.radiusLg),
    content: @Composable BoxScope.() -> Unit,
) {
    Box(modifier.panel(MaelTheme.colors, shape), content = content)
}

/** Hairline divider (`line`). */
@Composable
fun Hairline(modifier: Modifier = Modifier, color: Color = MaelTheme.colors.line) {
    Box(modifier.drawBehind { drawRect(color) })
}
