package app.mael.ui.inbox

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.mael.data.settings.Density
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.data.proto.Bundle
import app.mael.ui.format.Hue
import app.mael.ui.theme.MaelColors
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/*
 * The Smart Inbox's category rows (web `SmartInbox.svelte` after PR #78), all in one place so the design
 * can change here alone: the tinted tile, the header of an open bundle, the folded bundle row and the
 * "Inbox" section label. Sizes and spacing come from [CategoryRowStyle].
 */

/** Sizes of the category rows; the defaults mirror the web (`smart.ts` heights, `.tile`, `.section`). */
data class CategoryRowStyle(
    /** Round tile behind the group icon (web 28px). */
    val tile: Dp = 28.dp,
    val icon: Dp = 16.dp,
    /** Header of an open bundle (web `HEADER_HEIGHT` 44, the touch minimum). */
    val headerHeight: Dp = 44.dp,
    /** Folded bundle: at least 44, never taller than 56 (web `entryHeight('stack')`). */
    val stackMin: Dp = 44.dp,
    val stackMax: Dp = 56.dp,
    /** The "Inbox" label, gap above included (web `SECTION_HEIGHT` 44). */
    val sectionHeight: Dp = 44.dp,
    /** A date label such as "Yesterday" (web `DAY_HEIGHT` 32). */
    val dayHeight: Dp = 32.dp,
    val gap: Dp = MaelSpacing.space3,
    val inset: Dp = MaelSpacing.space4,
) {
    /** A folded bundle's height for the list's [density]: one line, so capped below a three-line row. */
    fun stackHeight(density: Density): Dp {
        val row = when (density) {
            Density.Comfortable -> MaelSize.sizeRow
            Density.Cozy -> MaelSize.sizeRowCozy
            Density.Compact -> MaelSize.sizeRowCompact
        }
        return row.coerceIn(stackMin, stackMax)
    }
}

internal fun groupIcon(g: Group) = when (g) {
    Group.Pinned -> MaelIcons.Pin
    Group.People -> MaelIcons.User
    Group.Invitations -> MaelIcons.Calendar
    Group.Notifications -> MaelIcons.Bell
    Group.Newsletters -> MaelIcons.Newspaper
}

/** Tile fill and icon ink of a group: gold for Pinned, a label hue per category, accent for People. */
internal fun MaelColors.tileColors(g: Group): Pair<Color, Color> = when (g) {
    Group.Pinned -> snoozeSoft to snooze
    Group.People -> accentSoft to accentInk
    Group.Invitations -> labelBg[Hue.Green.ordinal] to labelInk[Hue.Green.ordinal]
    Group.Notifications -> labelBg[Hue.Blue.ordinal] to labelInk[Hue.Blue.ordinal]
    Group.Newsletters -> labelBg[Hue.Orange.ordinal] to labelInk[Hue.Orange.ordinal]
}

/** The round, colour-tinted icon tile of a group (web `.tile`). */
@Composable
fun GroupTile(g: Group, style: CategoryRowStyle = CategoryRowStyle()) {
    val (bg, ink) = MaelTheme.colors.tileColors(g)
    Box(Modifier.size(style.tile).background(bg, CircleShape), contentAlignment = Alignment.Center) {
        Icon(groupIcon(g), size = style.icon, tint = ink)
    }
}

/** Name 600 in `ink`, then the count, muted (web `.gname` + `.gc`). */
@Composable
private fun NameAndCount(title: String, count: Int) {
    Text(title, style = MaelTheme.type.body.copy(fontWeight = FontWeight.SemiBold), color = MaelTheme.colors.ink, maxLines = 1)
    Text(count.toString(), style = MaelTheme.type.caption, color = MaelTheme.colors.inkSubtle)
}

/**
 * The header of an open bundle (web `.header`): tile, name and count; the whole row folds the bundle
 * again, with "Mark all done" for categories (not Pinned) and a turned chevron.
 */
@Composable
fun GroupHeader(
    h: Entry.Header,
    onToggle: (Group) -> Unit,
    onDoneAll: (Group) -> Unit,
    modifier: Modifier = Modifier,
    style: CategoryRowStyle = CategoryRowStyle(),
) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = style.headerHeight)
            .clip(shape)
            .then(
                if (h.collapsible) {
                    Modifier
                        .clickable(role = Role.Button, onClickLabel = "Collapse ${h.group.title}") { onToggle(h.group) }
                        .semantics { stateDescription = "Expanded" }
                } else Modifier,
            )
            .padding(start = style.inset, end = MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(style.gap),
    ) {
        GroupTile(h.group, style)
        Row(
            Modifier.weight(1f).semantics(mergeDescendants = true) { heading() },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(style.gap),
        ) { NameAndCount(h.group.title, h.count) }
        if (h.collapsible && h.group != Group.Pinned) {
            Button("Mark all done", onClick = { onDoneAll(h.group) }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
        }
        if (h.collapsible) Icon(MaelIcons.ChevronDown, size = 14.dp, tint = colors.inkMuted, modifier = Modifier.rotate(180f))
    }
}

/**
 * A folded bundle (web `.stack`): tile, name, the latest senders (muted), an accent "N new" pill, the
 * total (muted) and a chevron. The whole row unfolds it.
 */
