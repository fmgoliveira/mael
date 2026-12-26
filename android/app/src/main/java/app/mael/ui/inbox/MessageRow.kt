package app.mael.ui.inbox

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.mael.data.proto.ThreadSummary
import app.mael.data.proto.WakeReason
import app.mael.data.settings.Density
import app.mael.ui.components.Avatar
import app.mael.ui.components.CodeChip
import app.mael.ui.components.Icon
import app.mael.ui.components.LabelChip
import app.mael.ui.components.MaelIcons
import app.mael.ui.format.hueFor
import app.mael.ui.format.listTime
import app.mael.ui.format.senderText
import app.mael.ui.format.whenText
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Rows are a little taller than the web's for touch (design system, Narrow layout). */
private fun rowHeight(d: Density) = when (d) {
    Density.Comfortable -> MaelSize.sizeRow + MaelSpacing.space2
    Density.Cozy -> MaelSize.sizeRowCozy + MaelSpacing.space2
    Density.Compact -> MaelSpacing.space12
}

/**
 * One conversation (web `MessageRow.svelte`), on the canvas with `radius-md` and inset from the edges.
 * Comfortable: unread dot, avatar, sender / subject / snippet; Cozy: account marker, two lines;
 * Compact: one line. Unread rows are `ink` with a 600 sender and 500 subject; the rest `ink-muted`.
 * Custom labels show as up to two chips; the status chip says why a row looks different.
 */
