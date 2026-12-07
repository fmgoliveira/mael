package app.mael.ui.inbox

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.data.mail.Toast
import app.mael.data.proto.Category
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.EmptyState
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.Tabs
import app.mael.ui.components.TimeSheet
import app.mael.ui.components.ToastHost
import app.mael.ui.components.TouchTarget
import app.mael.ui.nav.sharedThread
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.onEach

/**
 * The mail list (web `ListPane` + `SmartInbox`), on the canvas: a 68dp bar with the menu and the view's
 * title, the category tabs, the rows, and the Compose button. The menu opens [MailDrawer].
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InboxScreen(
    container: AppContainer,
    onOpenThread: (String) -> Unit,
    onCompose: () -> Unit,
    onSettings: () -> Unit,
) {
    val vm: InboxViewModel = viewModel { InboxViewModel(container) }
    val state by vm.state.collectAsStateWithLifecycle()
    val refreshing by vm.refreshing.collectAsStateWithLifecycle()
    val offline by vm.offline.collectAsStateWithLifecycle()
    val toasts = remember { SnackbarHostState() }
    var snoozing by remember { mutableStateOf<Collection<String>?>(null) }
    var drawer by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(vm) {
        merge(
            vm.toasts.map { Toast(it.message, it) },
            container.pendingToast.filterNotNull().onEach { container.pendingToast.value = null },
        ).collect { t ->
            val r = toasts.showSnackbar(
                t.message,
                actionLabel = t.undo?.let { "Undo" },
                duration = if (t.long) SnackbarDuration.Long else SnackbarDuration.Short,
            )
            if (r == SnackbarResult.ActionPerformed) t.undo?.let(vm::undo)
        }
    }
    LaunchedEffect(vm) { vm.errors.collect { toasts.showSnackbar(it) } }

    val selecting = state.selected.isNotEmpty()
    val act: (SwipeAction, Collection<String>) -> Unit = { action, ids ->
        if (action == SwipeAction.Snooze) snoozing = ids else vm.act(action, ids)
    }

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().statusBarsPadding()) {
            AnimatedContent(
                selecting,
                transitionSpec = { fadeIn(tween(MaelDuration.durFast)) togetherWith fadeOut(tween(MaelDuration.durFast)) },
                label = "bar",
            ) { sel ->
                if (sel) {
                    SelectionBar(count = state.selected.size, onClose = vm::clearSelection) { action -> act(action, state.selected) }
                } else {
                    ListBar(state.title, offline, onMenu = { drawer = true })
                }
            }
            if (state.view == ALL_INBOXES && state.settings.smartInbox == SmartInboxMode.Tabs) {
                val unread = state.threads.values.filter { it.unread && !it.pinned }.groupingBy { it.category }.eachCount()
                Tabs(
                    Category.entries.map { Triple(it, Group.of(it).title, unread[it]) },
                    state.tab,
                    vm::setTab,
                    contentPadding = PaddingValues(horizontal = MaelSpacing.space4),
                    modifier = Modifier.padding(bottom = MaelSpacing.space1),
                )
            }
            val pull = rememberPullToRefreshState()
            PullToRefreshBox(
                isRefreshing = refreshing,
                onRefresh = vm::refresh,
                state = pull,
                modifier = Modifier.fillMaxSize(),
                indicator = {
                    PullToRefreshDefaults.Indicator(
                        state = pull,
                        isRefreshing = refreshing,
                        containerColor = MaelTheme.colors.bgRaised,
                        color = MaelTheme.colors.accent,
                        modifier = Modifier.align(Alignment.TopCenter),
                    )
                },
            ) {
                if (state.loaded && state.entries.isEmpty()) {
                    EmptyState(emptyText(state.view))
                } else {
                    ThreadList(
                        state = state,
                        onOpen = { id -> if (selecting) vm.toggleSelect(id) else onOpenThread(id) },
                        onLongPress = vm::toggleSelect,
                        onSwipe = { action, id -> act(action, listOf(id)) },
                        onToggleGroup = vm::toggleGroup,
                        onDoneAll = vm::doneAll,
                    )
                }
            }
        }
        AnimatedVisibility(
            !selecting,
            enter = scaleIn(tween(MaelDuration.durBase, easing = MaelEasing.easeOut)) + fadeIn(),
            exit = scaleOut(tween(MaelDuration.durFast)) + fadeOut(),
            modifier = Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(MaelSpacing.space5),
        ) {
            Button(
                onClick = onCompose,
                variant = ButtonVariant.Primary,
                shape = CircleShape,
                height = 56.dp,
                modifier = Modifier.size(56.dp).semantics { contentDescription = "Compose" },
            ) { Icon(MaelIcons.Pencil, size = 22.dp) }
        }
        ToastHost(toasts, Modifier.align(Alignment.BottomCenter))
        MailDrawer(
            open = drawer,
            onClose = { drawer = false },
            state = state,
            online = !offline,
            syncing = refreshing,
            onView = vm::setView,
            onCompose = onCompose,
            onSettings = onSettings,
        )
    }

    snoozing?.let { ids ->
        TimeSheet(
            title = "Snooze until",
            snooze = true,
            onPick = { p ->
                vm.act(SwipeAction.Snooze, ids, p.at to p.label.lowercase())
                snoozing = null
            },
            onDismiss = { snoozing = null },
        )
    }
}

private fun emptyText(view: String) = when (view.substringBefore(':')) {
    ALL_INBOXES, "account" -> "You're all done. Nothing left in your inbox."
    "snoozed" -> "Nothing snoozed."
    "pinned" -> "Nothing pinned."
    "drafts" -> "No drafts."
    "new_senders" -> "No new senders waiting."
    else -> "Nothing here."
}

@Composable
internal fun ThreadList(
    state: InboxState,
    onOpen: (String) -> Unit,
    onLongPress: (String) -> Unit,
    onSwipe: (SwipeAction, String) -> Unit,
    onToggleGroup: (Group) -> Unit,
    onDoneAll: (Group) -> Unit,
) {
    val colors = MaelTheme.colors
    val listState = rememberLazyListState()
    val accountColors = state.accountColors
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        // Room under the last row for the Compose button.
        contentPadding = PaddingValues(start = MaelSpacing.space2, end = MaelSpacing.space2, bottom = 96.dp),
    ) {
        items(state.entries, key = { it.key }, contentType = { it::class }) { entry ->
            when (entry) {
                is Entry.Header -> GroupHeader(entry, onToggleGroup, onDoneAll, Modifier.animateItem())
                is Entry.Stack -> StackRow(entry, onClick = { onToggleGroup(entry.group) }, modifier = Modifier.animateItem())
                is Entry.Thread -> {
                    val t = entry.thread
                    SwipeableRow(
                        config = state.prefs.swipe,
                        enabled = state.selected.isEmpty(),
                        onAction = { onSwipe(it, t.id) },
                        modifier = Modifier.animateItem().sharedThread(t.id),
                    ) {
                        MessageRow(
                            thread = t,
                            density = state.prefs.density,
                            own = state.own,
                            accountColor = accountColors[t.accountId]?.let { colors.account(it - 1) },
                            selected = t.id in state.selected,
                            onClick = { onOpen(t.id) },
                            onLongClick = { onLongPress(t.id) },
                            labels = state.labelsOf(t),
                        )
                    }
                }
            }
        }
    }
}

private fun groupIcon(g: Group) = when (g) {
    Group.Pinned -> MaelIcons.Pin
    Group.People -> MaelIcons.User
    Group.Invitations -> MaelIcons.Calendar
    Group.Notifications -> MaelIcons.Bell
    Group.Newsletters -> MaelIcons.Newspaper
}

/** The tinted round icon of a group (web `.tint`): `accent-soft` / `accent-ink`, gold for Pinned. */
@Composable
private fun GroupTint(g: Group) {
    val colors = MaelTheme.colors
    val pinned = g == Group.Pinned
    Box(
        Modifier.size(22.dp).background(if (pinned) colors.snoozeSoft else colors.accentSoft, CircleShape),
        contentAlignment = Alignment.Center,
    ) { Icon(groupIcon(g), size = 14.dp, tint = if (pinned) colors.snooze else colors.accentInk) }
}

