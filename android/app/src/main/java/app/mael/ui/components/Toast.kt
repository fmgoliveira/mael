package app.mael.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.SnackbarData
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * Toasts at the bottom (web `Toast.svelte`): [state] queues them, each one is drawn by [Toast]. Only the
 * queue comes from Material; nothing of its look does.
 */
@Composable
fun ToastHost(state: SnackbarHostState, modifier: Modifier = Modifier) {
    SnackbarHost(state, modifier.navigationBarsPadding().padding(MaelSpacing.space4)) { Toast(it) }
}

/** One toast: `ink` fill with `bg` text, `radius-md`, `shadow-pop`; rises in; an action drains a thin bar. */
@Composable
fun Toast(data: SnackbarData) {
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    val rise = remember { Animatable(if (reduced) 1f else 0f) }
    LaunchedEffect(Unit) { rise.animateTo(1f, tween(MaelDuration.durBase, easing = MaelEasing.easeOut)) }
    val action = data.visuals.actionLabel
    val drain = remember { Animatable(1f) }
    LaunchedEffect(action) {
        if (action != null && !reduced) {
            val ms = if (data.visuals.duration == SnackbarDuration.Long) 10_000 else 4_000
            drain.animateTo(0f, tween(ms, easing = LinearEasing))
        }
    }
    Box(
        Modifier
            .widthIn(max = 560.dp)
            .fillMaxWidth()
            .graphicsLayer {
                alpha = rise.value
                translationY = (1f - rise.value) * 6.dp.toPx()
            }
            .maelShadow(colors.shadowPop, shape)
            .clip(shape)
            .background(colors.ink, shape)
            .semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        Row(
            Modifier.defaultMinSize(minHeight = 44.dp).padding(start = MaelSpacing.space4, end = MaelSpacing.space1),
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                data.visuals.message,
                style = MaelTheme.type.label,
                color = colors.bg,
                modifier = Modifier.weight(1f).padding(vertical = MaelSpacing.space2),
            )
            if (action != null) {
                Text(
                    action,
                    style = MaelTheme.type.label.copy(fontWeight = FontWeight.SemiBold, textDecoration = TextDecoration.Underline),
                    color = colors.bg,
                    modifier = Modifier
                        .clip(RoundedCornerShape(MaelRadius.radiusXs))
                        .clickable(role = Role.Button, onClick = data::performAction)
                        .defaultMinSize(minHeight = TouchTarget)
                        .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space3),
                )
            }
            IconButton(MaelIcons.X, "Dismiss", onClick = data::dismiss, tint = colors.bg.copy(alpha = 0.7f))
        }
        if (action != null) {
            Box(
                Modifier
                    .align(Alignment.BottomStart)
                    .fillMaxWidth(drain.value)
                    .height(2.dp)
                    .background(colors.bg.copy(alpha = if (reduced) 0f else 0.5f)),
            )
        }
    }
}