@Composable
fun MessageRow(
    thread: ThreadSummary,
    density: Density,
    own: Set<String>,
    accountColor: Color?,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
    labels: List<String> = emptyList(),
) {
    val colors = MaelTheme.colors
    val type = MaelTheme.type
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val fill by animateColorAsState(
        when {
            selected -> colors.bgSelected
            pressed -> colors.hoverFill
            else -> Color.Transparent
        },
        tween(MaelDuration.durInstant, easing = MaelEasing.easeOut),
        label = "row",
    )
    val ink = if (thread.unread) colors.ink else colors.inkMuted
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = rowHeight(density))
            .clip(shape)
            .background(fill, shape)
            .combinedClickable(
                interactionSource = source,
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick,
                onLongClickLabel = "Select",
            )
            .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        verticalAlignment = if (density == Density.Compact) Alignment.CenterVertically else Alignment.Top,
    ) {
        when (density) {
            // The avatar sits flush with the row padding; unread is a dot on its top-right corner.
            Density.Comfortable -> Box {
                if (selected) {
                    Box(Modifier.size(34.dp).background(colors.accent, CircleShape), contentAlignment = Alignment.Center) {
                        Icon(MaelIcons.Check, size = 18.dp, tint = colors.onAccent)
                    }
                } else {
                    Avatar(thread.participants.firstOrNull { it.email.lowercase() !in own } ?: thread.participants.firstOrNull(), size = 34.dp)
                }
                if (accountColor != null) {
                    Box(
                        Modifier.align(Alignment.BottomEnd).offset(2.dp, 2.dp).size(10.dp)
                            .background(colors.bg, CircleShape).padding(1.5.dp).background(accountColor, CircleShape),
                    )
                }
                Dot(thread.unread, Modifier.align(Alignment.TopEnd).offset(2.dp, (-2).dp), ringed = true)
            }
            // One small slot: the account square with the unread dot on its corner, or the dot alone.
            else -> Box(
                Modifier.padding(top = if (density == Density.Compact) 0.dp else 6.dp).size(10.dp),
                contentAlignment = Alignment.Center,
            ) {
                if (accountColor != null) {
                    AccountMark(accountColor)
                    Dot(thread.unread, Modifier.align(Alignment.TopEnd).offset(3.dp, (-3).dp).size(8.dp), ringed = true)
                } else {
                    Dot(thread.unread)
                }
            }
        }
        // Built once per thread (and palette), not on every recomposition while the list scrolls.
        val sender = remember(thread.participants, thread.messageCount, own, colors.inkSubtle) {
            buildAnnotatedString {
                append(senderText(thread, own))
                if (thread.messageCount > 1) {
                    withStyle(SpanStyle(color = colors.inkSubtle, fontSize = 12.sp, fontWeight = FontWeight.Normal)) { append("  ${thread.messageCount}") }
                }
            }
        }
        val senderStyle = type.body.copy(color = ink, fontWeight = if (thread.unread) FontWeight.SemiBold else FontWeight.Normal)
        val subjectStyle = (if (density == Density.Compact) type.body else type.label).copy(
            color = ink,
            fontWeight = if (thread.unread) FontWeight.Medium else FontWeight.Normal,
        )
        val subject = thread.subject.ifBlank { "(no subject)" }
        if (density == Density.Compact) {
            Text(sender, style = senderStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.width(112.dp))
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                Marks(thread)
                Status(thread)
                Text(subject, style = subjectStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            }
            Time(thread)
            return@Row
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                    Text(sender, style = senderStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    Marks(thread)
                }
                Time(thread)
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                Status(thread)
                if (density == Density.Cozy && thread.snippet.isNotBlank()) {
                    // Cozy: "Subject — snippet" on one line.
                    Text(
                        buildAnnotatedString {
                            withStyle(subjectStyle.toSpanStyle()) { append(subject) }
                            withStyle(SpanStyle(color = colors.inkSubtle, fontWeight = FontWeight.Normal)) { append(" — ${thread.snippet}") }
                        },
                        style = subjectStyle,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                } else {
                    Text(subject, style = subjectStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                }
                Chips(labels)
            }
            if (density == Density.Comfortable && thread.snippet.isNotBlank()) {
                Text(thread.snippet, style = type.label.copy(color = colors.inkSubtle), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The unread dot: `accent`, springs in when a row turns unread. [ringed] puts it on an avatar or marker
 * corner (10dp, ringed in `bg` like the account dot); otherwise it is a plain 8dp dot.
 */
@Composable
private fun Dot(on: Boolean, modifier: Modifier = Modifier, ringed: Boolean = false) {
    val reduced = MaelTheme.reducedMotion
    val scale by animateFloatAsState(
        if (on) 1f else 0f,
        if (reduced) tween(0) else spring(dampingRatio = 0.5f, stiffness = 600f),
        label = "dot",
    )
    val colors = MaelTheme.colors
    val base = modifier
        .then(if (ringed) Modifier.size(10.dp) else Modifier.size(8.dp))
        .semantics { if (on) contentDescription = "Unread" }
        .graphicsLayer { scaleX = scale; scaleY = scale }
    Box(if (ringed) base.background(colors.bg, CircleShape).padding(1.5.dp).background(colors.accent, CircleShape) else base.background(colors.accent, CircleShape))
}

/** The account marker: a 7dp rounded square, so it never reads as the round unread dot. */
@Composable
private fun AccountMark(color: Color) {
    Box(Modifier.size(7.dp).background(color, RoundedCornerShape(2.dp)))
}

/** Pin (`snooze` gold) and attachment (`ink-subtle`) marks. */
@Composable
private fun Marks(thread: ThreadSummary) {
    val colors = MaelTheme.colors
    if (thread.pinned) Icon(MaelIcons.Pin, size = 12.dp, tint = colors.snooze, label = "Pinned")
    if (thread.note != null) Icon(MaelIcons.Note, size = 12.dp, tint = colors.inkSubtle, label = "Has a private note")
    if (thread.hasAttachments) Icon(MaelIcons.Paperclip, size = 13.dp, tint = colors.inkSubtle, label = "Has attachments")
}

/** Snoozed until…, back from a snooze, or nobody answered (web `status`); a fresh one-time code to copy. */
@Composable
private fun Status(thread: ThreadSummary) {
    val colors = MaelTheme.colors
    if (thread.code != null) CodeChip(thread.code, compact = true)
    when {
        thread.snoozedUntil != null -> LabelChip("Until ${whenText(thread.snoozedUntil)}", colors.snoozeSoft, colors.snooze)
        thread.wakeReason == WakeReason.Reminder -> LabelChip("No reply yet", colors.accentSoft, colors.accentInk)
        thread.wakeReason == WakeReason.Snooze -> LabelChip("Snoozed", colors.snoozeSoft, colors.snooze)
    }
}

/** Up to two custom labels, each in the hue of its name, then +N. */
@Composable
private fun RowScope.Chips(labels: List<String>) {
    val colors = MaelTheme.colors
    labels.take(2).forEach { name ->
        val hue = hueFor(name.lowercase()).ordinal
        LabelChip(name, colors.labelBg[hue], colors.labelInk[hue])
    }
    if (labels.size > 2) LabelChip("+${labels.size - 2}", colors.labelBg[0], colors.labelInk[0])
}

@Composable
private fun Time(thread: ThreadSummary) {
    val text = remember(thread.lastDate) { listTime(thread.lastDate) }
    Text(
        text,
        style = MaelTheme.type.caption,
        color = MaelTheme.colors.inkSubtle,
        maxLines = 1,
    )
}
