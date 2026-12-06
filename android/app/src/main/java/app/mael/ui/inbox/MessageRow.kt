package app.mael.ui.inbox

import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import app.mael.data.proto.ThreadSummary
import app.mael.data.settings.Density
import app.mael.ui.components.AccountDot
import app.mael.ui.components.Avatar
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.UnreadDot
import app.mael.ui.format.listTime
import app.mael.ui.format.senderText
import app.mael.ui.format.whenText
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Android rows grow to 76dp at Comfortable for touch (design system, Narrow layout). */
private val ComfortableRow = MaelSize.sizeRow + MaelSpacing.space2

/**
 * One conversation in the list (design system `MessageRow`). Comfortable: avatar and three lines;
 * Cozy: two lines; Compact: one line. Unread: sender `body-strong` in `ink`, subject 500.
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
) {
    val colors = MaelTheme.colors
    val type = MaelTheme.type
    val sender = senderText(thread, own)
    val time = thread.snoozedUntil?.let { whenText(it) } ?: listTime(thread.sortKeyForList())
    val senderStyle = if (thread.unread) type.bodyStrong.copy(color = colors.ink) else type.body.copy(color = colors.inkMuted)
    val subjectStyle = type.body.copy(
        color = if (thread.unread) colors.ink else colors.inkMuted,
        fontWeight = if (thread.unread) FontWeight(500) else FontWeight.Normal,
    )
    val minHeight = when (density) {
        Density.Comfortable -> ComfortableRow
        Density.Cozy -> MaelSize.sizeRowCozy + MaelSpacing.space2
        Density.Compact -> MaelSpacing.space12
    }
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = minHeight)
            .background(if (selected) colors.bgSelected else colors.bg)
            .combinedClickable(onClick = onClick, onLongClick = onLongClick, onLongClickLabel = "Select")
            .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2),
        verticalAlignment = if (density == Density.Comfortable) Alignment.Top else Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        if (density == Density.Comfortable) {
            Box(Modifier.padding(top = MaelSpacing.space1)) {
                if (selected) {
                    Box(Modifier.size(MaelSize.sizeControl).background(colors.accent, CircleShape), contentAlignment = Alignment.Center) {
                        Icon(MaelIcons.Check, contentDescription = null, tint = colors.onAccent)
                    }
                } else {
                    Avatar(thread.participants.firstOrNull { it.email.lowercase() !in own } ?: thread.participants.firstOrNull())
                }
                if (accountColor != null) AccountDot(accountColor, Modifier.align(Alignment.BottomEnd))
            }
        } else {
            Box(Modifier.width(MaelSpacing.space2), contentAlignment = Alignment.Center) {
                if (thread.unread) UnreadDot()
            }
            if (accountColor != null) AccountDot(accountColor)
        }
        when (density) {
            Density.Compact -> {
                Text(sender, style = senderStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(0.35f))
                Text(
                    thread.subject.ifBlank { "(no subject)" },
                    style = subjectStyle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(0.65f),
                )
                RowMeta(thread, time)
            }
            else -> Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1 / 2)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(sender, style = senderStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    Spacer(Modifier.width(MaelSpacing.space2))
                    RowMeta(thread, time)
                }
                if (density == Density.Comfortable) {
                    Text(thread.subject.ifBlank { "(no subject)" }, style = subjectStyle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(thread.snippet, style = type.label.copy(color = colors.inkSubtle), maxLines = 1, overflow = TextOverflow.Ellipsis)
                } else {
                    Row {
                        Text(
                            buildString {
                                append(thread.subject.ifBlank { "(no subject)" })
                            },
                            style = subjectStyle,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        Text(
                            "  " + thread.snippet,
                            style = type.body.copy(color = colors.inkSubtle),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

/** Pin, attachment and count marks, then the time (or snooze time in `snooze`). */
@Composable
private fun RowMeta(thread: ThreadSummary, time: String) {
    val colors = MaelTheme.colors
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
        if (thread.pinned) Icon(MaelIcons.Pin, contentDescription = "Pinned", tint = colors.accentInk, modifier = Modifier.size(MaelSpacing.space4))
        if (thread.hasAttachments) Icon(MaelIcons.Paperclip, contentDescription = "Has attachments", tint = colors.inkSubtle, modifier = Modifier.size(MaelSpacing.space4))
        if (thread.messageCount > 1) {
            Text(
                thread.messageCount.toString(),
                style = MaelTheme.type.caption,
                color = colors.inkMuted,
                modifier = Modifier
                    .background(colors.bgInset, RoundedCornerShape(MaelRadius.radiusXs))
                    .padding(horizontal = MaelSpacing.space1),
            )
        }
        Text(
            time,
            style = MaelTheme.type.caption,
            color = if (thread.snoozedUntil != null) colors.snooze else if (thread.unread) colors.accentInk else colors.inkSubtle,
            maxLines = 1,
        )
    }
}

private fun ThreadSummary.sortKeyForList() = maxOf(lastDate, sortDate)
