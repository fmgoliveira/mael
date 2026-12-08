package app.mael.ui.components

import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlin.math.roundToInt

/** Below the anchor, left-aligned with it (above when [up] or when there is no room below). */
private class Anchored(private val gap: Int, private val up: Boolean) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val x = anchorBounds.left.coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width))
        val below = anchorBounds.bottom + gap
        val above = anchorBounds.top - gap - popupContentSize.height
        val y = if ((up && above >= 0) || below + popupContentSize.height > windowSize.height) maxOf(0, above) else below
        return IntOffset(x, y)
    }
}

/**
 * A popover menu anchored to its parent (web `.pop`): `bg-raised`, `radius-lg`, `shadow-pop`, fades and
 * scales in from the trigger (`dur-fast`). Put it inside the trigger's Box.
 */
@Composable
fun Popover(expanded: Boolean, onDismiss: () -> Unit, up: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val state = remember { MutableTransitionState(false) }
    state.targetState = expanded
    if (!state.currentState && !state.targetState) return
    val density = LocalDensity.current
    val provider = remember(density, up) { Anchored(with(density) { MaelSpacing.space1.roundToPx() }, up) }
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    Popup(popupPositionProvider = provider, onDismissRequest = onDismiss, properties = PopupProperties(focusable = true)) {
        AnimatedVisibility(
            visibleState = state,
            enter = fadeIn(tween(MaelDuration.durFast, easing = MaelEasing.easeOut)) +
                (if (reduced) EnterTransition.None else scaleIn(tween(MaelDuration.durFast, easing = MaelEasing.easeOut), 0.96f, TransformOrigin(0f, if (up) 1f else 0f))),
            exit = fadeOut(tween(MaelDuration.durFast, easing = MaelEasing.easeIn)) +
                (if (reduced) ExitTransition.None else scaleOut(tween(MaelDuration.durFast, easing = MaelEasing.easeIn), 0.96f, TransformOrigin(0f, if (up) 1f else 0f))),
        ) {
            Column(
                Modifier
                    .padding(MaelSpacing.space2)
                    .widthIn(min = 180.dp, max = 320.dp)
                    .heightIn(max = 360.dp)
                    .popSurface(colors)
                    .verticalScroll(rememberScrollState())
                    .padding(MaelSpacing.space1),
                content = content,
            )
        }
    }
}

/**
 * A themed replacement for a select (web `Dropdown.svelte`): a button showing the current choice and a
 * chevron that opens a listbox. [flat] drops the outline so it sits in a form row like text.
 */
@Composable
fun <T> Dropdown(
    value: T,
    options: List<Pair<T, String>>,
    label: String,
    onChange: (T) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    flat: Boolean = false,
    up: Boolean = false,
) {
    var open by remember { mutableStateOf(false) }
    val colors = MaelTheme.colors
    val current = options.firstOrNull { it.first == value }?.second ?: placeholder
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Box(modifier) {
        Row(
            Modifier
                .semantics { contentDescription = "$label: $current" }
                .defaultMinSize(minHeight = TouchTarget)
                .clickable(role = Role.DropdownList, interactionSource = null, indication = null) { open = !open },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                (if (flat) Modifier else Modifier.background(if (open) colors.hoverFill else androidx.compose.ui.graphics.Color.Transparent, shape).border(1.dp, colors.line, shape))
                    .defaultMinSize(minHeight = 36.dp)
                    .padding(horizontal = if (flat) 0.dp else MaelSpacing.space3),
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(current, style = MaelTheme.type.label, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Icon(MaelIcons.ChevronDown, size = 14.dp, tint = colors.inkSubtle)
            }
        }
        Popover(open, onDismiss = { open = false }, up = up) {
            for ((v, text) in options) {
                MenuItem(text, onClick = { open = false; onChange(v) }, selected = v == value)
            }
        }
    }
}

/** A full-window layer with our own scrim and no system dim, for sheets and dialogs. */
@Composable
private fun Layer(onDismiss: () -> Unit, content: @Composable () -> Unit) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        LaunchedEffect(window) {
            window?.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
            window?.setWindowAnimations(0)
        }
        content()
    }
}

/**
 * Bottom sheet (no Material sheet): the `scrim` fades in, a `bg-raised` panel with `radius-lg` top
 * corners and `shadow-window` rises from the bottom (`dur-slow`, `ease-out`); drag it down or tap the
 * scrim to close. Keep [visible] true until [onDismiss] is called.
 */