/** Uppercase header above an open bundle (web `.header`): icon, title, count, "Mark all done", fold. */
@Composable
private fun GroupHeader(h: Entry.Header, onToggle: (Group) -> Unit, onDoneAll: (Group) -> Unit, modifier: Modifier) {
    val colors = MaelTheme.colors
    val ink = if (h.group == Group.Pinned) colors.snooze else colors.inkSubtle
    Row(
        modifier.fillMaxWidth().heightIn(min = TouchTarget).padding(start = MaelSpacing.space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        GroupTint(h.group)
        Text(
            h.group.title.uppercase(),
            style = MaelTheme.type.caption.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.02.em),
            color = ink,
            modifier = Modifier.semantics { heading() },
        )
        Text(h.count.toString(), style = MaelTheme.type.caption, color = colors.inkSubtle, modifier = Modifier.weight(1f))
        if (h.collapsible) {
            Button("Mark all done", onClick = { onDoneAll(h.group) }, variant = ButtonVariant.Ghost, size = app.mael.ui.components.ButtonSize.Sm)
            IconButton(
                MaelIcons.ChevronDown,
                "Collapse ${h.group.title}",
                onClick = { onToggle(h.group) },
                modifier = Modifier.rotate(180f),
            )
        }
    }
}

/** A folded category (web `.stack`): icon, name, "GitHub and Revolut", "2 new", total and a chevron. */
@Composable
private fun StackRow(s: Entry.Stack, onClick: () -> Unit, modifier: Modifier) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .clip(shape)
            .clickable(role = Role.Button, onClickLabel = "Show ${s.group.title}", onClick = onClick)
            .padding(horizontal = MaelSpacing.space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        GroupTint(s.group)
        Text(s.group.title, style = MaelTheme.type.bodyStrong, color = colors.ink)
        Text(s.summary, style = MaelTheme.type.body, color = colors.inkMuted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (s.unread > 0) Text("${s.unread} new", style = MaelTheme.type.caption.copy(fontWeight = FontWeight.Medium), color = colors.accentInk)
        Text(s.count.toString(), style = MaelTheme.type.caption, color = colors.inkSubtle)
        Icon(MaelIcons.ChevronDown, size = 14.dp, tint = colors.inkMuted)
    }
}

