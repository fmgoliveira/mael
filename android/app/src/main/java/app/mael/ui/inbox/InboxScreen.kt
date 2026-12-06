package app.mael.ui.inbox

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.data.proto.Category
import app.mael.ui.components.AccountDot
import app.mael.ui.components.EmptyState
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.TimeSheet
import app.mael.ui.components.TouchTarget
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import app.mael.ui.nav.sharedThread
import app.mael.data.mail.Toast
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.onEach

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
    val colors = MaelTheme.colors
    val snackbar = remember { SnackbarHostState() }
    var snoozing by remember { mutableStateOf<Collection<String>?>(null) }

    LaunchedEffect(vm) {
        merge(
            vm.toasts.map { Toast(it.message, it) },
            container.pendingToast.filterNotNull().onEach { container.pendingToast.value = null },
        ).collect { t ->
            val r = snackbar.showSnackbar(
                t.message,
                actionLabel = t.undo?.let { "Undo" },
                duration = if (t.long) SnackbarDuration.Long else SnackbarDuration.Short,
            )
            if (r == SnackbarResult.ActionPerformed) t.undo?.let(vm::undo)
        }
    }
    LaunchedEffect(vm) { vm.errors.collect { snackbar.showSnackbar(it) } }

    val selecting = state.selected.isNotEmpty()
    val act: (SwipeAction, Collection<String>) -> Unit = { action, ids ->
        if (action == SwipeAction.Snooze) snoozing = ids else vm.act(action, ids)
    }

    Scaffold(
        containerColor = colors.bg,
        topBar = {
            if (selecting) {
                SelectionBar(count = state.selected.size, onClose = vm::clearSelection) { action -> act(action, state.selected) }
            } else {
                InboxTopBar(state, offline, onView = vm::setView, onSettings = onSettings)
            }
        },
        floatingActionButton = {
            if (!selecting) {
                FloatingActionButton(
                    onClick = onCompose,
                    containerColor = colors.accent,
                    contentColor = colors.onAccent,
                    shape = RoundedCornerShape(MaelRadius.radiusPill),
                ) { Icon(MaelIcons.Compose, contentDescription = "Compose") }
            }
        },
        snackbarHost = {
            SnackbarHost(snackbar) { data ->
                // Inverted colours so the toast reads in both themes (design system `Toast`).
                Snackbar(
                    data,
                    containerColor = colors.ink,
                    contentColor = colors.bg,
                    actionColor = colors.bg,
                    shape = RoundedCornerShape(MaelRadius.radiusMd),
                )
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            if (state.settings.smartInbox == SmartInboxMode.Tabs) {
                SmartTabs(state.tab, vm::setTab)
            }
            PullToRefreshBox(isRefreshing = refreshing, onRefresh = vm::refresh, modifier = Modifier.fillMaxSize()) {
                if (state.loaded && state.entries.isEmpty()) {
                    EmptyState("You're all done. Nothing left in your inbox.")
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

@Composable
private fun ThreadList(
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
    LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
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
                        )
                    }
                }
            }
        }
    }
}

/** Small uppercase header above an open bundle, with fold and "Mark all done". */
@Composable
private fun GroupHeader(h: Entry.Header, onToggle: (Group) -> Unit, onDoneAll: (Group) -> Unit, modifier: Modifier) {
    val colors = MaelTheme.colors
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = TouchTarget)
            .then(if (h.collapsible) Modifier.clickable(role = Role.Button, onClickLabel = "Fold") { onToggle(h.group) } else Modifier)
            .padding(horizontal = MaelSpacing.space4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            h.group.title.uppercase(),
            style = MaelTheme.type.caption,
            color = colors.inkMuted,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        if (h.collapsible) {
            TextButton(onClick = { onDoneAll(h.group) }) {
                Text("Mark all done", style = MaelTheme.type.label, color = colors.accentInk)
            }
        }
    }
}

/** A folded category: tinted icon, name, "GitHub and Revolut", unread and total counts. */
@Composable
private fun StackRow(s: Entry.Stack, onClick: () -> Unit, modifier: Modifier) {
    val colors = MaelTheme.colors
    val (soft, solid) = when (s.group) {
        Group.Invitations -> colors.snoozeSoft to colors.snooze
        Group.Notifications -> colors.accentSoft to colors.accentInk
        Group.Newsletters -> colors.doneSoft to colors.done
        else -> colors.bgInset to colors.inkMuted
    }
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = TouchTarget + MaelSpacing.space4)
            .clickable(role = Role.Button, onClickLabel = "Show ${s.group.title}", onClick = onClick)
            .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        Box(Modifier.size(TouchTarget - MaelSpacing.space4).background(soft, RoundedCornerShape(MaelRadius.radiusMd)), contentAlignment = Alignment.Center) {
            Icon(groupIcon(s.group), contentDescription = null, tint = solid)
        }
        Column(Modifier.weight(1f)) {
            Text(s.group.title, style = if (s.unread > 0) MaelTheme.type.bodyStrong else MaelTheme.type.body, color = colors.ink)
            Text(s.summary, style = MaelTheme.type.label, color = colors.inkSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (s.unread > 0) {
            Text(
                s.unread.toString(),
                style = MaelTheme.type.caption,
                color = colors.onAccent,
                modifier = Modifier.background(colors.accent, RoundedCornerShape(MaelRadius.radiusPill)).padding(horizontal = MaelSpacing.space2),
            )
        }
        Text(s.count.toString(), style = MaelTheme.type.caption, color = colors.inkSubtle)
    }
    HorizontalDivider(color = colors.line)
}

