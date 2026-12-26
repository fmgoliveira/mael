package app.mael.ui.inbox

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import app.mael.data.proto.Account
import app.mael.data.proto.AccountStatus
import app.mael.data.proto.MailboxRole
import app.mael.ui.components.Brand
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.TouchTarget
import app.mael.ui.components.canvasBackground
import app.mael.ui.components.maelShadow
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlin.math.roundToInt

/** A unified view in the drawer (web `Sidebar` `unified`). */
private data class DrawerItem(val view: String, val label: String, val icon: ImageVector)

private val Unified = listOf(
    DrawerItem(ALL_INBOXES, "All inboxes", MaelIcons.Inbox),
    DrawerItem("pinned", "Pinned", MaelIcons.Pin),
    DrawerItem("snoozed", "Snoozed", MaelIcons.Clock),
    DrawerItem("new_senders", "New senders", MaelIcons.User),
    DrawerItem("drafts", "Drafts", MaelIcons.File),
    DrawerItem("sent", "Sent", MaelIcons.Send),
    DrawerItem("done", "Done", MaelIcons.CheckCircle),
    DrawerItem("spam", "Spam", MaelIcons.Alert),
    DrawerItem("trash", "Trash", MaelIcons.Trash),
)

private fun roleIcon(role: MailboxRole) = when (role) {
    MailboxRole.Inbox -> MaelIcons.Inbox
    MailboxRole.Sent -> MaelIcons.Send
    MailboxRole.Drafts -> MaelIcons.File
    MailboxRole.Archive -> MaelIcons.Archive
    MailboxRole.Trash -> MaelIcons.Trash
    MailboxRole.Spam -> MaelIcons.Alert
    MailboxRole.Snoozed -> MaelIcons.Clock
    MailboxRole.Custom -> MaelIcons.Folder
}

/**
 * The web sidebar as a drawer: it slides in from the left over a scrim, on the canvas gradient with
 * `shadow-window`. Swipe it left, tap the scrim or go back to close it.
 */
@Composable
fun MailDrawer(
    open: Boolean,
    onClose: () -> Unit,
    state: InboxState,
    online: Boolean,
    syncing: Boolean,
    onView: (String) -> Unit,
    onCompose: () -> Unit,
    onSettings: () -> Unit,
    onSearch: () -> Unit = {},
    views: List<app.mael.data.proto.View> = emptyList(),
    scheduledCount: Int = 0,
    onOpenView: (app.mael.data.proto.View) -> Unit = {},
    onScheduled: () -> Unit = {},
    /** At least one account shares its calendar (IMAP-only users get no Agenda entry). */
    agendaEnabled: Boolean = false,
    onAgenda: () -> Unit = {},
    attention: app.mael.data.proto.AttentionLevel = app.mael.data.proto.AttentionLevel.Ok,
) {
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    val shown by animateFloatAsState(
        if (open) 1f else 0f,
        tween(if (reduced) 0 else MaelDuration.durBase, easing = MaelEasing.easeOut),
        label = "drawer",
    )
    if (open) BackHandler(onBack = onClose)
    if (shown == 0f && !open) return
    var drag by remember { mutableFloatStateOf(0f) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val width = min(maxWidth * 0.86f, 320.dp)
        val widthPx = with(androidx.compose.ui.platform.LocalDensity.current) { width.toPx() }
        Box(
            Modifier
                .fillMaxSize()
                .graphicsLayer { alpha = shown * (1f + drag / widthPx).coerceIn(0f, 1f) }
                .background(colors.scrim)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClickLabel = "Close menu", onClick = onClose),
        )
        val shape = RoundedCornerShape(topEnd = MaelRadius.radiusLg, bottomEnd = MaelRadius.radiusLg)
        Column(
            Modifier
                .width(width)
                .fillMaxHeight()
                .offset { IntOffset(((1f - shown) * -widthPx + drag).roundToInt(), 0) }
                .draggable(
                    rememberDraggableState { d -> drag = (drag + d).coerceIn(-widthPx, 0f) },
                    Orientation.Horizontal,
                    onDragStopped = { v -> if (drag < -widthPx / 3 || v < -1200f) onClose(); drag = 0f },
                )
                .maelShadow(colors.shadowWindow, shape)
                .clip(shape)
                .canvasBackground(colors)
                .semantics { paneTitle = "Mailboxes" }
                .systemBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space4),
            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        ) {
            Box(Modifier.height(36.dp).padding(start = MaelSpacing.space2).fillMaxWidth(), contentAlignment = Alignment.CenterStart) {
                Brand(height = 22.dp)
            }
            Spacer(Modifier.height(MaelSpacing.space2))
            Button(
                "Compose",
                onClick = { onClose(); onCompose() },
                variant = ButtonVariant.Primary,
                icon = MaelIcons.Pencil,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(MaelSpacing.space3))
            DrawerRow("Search", active = false, onClick = { onClose(); onSearch() }) { tint -> Icon(MaelIcons.Search, size = 18.dp, tint = tint) }
            val gatekeeper = state.counts["new_senders"] ?: 0
            Unified.filter { it.view != "new_senders" || gatekeeper > 0 }.forEach { item ->
                DrawerRow(
                    label = item.label,
                    active = state.view == item.view,
                    count = state.counts[item.view],
                    onClick = { onView(item.view); onClose() },
                ) { tint -> Icon(item.icon, size = 18.dp, tint = tint) }
            }
            if (scheduledCount > 0) {
                DrawerRow("Scheduled", active = false, count = scheduledCount, onClick = { onClose(); onScheduled() }) { tint -> Icon(MaelIcons.Clock, size = 18.dp, tint = tint) }
            }
            if (agendaEnabled) {
                DrawerRow("Agenda", active = false, onClick = { onClose(); onAgenda() }) { tint -> Icon(MaelIcons.Calendar, size = 18.dp, tint = tint) }
            }
            if (views.isNotEmpty()) {
                SectionLabel("Views", Modifier.padding(start = MaelSpacing.space3, top = MaelSpacing.space5, bottom = MaelSpacing.space1))
                views.forEach { v ->
                    DrawerRow(v.name, active = false, onClick = { onClose(); onOpenView(v) }) { tint -> Icon(MaelIcons.Layers, size = 18.dp, tint = tint) }
                }
            }
            if (state.accounts.isNotEmpty()) {
                SectionLabel("Accounts", Modifier.padding(start = MaelSpacing.space3, top = MaelSpacing.space5, bottom = MaelSpacing.space1))
                val expanded = remember { mutableStateMapOf<String, Boolean>() }
                state.accounts.forEach { a ->
                    AccountRow(a, state, expanded[a.id] == true, { expanded[a.id] = expanded[a.id] != true }, onView, onClose)
                }
            }
            Spacer(Modifier.height(MaelSpacing.space4))
            DrawerRow("Settings", active = false, onClick = { onClose(); onSettings() }, count = null) { tint ->
                Box {
                    Icon(MaelIcons.Sliders, size = 18.dp, tint = tint)
                    app.mael.ui.settings.AttentionDot(attention, Modifier.align(Alignment.TopEnd))
                }
            }
            SyncStatus(online, syncing)
        }
    }
}

