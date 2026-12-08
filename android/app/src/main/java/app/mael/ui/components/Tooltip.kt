package app.mael.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.EnterTransition
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.delay

/** Whether a tooltip is showing; [show] opens it for a moment (long press on touch). */
@Stable
class TooltipState {
    internal var shown by mutableIntStateOf(0)
        private set

    fun show() {
        shown++
    }
}

@Composable
fun rememberTooltipState(): TooltipState = remember { TooltipState() }

/** Above the anchor, centred, kept inside the window; below it when there is no room above. */
private class AboveAnchor(private val gap: Int, private val margin: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val x = (anchorBounds.center.x - popupContentSize.width / 2)
            .coerceIn(margin, maxOf(margin, windowSize.width - popupContentSize.width - margin))
        val above = anchorBounds.top - gap - popupContentSize.height
        val y = if (above >= margin) above else anchorBounds.bottom + gap
        return IntOffset(x, y)
    }
}

/**
 * The web's tooltip bubble (Tooltips.svelte) for touch: a `bg-raised` pill with a `line-strong` ring and
 * `shadow-pop`, 12/16 medium text, springing out of the anchor on long press (with a haptic tick) and
 * leaving after a moment. Place it inside the anchor's Box.
 */
@Composable
fun Tooltip(state: TooltipState, text: String) {
    val visible = remember { MutableTransitionState(false) }
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(state.shown) {
        if (state.shown == 0) return@LaunchedEffect
        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
        visible.targetState = true
        delay(TOOLTIP_MS)
        visible.targetState = false
    }
    if (!visible.currentState && !visible.targetState) return
    val density = LocalDensity.current
    val provider = remember(density) {
        // The bubble carries its own space3 margin (room for its shadow), which is also the gap to the anchor.
        AboveAnchor(gap = -with(density) { MaelSpacing.space1.roundToPx() }, margin = 0)
    }
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    Popup(popupPositionProvider = provider, properties = PopupProperties(focusable = false, clippingEnabled = false)) {
        AnimatedVisibility(
            visibleState = visible,
            // Web `tip-in`: from 70% x 55% scale and 6px lower, with the spring curve (`dur-base`).
            enter = fadeIn(tween(MaelDuration.durBase, easing = MaelEasing.easeOut)) +
                (if (reduced) EnterTransition.None else scaleIn(tween(MaelDuration.durBase, easing = MaelEasing.easeSpring), 0.6f, TransformOrigin(0.5f, 1f))),
            exit = fadeOut(tween(MaelDuration.durFast, easing = MaelEasing.easeIn)),
        ) {
            val shape = RoundedCornerShape(MaelRadius.radiusPill)
            Text(
                text,
                style = MaelTheme.type.caption.copy(fontWeight = FontWeight.Medium),
                color = colors.ink,
                maxLines = 1,
                modifier = Modifier
                    .padding(MaelSpacing.space3)
                    .widthIn(max = 280.dp)
                    .maelShadow(colors.shadowPop, shape)
                    .background(colors.bgRaised, shape)
                    .border(MaelSpacing.space1 / 4, colors.lineStrong, shape)
                    .padding(horizontal = MaelSpacing.space3, vertical = 5.dp),
            )
        }
    }
}

private const val TOOLTIP_MS = 1_500L