private fun groupIcon(g: Group) = when (g) {
    Group.Invitations -> MaelIcons.Snooze
    Group.Notifications -> MaelIcons.Read
    Group.Newsletters -> MaelIcons.Quote
    Group.Pinned -> MaelIcons.Pin
    Group.People -> MaelIcons.Reply
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun InboxTopBar(state: InboxState, offline: Boolean, onView: (String) -> Unit, onSettings: () -> Unit) {
    val colors = MaelTheme.colors
    var open by rememberSaveable { mutableStateOf(false) }
    TopAppBar(
        title = {
            Box {
                Row(
                    Modifier.clickable(role = Role.Button, onClickLabel = "Switch account") { open = true }.padding(vertical = MaelSpacing.space2),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column {
                        Text(state.title, style = MaelTheme.type.title, color = colors.ink)
                        if (offline) Text("Offline. Changes are saved and sent later.", style = MaelTheme.type.caption, color = colors.inkMuted)
                    }
                }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = colors.bgRaised) {
                    DropdownMenuItem(text = { Text("All inboxes") }, onClick = { open = false; onView(ALL_INBOXES) })
                    state.accounts.forEach { a ->
                        DropdownMenuItem(
                            text = { Text(a.name) },
                            leadingIcon = { AccountDot(colors.account(a.color - 1)) },
                            onClick = { open = false; onView("account:${a.id}") },
                        )
                    }
                }
            }
        },
        actions = {
            IconButton(onClick = onSettings) { Icon(MaelIcons.Settings, contentDescription = "Settings", tint = colors.inkSubtle) }
        },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bgSidebar),
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SelectionBar(count: Int, onClose: () -> Unit, onAction: (SwipeAction) -> Unit) {
    val colors = MaelTheme.colors
    TopAppBar(
        title = { Text("$count selected", style = MaelTheme.type.heading) },
        navigationIcon = { IconButton(onClick = onClose) { Icon(MaelIcons.Close, contentDescription = "Clear selection") } },
        actions = {
            IconButton(onClick = { onAction(SwipeAction.Done) }) { Icon(MaelIcons.Done, contentDescription = "Mark as done", tint = colors.done) }
            IconButton(onClick = { onAction(SwipeAction.Snooze) }) { Icon(MaelIcons.Snooze, contentDescription = "Snooze", tint = colors.snooze) }
            IconButton(onClick = { onAction(SwipeAction.Pin) }) { Icon(MaelIcons.Pin, contentDescription = "Pin", tint = colors.accentInk) }
            IconButton(onClick = { onAction(SwipeAction.MarkRead) }) { Icon(MaelIcons.Read, contentDescription = "Mark read or unread", tint = colors.inkSubtle) }
            IconButton(onClick = { onAction(SwipeAction.Delete) }) { Icon(MaelIcons.Delete, contentDescription = "Delete", tint = colors.danger) }
        },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bgSelected),
    )
}

/** Borderless pills (design system `SmartInboxTabs`): active is `accent-soft` with `accent-ink`. */
@Composable
private fun SmartTabs(current: Category, onSelect: (Category) -> Unit) {
    val colors = MaelTheme.colors
    Row(
        Modifier.fillMaxWidth().background(colors.bgSidebar).horizontalScroll(rememberScrollState())
            .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
    ) {
        Category.entries.forEach { c ->
            val active = c == current
            Text(
                Group.of(c).title,
                style = MaelTheme.type.label,
                color = if (active) colors.accentInk else colors.inkMuted,
                modifier = Modifier
                    .heightIn(min = TouchTarget - MaelSpacing.space2)
                    .background(if (active) colors.accentSoft else colors.bgSidebar, RoundedCornerShape(MaelRadius.radiusPill))
                    .clickable(role = Role.Tab) { onSelect(c) }
                    .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2),
            )
        }
        Spacer(Modifier.width(MaelSpacing.space2))
    }
}