/** The list bar (web `.bar`): menu, then the title in the display face (20/28, 650). */
@Composable
internal fun ListBar(title: String, offline: Boolean, onMenu: () -> Unit) {
    val colors = MaelTheme.colors
    Row(
        Modifier.fillMaxWidth().height(68.dp).padding(start = MaelSpacing.space2, end = MaelSpacing.space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
    ) {
        IconButton(MaelIcons.Menu, "Menu", onClick = onMenu)
        Column(Modifier.weight(1f)) {
            Text(
                title,
                style = MaelTheme.type.title.copy(fontWeight = FontWeight(650), letterSpacing = (-0.02).em),
                color = colors.ink,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.semantics { heading() },
            )
            if (offline) Text("Offline. Changes are saved and sent later.", style = MaelTheme.type.caption, color = colors.inkSubtle)
        }
    }
}

/** The bar while rows are selected: clear, the count, then the actions (each with a tooltip). */
@Composable
private fun SelectionBar(count: Int, onClose: () -> Unit, onAction: (SwipeAction) -> Unit) {
    val colors = MaelTheme.colors
    Row(
        Modifier.fillMaxWidth().height(68.dp).padding(horizontal = MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(MaelIcons.X, "Clear selection", onClick = onClose)
        Text(
            "$count selected",
            style = MaelTheme.type.heading,
            color = colors.ink,
            modifier = Modifier.weight(1f).padding(start = MaelSpacing.space1),
        )
        IconButton(MaelIcons.Check, "Mark as done", onClick = { onAction(SwipeAction.Done) })
        IconButton(MaelIcons.Clock, "Snooze", onClick = { onAction(SwipeAction.Snooze) })
        IconButton(MaelIcons.Pin, "Pin", onClick = { onAction(SwipeAction.Pin) })
        IconButton(MaelIcons.Mail, "Mark read or unread", onClick = { onAction(SwipeAction.MarkRead) })
        IconButton(MaelIcons.Trash, "Delete", onClick = { onAction(SwipeAction.Delete) })
    }
}
