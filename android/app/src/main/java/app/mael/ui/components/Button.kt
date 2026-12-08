package app.mael.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import app.mael.ui.theme.MaelColors
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Minimum touch target on Android. */
val TouchTarget = 44.dp

/** Web `Button` variants. */
enum class ButtonVariant { Primary, Default, Ghost, Danger }

/** Web `Button` sizes: `md` (32px control, 44dp touch) and `sm` (26px). */
enum class ButtonSize { Md, Sm }

private fun MaelColors.fill(variant: ButtonVariant, pressed: Boolean): Color = when (variant) {
    ButtonVariant.Primary -> accent
    ButtonVariant.Default -> if (pressed) line else bgHover
    ButtonVariant.Ghost -> if (pressed) bgHover else Color.Transparent
    ButtonVariant.Danger -> if (pressed) dangerSoft else Color.Transparent
}

private fun MaelColors.content(variant: ButtonVariant, pressed: Boolean): Color = when (variant) {
    ButtonVariant.Primary -> onAccent
    ButtonVariant.Default -> ink
    ButtonVariant.Ghost -> if (pressed) ink else inkMuted
    ButtonVariant.Danger -> danger
}

/** `scale(0.97)` while pressed (`dur-instant`, `ease-out`), off with reduced motion. */
@Composable
internal fun pressScale(pressed: Boolean): Float {
    val reduced = MaelTheme.reducedMotion
    val scale by animateFloatAsState(
        if (pressed && !reduced) 0.97f else 1f,
        tween(MaelDuration.durInstant, easing = MaelEasing.easeOut),
        label = "press",
    )
    return scale
}

/**
 * The design-system button (web `Button.svelte`): primary (`accent` fill with a soft accent glow, one per
 * view), default (`bg-hover`), ghost and danger. Label 13/18 500. The touch area is at least 44dp even
 * when the drawn button is smaller.
 */
@Composable
fun Button(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    variant: ButtonVariant = ButtonVariant.Default,
    size: ButtonSize = ButtonSize.Md,
    enabled: Boolean = true,
    shape: Shape = RoundedCornerShape(if (size == ButtonSize.Sm) MaelRadius.radiusSm else MaelRadius.radiusMd),
    height: androidx.compose.ui.unit.Dp = if (size == ButtonSize.Sm) 32.dp else 40.dp,
    onLongClick: (() -> Unit)? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val colors = MaelTheme.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale = pressScale(pressed)
    val glow = if (variant == ButtonVariant.Primary && enabled) {
        Modifier.dropShadow(shape, Shadow(radius = 14.dp, color = colors.accent.copy(alpha = 0.28f), offset = DpOffset(0.dp, 4.dp)))
    } else {
        Modifier
    }
    Box(
        modifier
            // 44dp both ways: a short label ("Cc", "Add") still gets a full touch target.
            .defaultMinSize(minWidth = TouchTarget, minHeight = TouchTarget)
            .combinedClickable(
                interactionSource = source,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onLongClick = onLongClick,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
        // A width given to the button (fillMaxWidth) reaches the visible pill; the 44dp touch height does not.
        propagateMinConstraints = true,
    ) {
        Row(
            Modifier
                .layout { measurable, constraints ->
                    val placeable = measurable.measure(constraints.copy(minHeight = 0))
                    layout(placeable.width, placeable.height) { placeable.place(0, 0) }
                }
                .graphicsLayer { scaleX = scale; scaleY = scale }
                .alpha(if (enabled) 1f else 0.5f)
                .then(glow)
                .clip(shape)
                .background(colors.fill(variant, pressed), shape)
                .height(height)
                .padding(horizontal = if (size == ButtonSize.Sm) MaelSpacing.space2 else MaelSpacing.space4),
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CompositionLocalProvider(LocalContentColor provides colors.content(variant, pressed)) {
                content()
            }
        }
    }
}

/** A button with a text label and an optional leading icon. */
@Composable
fun Button(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    variant: ButtonVariant = ButtonVariant.Default,
    size: ButtonSize = ButtonSize.Md,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    loading: Boolean = false,
) {
    Button(onClick = onClick, modifier = modifier, variant = variant, size = size, enabled = enabled && !loading) {
        if (loading) {
            Spinner(Modifier.size(16.dp), color = LocalContentColor.current)
        } else if (icon != null) {
            Icon(icon, size = 18.dp)
        }
        Text(text, style = MaelTheme.type.label, color = LocalContentColor.current)
    }
}

/**
 * Icon-only button (web `Button icon`): a ghost square that is `ink-subtle` at rest, `ink` pressed and
 * `accent-ink` when [active]. [label] is its accessible name and its tooltip (long press).
 */
@Composable
fun IconButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    enabled: Boolean = true,
    tint: Color? = null,
    round: Boolean = false,
    iconSize: androidx.compose.ui.unit.Dp = 20.dp,
) {
    val colors = MaelTheme.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale = pressScale(pressed)
    val tip = rememberTooltipState()
    val shape = if (round) CircleShape else RoundedCornerShape(MaelRadius.radiusMd)
    Box(
        modifier
            .size(TouchTarget)
            .semantics { contentDescription = label }
            .combinedClickable(
                interactionSource = source,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onLongClick = { tip.show() },
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .graphicsLayer { scaleX = scale; scaleY = scale }
                .size(36.dp)
                .clip(shape)
                .background(if (pressed) colors.hoverFill else Color.Transparent, shape)
                .alpha(if (enabled) 1f else 0.5f),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                icon,
                size = iconSize,
                tint = tint ?: when {
                    active -> colors.accentInk
                    pressed -> colors.ink
                    else -> colors.inkSubtle
                },
            )
        }
        Tooltip(tip, label)
    }
}