@Composable
fun Sheet(visible: Boolean, onDismiss: () -> Unit, title: String? = null, content: @Composable ColumnScope.() -> Unit) {
    val state = remember { MutableTransitionState(false) }
    state.targetState = visible
    if (!state.currentState && !state.targetState) return
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    var drag by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(visible) { if (visible) drag = 0f }
    Layer(onDismiss) {
        BackHandler(onBack = onDismiss)
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            AnimatedVisibility(
                visibleState = state,
                enter = fadeIn(tween(MaelDuration.durBase, easing = MaelEasing.easeOut)),
                exit = fadeOut(tween(MaelDuration.durBase, easing = MaelEasing.easeIn)),
            ) {
                Box(
                    Modifier.fillMaxSize().background(colors.scrim)
                        .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onDismiss),
                )
            }
            AnimatedVisibility(
                visibleState = state,
                enter = if (reduced) fadeIn(tween(100)) else slideInVertically(tween(MaelDuration.durSlow, easing = MaelEasing.easeOut)) { it },
                exit = if (reduced) fadeOut(tween(100)) else slideOutVertically(tween(MaelDuration.durBase, easing = MaelEasing.easeIn)) { it },
            ) {
                val shape = RoundedCornerShape(topStart = MaelRadius.radiusLg, topEnd = MaelRadius.radiusLg)
                val threshold = with(LocalDensity.current) { 96.dp.toPx() }
                Column(
                    Modifier
                        .offset { IntOffset(0, drag.roundToInt()) }
                        .fillMaxWidth()
                        .widthIn(max = 640.dp)
                        .semantics { if (title != null) paneTitle = title }
                        .maelShadow(colors.shadowWindow, shape)
                        .background(colors.bgRaised, shape)
                        .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { }
                        .draggable(
                            rememberDraggableState { d -> drag = (drag + d).coerceAtLeast(0f) },
                            Orientation.Vertical,
                            onDragStopped = { if (drag > threshold) onDismiss() else drag = 0f },
                        )
                        .windowInsetsPadding(WindowInsets.navigationBars)
                        .imePadding()
                        .padding(bottom = MaelSpacing.space4),
                ) {
                    // Grab handle.
                    Box(Modifier.fillMaxWidth().padding(vertical = MaelSpacing.space2), contentAlignment = Alignment.Center) {
                        Box(Modifier.size(width = 36.dp, height = 4.dp).background(colors.lineStrong, RoundedCornerShape(MaelRadius.radiusPill)))
                    }
                    if (title != null) {
                        Text(
                            title,
                            style = MaelTheme.type.heading,
                            color = colors.ink,
                            modifier = Modifier.padding(start = MaelSpacing.space5, end = MaelSpacing.space5, bottom = MaelSpacing.space2),
                        )
                    }
                    Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = MaelSpacing.space2), content = content)
                }
            }
        }
    }
}

/**
 * Dialog (no system dialog): the `scrim`, then a `bg-raised` card (`radius-lg`, `shadow-window`) that pops
 * in (web `m-pop`: from 96% and transparent, `dur-base`). [actions] sit at the bottom right.
 */
@Composable
fun Dialog(
    visible: Boolean,
    onDismiss: () -> Unit,
    title: String,
    actions: @Composable () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    val state = remember { MutableTransitionState(false) }
    state.targetState = visible
    if (!state.currentState && !state.targetState) return
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    Layer(onDismiss) {
        BackHandler(onBack = onDismiss)
        BoxWithConstraints(Modifier.fillMaxSize().imePadding(), contentAlignment = Alignment.Center) {
            val bodyMax = maxHeight * 0.6f
            AnimatedVisibility(
                visibleState = state,
                enter = fadeIn(tween(MaelDuration.durBase, easing = MaelEasing.easeOut)),
                exit = fadeOut(tween(MaelDuration.durFast, easing = MaelEasing.easeIn)),
            ) {
                Box(
                    Modifier.fillMaxSize().background(colors.scrim)
                        .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onDismiss),
                )
            }
            AnimatedVisibility(
                visibleState = state,
                enter = fadeIn(tween(MaelDuration.durBase, easing = MaelEasing.easeOut)) +
                    (if (reduced) EnterTransition.None else scaleIn(tween(MaelDuration.durBase, easing = MaelEasing.easeOut), 0.96f)),
                exit = fadeOut(tween(MaelDuration.durFast, easing = MaelEasing.easeIn)) +
                    (if (reduced) ExitTransition.None else scaleOut(tween(MaelDuration.durFast, easing = MaelEasing.easeIn), 0.96f)),
            ) {
                val shape = RoundedCornerShape(MaelRadius.radiusLg)
                Column(
                    Modifier
                        .padding(MaelSpacing.space5)
                        .widthIn(max = 440.dp)
                        .fillMaxWidth()
                        .semantics { paneTitle = title }
                        .maelShadow(colors.shadowWindow, shape)
                        .background(colors.bgRaised, shape)
                        .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { }
                        .padding(MaelSpacing.space5),
                    verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
                ) {
                    Text(title, style = MaelTheme.type.heading, color = colors.ink)
                    Column(Modifier.heightIn(max = bodyMax).verticalScroll(rememberScrollState()), content = content)
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2, Alignment.End)) {
                        actions()
                    }
                }
            }
        }
    }
}

/** A notice bar (web `.m-banner`): `accent-soft` with `ink` text, an accent icon and small buttons. */
@Composable
fun Banner(
    text: String,
    modifier: Modifier = Modifier,
    icon: androidx.compose.ui.graphics.vector.ImageVector? = null,
    tone: BannerTone = BannerTone.Accent,
    actions: (@Composable () -> Unit)? = null,
) {
    val colors = MaelTheme.colors
    val (fill, ink) = when (tone) {
        BannerTone.Accent -> colors.accentSoft to colors.accentInk
        BannerTone.Danger -> colors.dangerSoft to colors.danger
        BannerTone.Snooze -> colors.snoozeSoft to colors.snooze
    }
    Column(
        modifier.fillMaxWidth().background(fill, RoundedCornerShape(MaelRadius.radiusSm)).padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
        verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) Icon(icon, size = 16.dp, tint = ink)
            Text(text, style = MaelTheme.type.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Normal), color = colors.ink, modifier = Modifier.weight(1f))
        }
        if (actions != null) {
            Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) { actions() }
        }
    }
}

enum class BannerTone { Accent, Danger, Snooze }