/** A drawer row (web `.item`): 44dp for touch, `radius-md`; active is `active-fill`, `ink`, 550, icon `accent`. */
@Composable
private fun DrawerRow(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    count: Int? = null,
    small: Boolean = false,
    trailingSpace: Boolean = false,
    leading: @Composable (tint: androidx.compose.ui.graphics.Color) -> Unit,
) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    val fill by animateColorAsState(if (active) colors.activeFill else androidx.compose.ui.graphics.Color.Transparent, tween(MaelDuration.durInstant), label = "item")
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = TouchTarget)
            .clip(shape)
            .background(fill, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { selected = active }
            .padding(start = MaelSpacing.space3, end = if (trailingSpace) 40.dp else MaelSpacing.space3),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leading(if (active) colors.accent else colors.inkMuted)
        Text(
            label,
            style = (if (small) MaelTheme.type.label else MaelTheme.type.body).copy(fontWeight = if (active) FontWeight(550) else FontWeight.Normal),
            color = if (active) colors.ink else colors.inkMuted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (count != null && count > 0) {
            Text(count.toString(), style = MaelTheme.type.caption.copy(fontWeight = FontWeight.Medium), color = colors.inkSubtle)
        }
    }
}

/** An account: its colour dot, name, unread count and a chevron that shows its folder tree. */
@Composable
private fun AccountRow(
    a: Account,
    state: InboxState,
    open: Boolean,
    onToggle: () -> Unit,
    onView: (String) -> Unit,
    onClose: () -> Unit,
) {
    val colors = MaelTheme.colors
    val view = "account:${a.id}"
    Box {
        DrawerRow(
            label = a.name,
            active = state.view == view,
            count = state.counts[view],
            trailingSpace = true,
            onClick = { onView(view); onClose() },
        ) {
            Box(Modifier.padding(horizontal = 5.dp).size(8.dp).background(colors.account(a.color - 1), CircleShape))
            if (a.status == AccountStatus.AuthError || a.status == AccountStatus.Offline) {
                Icon(
                    MaelIcons.Alert,
                    size = 14.dp,
                    tint = colors.danger,
                    label = if (a.status == AccountStatus.AuthError) "Sign-in problem. Open Settings to fix it." else "Server unreachable",
                )
            }
        }
        val turn by animateFloatAsState(if (open) 90f else 0f, tween(MaelDuration.durFast, easing = MaelEasing.easeOut), label = "chev")
        Box(
            Modifier
                .align(Alignment.CenterEnd)
                .size(TouchTarget)
                .clip(RoundedCornerShape(MaelRadius.radiusXs))
                .clickable(role = Role.Button, onClick = onToggle)
                .semantics { contentDescription = if (open) "Hide folders of ${a.name}" else "Show folders of ${a.name}" },
            contentAlignment = Alignment.Center,
        ) {
            Icon(MaelIcons.ChevronRight, size = 14.dp, tint = colors.inkSubtle, modifier = Modifier.rotate(turn))
        }
    }
    AnimatedVisibility(open, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
        Column(Modifier.padding(start = MaelSpacing.space5), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            folderTree(state.mailboxes.filter { it.accountId == a.id && it.role != MailboxRole.Snoozed }).forEach { f ->
                val fv = "mailbox:${f.mailbox.id}"
                DrawerRow(
                    label = f.label,
                    active = state.view == fv,
                    count = f.mailbox.unreadCount,
                    small = true,
                    modifier = Modifier.padding(start = MaelSpacing.space4 * f.depth),
                    onClick = { onView(fv); onClose() },
                ) { tint -> Icon(roleIcon(f.mailbox.role), size = 14.dp, tint = tint) }
            }
        }
    }
}

/** "Up to date", "Syncing" or "Offline" with a small pulse (web sidebar foot). */
@Composable
private fun SyncStatus(online: Boolean, syncing: Boolean) {
    val colors = MaelTheme.colors
    val dot = when {
        !online -> colors.snooze
        syncing -> colors.accent
        else -> colors.done
    }
    Row(
        Modifier.padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2).semantics(mergeDescendants = true) { heading() },
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(6.dp).background(dot, CircleShape))
        Text(if (!online) "Offline" else if (syncing) "Syncing" else "Up to date", style = MaelTheme.type.caption, color = colors.inkSubtle)
    }
}