@Composable
fun StackRow(
    s: Entry.Stack,
    density: Density,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    style: CategoryRowStyle = CategoryRowStyle(),
) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Row(
        modifier
            .fillMaxWidth()
            .height(style.stackHeight(density))
            .clip(shape)
            .clickable(role = Role.Button, onClickLabel = "Show ${s.group.title}", onClick = onClick)
            .semantics { stateDescription = "Collapsed" }
            .padding(start = style.inset, end = MaelSpacing.space3),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(style.gap),
    ) {
        GroupTile(s.group, style)
        Text(s.group.title, style = MaelTheme.type.body.copy(fontWeight = FontWeight.SemiBold), color = colors.ink, maxLines = 1)
        Text(s.summary, style = MaelTheme.type.body, color = colors.inkSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (s.unread > 0) NewPill(s.unread)
        Text(s.count.toString(), style = MaelTheme.type.caption, color = colors.inkSubtle)
        Icon(MaelIcons.ChevronDown, size = 14.dp, tint = colors.inkMuted)
    }
}

/** A bundle row (web `BundleRow`): tile, name, latest senders, "N new", time, count. Swiping it is "Done all". */
@Composable
fun BundleRowView(
    b: Entry.BundleRow,
    density: Density,
    swipe: SwipeConfig,
    enabled: Boolean,
    onToggle: () -> Unit,
    onDoneAll: () -> Unit,
    modifier: Modifier = Modifier,
    style: CategoryRowStyle = CategoryRowStyle(),
) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    val hue = when (b.bundle) {
        Bundle.Receipts -> Hue.Green
        Bundle.Deliveries -> Hue.Orange
        Bundle.Dev -> Hue.Blue
    }
    val icon = when (b.bundle) {
        Bundle.Receipts -> MaelIcons.Receipt
        Bundle.Deliveries -> MaelIcons.Package
        Bundle.Dev -> MaelIcons.Code
    }
    // Any swipe clears the bundle (the 72 / 180 dp thresholds are the list's own).
    val all = SwipeConfig(SwipeAction.Done, SwipeAction.Done, SwipeAction.Done, SwipeAction.Done)
    SwipeableRow(config = all, enabled = enabled, onAction = { onDoneAll() }, modifier = modifier) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(style.stackHeight(density))
                .clip(shape)
                .clickable(role = Role.Button, onClickLabel = if (b.expanded) "Fold ${b.bundle.title}" else "Show ${b.bundle.title}", onClick = onToggle)
                .semantics { stateDescription = if (b.expanded) "Expanded" else "Collapsed" }
                .padding(start = style.inset, end = MaelSpacing.space3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(style.gap),
        ) {
            Box(Modifier.size(style.tile).background(colors.labelBg[hue.ordinal], CircleShape), contentAlignment = Alignment.Center) {
                Icon(icon, size = style.icon, tint = colors.labelInk[hue.ordinal])
            }
            Text(b.bundle.title, style = MaelTheme.type.body.copy(fontWeight = FontWeight.SemiBold), color = colors.ink, maxLines = 1)
            Text(b.summary, style = MaelTheme.type.body, color = colors.inkSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (b.unread > 0) NewPill(b.unread)
            Text(b.count.toString(), style = MaelTheme.type.caption, color = colors.inkSubtle)
            Icon(MaelIcons.ChevronDown, size = 14.dp, tint = colors.inkMuted, modifier = Modifier.rotate(if (b.expanded) 180f else 0f))
        }
    }
}

/** "3 new" on `accent` (web `.un`): 12/16, 600, pill. */
@Composable
fun NewPill(count: Int) {
    val colors = MaelTheme.colors
    Text(
        "$count new",
        style = MaelTheme.type.caption.copy(fontWeight = FontWeight.SemiBold, fontSize = 12.sp, lineHeight = 16.sp),
        color = colors.onAccent,
        maxLines = 1,
        modifier = Modifier.background(colors.accent, RoundedCornerShape(MaelRadius.radiusPill)).padding(horizontal = MaelSpacing.space2, vertical = 2.dp),
    )
}

/** "INBOX" between the bundles and the people mail (web `.section`), with clear space above it. */
@Composable
fun SectionRow(s: Entry.Section, modifier: Modifier = Modifier, style: CategoryRowStyle = CategoryRowStyle()) {
    Box(modifier.fillMaxWidth().height(style.sectionHeight).padding(start = style.inset, bottom = MaelSpacing.space2), contentAlignment = Alignment.BottomStart) {
        Text(
            s.title.uppercase(),
            style = MaelTheme.type.sectionLabel,
            color = MaelTheme.colors.inkSubtle,
            modifier = Modifier.semantics { heading() },
        )
    }
}

/** "Today", "Yesterday", "Monday", "Before": a small quiet label (web `.day`). */
@Composable
fun DayRow(d: Entry.Day, modifier: Modifier = Modifier, style: CategoryRowStyle = CategoryRowStyle()) {
    Box(modifier.fillMaxWidth().height(style.dayHeight).padding(start = style.inset, bottom = MaelSpacing.space1), contentAlignment = Alignment.BottomStart) {
        Text(
            d.title.uppercase(),
            style = MaelTheme.type.caption.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold),
            color = MaelTheme.colors.inkSubtle,
            modifier = Modifier.semantics { heading() },
        )
    }
}
