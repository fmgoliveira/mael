package app.mael.ui.inbox

import app.mael.ui.theme.MaelRadius
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import app.mael.ui.components.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import app.mael.ui.components.MaelIcons
import app.mael.ui.theme.MaelColors
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlin.math.roundToInt

/** Spring the row settles with (design system Motion: stiffness 500, damping 0.85). */
private val SettleSpring = spring<Float>(dampingRatio = 0.85f, stiffness = 500f, visibilityThreshold = Spring.DefaultDisplacementThreshold)

/** Actions after which the row leaves the list, so it slides out instead of springing back. */
private val Leaves = setOf(SwipeAction.Done, SwipeAction.Delete)

/**
 * Design system `SwipeActions`: the row follows the finger 1:1; the action panel colour saturates
 * past the threshold with a haptic tick; release settles with a spring. Every slot is also an
 * accessibility action, so the actions do not depend on the gesture.
 */
@Composable
fun SwipeableRow(
    config: SwipeConfig,
    enabled: Boolean,
    onAction: (SwipeAction) -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val offset = remember { Animatable(0f) }
    var width by remember { mutableFloatStateOf(0f) }
    var slot by remember { mutableStateOf(SwipeSlot.None) }
    val haptics = LocalHapticFeedback.current
    val density = androidx.compose.ui.platform.LocalDensity.current.density
    val colors = MaelTheme.colors

    // While the finger is down the row follows [drag], updated synchronously; the Animatable only runs
    // the settle and leave animations after release. Nothing is launched per drag step, so no late snap
    // can lose part of a fast swipe or cancel the animation that fires the action.
    var drag by remember { mutableFloatStateOf(0f) }
    var dragging by remember { mutableStateOf(false) }
    val dragState = rememberDraggableState { delta ->
        drag += delta
        val now = slotAt(drag, width, density)
        if (now != slot) {
            if (now != SwipeSlot.None) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
            slot = now
        }
    }
    val position = if (dragging) drag else offset.value

    val action = config.actionFor(slot)
    val rightSide = position > 0
    val idleAction = config.actionFor(if (rightSide) SwipeSlot.RightShort else SwipeSlot.LeftShort)
    val shown = if (action != SwipeAction.None) action else idleAction
    val (soft, solid) = shown.colors(colors)
    val panel by animateColorAsState(
        if (action != SwipeAction.None) soft else colors.bgInset,
        tween(MaelDuration.durFast, easing = MaelEasing.easeOut),
        label = "swipe panel",
    )
    val tint by animateColorAsState(
        if (action != SwipeAction.None) solid else colors.inkSubtle,
        tween(MaelDuration.durFast, easing = MaelEasing.easeOut),
        label = "swipe icon",
    )

    val a11y = listOf(
        SwipeSlot.RightShort, SwipeSlot.RightLong, SwipeSlot.LeftShort, SwipeSlot.LeftLong,
    ).map(config::actionFor).filter { it != SwipeAction.None }.distinct().map { a ->
        CustomAccessibilityAction(a.label) { onAction(a); true }
    }

    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Box(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .onSizeChanged { width = it.width.toFloat() }
            .semantics { if (enabled) customActions = a11y },
    ) {
        if (position != 0f) {
            Row(
                Modifier.matchParentSize().background(panel).padding(horizontal = MaelSpacing.space6),
                horizontalArrangement = if (rightSide) Arrangement.Start else Arrangement.End,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                shown.icon()?.let { Icon(it, tint = tint) }
                if (action != SwipeAction.None) {
                    Text(action.label, style = MaelTheme.type.label, color = tint, modifier = Modifier.padding(horizontal = MaelSpacing.space2))
                }
            }
        }
        Box(
            Modifier
                .offset { IntOffset((if (dragging) drag else offset.value).roundToInt(), 0) }
                // The rows sit on the canvas; a moving row gets a solid card so the action panel shows only beside it.
                .background(if (position != 0f) colors.bg else Color.Transparent, shape)
                .testTag("swipe-row")
                .draggable(
                    state = dragState,
                    orientation = Orientation.Horizontal,
                    enabled = enabled,
                    onDragStarted = {
                        offset.snapTo(offset.value)
                        drag = offset.value
                        dragging = true
                    },
                    onDragStopped = {
                        val released = drag
                        val chosen = config.actionFor(slotAt(released, width, density))
                        slot = SwipeSlot.None
                        offset.snapTo(released)
                        dragging = false
                        drag = 0f
                        if (chosen == SwipeAction.None) {
                            offset.animateTo(0f, SettleSpring)
                        } else if (chosen in Leaves) {
                            val target = if (released > 0) width else -width
                            offset.animateTo(target, tween(MaelDuration.durFast, easing = MaelEasing.easeIn))
                            onAction(chosen)
                            offset.snapTo(0f)
                        } else {
                            onAction(chosen)
                            offset.animateTo(0f, SettleSpring)
                        }
                    },
                ),
        ) { content() }
    }
}

private fun SwipeAction.colors(c: MaelColors): Pair<Color, Color> = when (this) {
    SwipeAction.Done -> c.doneSoft to c.done
    SwipeAction.Snooze -> c.snoozeSoft to c.snooze
    SwipeAction.Delete -> c.dangerSoft to c.danger
    SwipeAction.Pin, SwipeAction.MarkRead, SwipeAction.Move, SwipeAction.Label -> c.accentSoft to c.accentInk
    SwipeAction.None -> c.bgInset to c.inkSubtle
}

private fun SwipeAction.icon(): ImageVector? = when (this) {
    SwipeAction.Done -> MaelIcons.Check
    SwipeAction.Pin -> MaelIcons.Pin
    SwipeAction.Snooze -> MaelIcons.Clock
    SwipeAction.Delete -> MaelIcons.Trash
    SwipeAction.MarkRead -> MaelIcons.MailOpen
    SwipeAction.Move -> MaelIcons.Folder
    SwipeAction.Label -> MaelIcons.Tag
    SwipeAction.None -> null
}
