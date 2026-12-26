package app.mael.ui.inbox

import app.mael.data.proto.Op
import androidx.compose.runtime.produceState
import app.mael.data.proto.Account
import app.mael.data.proto.Mailbox
import app.mael.ui.components.PickerKind
import app.mael.ui.components.MailboxPickerSheet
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
import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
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
import app.mael.ui.thread.DraftCard
import app.mael.data.proto.Draft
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
    onEditDraft: (String) -> Unit = {},
    onSettings: () -> Unit,
    onSearch: () -> Unit = {},
    onOpenView: (app.mael.data.proto.View) -> Unit = {},
    onScheduled: () -> Unit = {},
    onAgenda: () -> Unit = {},
) {
    val vm: InboxViewModel = viewModel { InboxViewModel(container) }
    val state by vm.state.collectAsStateWithLifecycle()
    val syncing by vm.refreshing.collectAsStateWithLifecycle()
    // Only a pull the person made shows the pull handle; automatic syncs stay invisible.
    val refreshing by vm.pulling.collectAsStateWithLifecycle()
    val offline by vm.offline.collectAsStateWithLifecycle()
    val attention by container.attention.collectAsStateWithLifecycle()
    val calendarEnabled by container.calendarEnabled.collectAsStateWithLifecycle()
    // Startup timing (adb `am start -W`, Play vitals): the app is usable once the first rows are drawn,
    // or the inbox is known to be empty. Reported once per activity.
    ReportDrawnWhen { state.entries.isNotEmpty() || state.loaded }
    val toasts = remember { SnackbarHostState() }
    var snoozing by remember { mutableStateOf<Collection<String>?>(null) }
    var labelError by remember { mutableStateOf<String?>(null) }
    var picking by remember { mutableStateOf<Pair<PickerKind, Collection<String>>?>(null) }
    LaunchedEffect(Unit) {
        container.queue.failures.collect { f -> if (picking != null && f.op.op is Op.CreateLabel) labelError = "Couldn't create the label: ${f.reason}" }
    }
    val mailboxes by produceState(emptyList<Mailbox>()) { container.mail.mailboxes.collect { value = it } }
    val accounts by produceState(emptyList<Account>()) { container.mail.accounts.collect { value = it } }
    var drawer by rememberSaveable { mutableStateOf(false) }
    val views by vm.views.collectAsStateWithLifecycle()
    val scheduledCount by vm.scheduledCount.collectAsStateWithLifecycle()
    LaunchedEffect(drawer) { if (drawer) vm.refreshLibrary() }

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
        when (action) {
            SwipeAction.Snooze -> snoozing = ids
            SwipeAction.Move -> picking = PickerKind.Move to ids
            SwipeAction.Label -> picking = PickerKind.Label to ids
            else -> vm.act(action, ids)
        }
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
                    ListBar(state.title, offline, onMenu = { drawer = true }, onSearch = onSearch)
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
                if (state.loaded && state.entries.isEmpty() && state.drafts.isEmpty()) {
                    EmptyState(emptyText(state.view))
                } else {
                    ThreadList(
                        state = state,
                        onOpen = { id -> if (selecting) vm.toggleSelect(id) else onOpenThread(id) },
                        onLongPress = vm::toggleSelect,
                        onSwipe = { action, id -> act(action, listOf(id)) },
                        onToggleGroup = vm::toggleGroup,
                        onDoneAll = vm::doneAll,
                        onToggleBundle = vm::toggleBundle,
                        onDoneBundle = { ids -> vm.act(SwipeAction.Done, ids) },
                        onEditDraft = onEditDraft,
                        onDiscardDraft = vm::deleteDraft,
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
            // Web `.compose`: the accent button with the library's rounded-rect shape (radius-md), not a circle.
            Button(
                onClick = onCompose,
                variant = ButtonVariant.Primary,
                height = 48.dp,
                modifier = Modifier.semantics { contentDescription = "Compose" },
            ) {
                Icon(MaelIcons.Pencil, size = 18.dp)
                Text("Compose", style = MaelTheme.type.label, fontWeight = FontWeight.SemiBold)
            }
        }
        ToastHost(toasts, Modifier.align(Alignment.BottomCenter))
        MailDrawer(
            open = drawer,
            onClose = { drawer = false },
            state = state,
            online = !offline,
            syncing = syncing,
            onView = vm::setView,
            onCompose = onCompose,
            onSettings = onSettings,
            onSearch = onSearch,
            views = views,
            scheduledCount = scheduledCount,
            onOpenView = onOpenView,
            onScheduled = onScheduled,
            agendaEnabled = calendarEnabled,
            onAgenda = onAgenda,
            attention = attention,
        )
    }

    picking?.let { (kind, ids) ->
        MailboxPickerSheet(
            kind = kind,
            threads = vm.threadsFor(ids),
            mailboxes = mailboxes,
            accounts = accounts,
            onPick = { r ->
                picking = null
                if (kind == PickerKind.Move) vm.move(ids, r.id, r.name) else vm.label(ids, r.id, remove = r.checked)
            },
            onDismiss = { picking = null; labelError = null },
            onCreate = { account, name -> labelError = null; vm.createLabel(ids, account, name) },
            error = labelError,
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
    onToggleBundle: (String) -> Unit = {},
    onDoneBundle: (Collection<String>) -> Unit = {},
    onEditDraft: (String) -> Unit = {},
    onDiscardDraft: (Draft) -> Unit = {},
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
        items(state.drafts, key = { "draft:" + it.id }) { d ->
            Box(Modifier.padding(vertical = MaelSpacing.space1)) {
                DraftCard(d, onEdit = { onEditDraft(d.id) }, onDiscard = { onDiscardDraft(d) })
            }
        }
        items(state.entries, key = { it.key }, contentType = { it::class }) { entry ->
            when (entry) {
                is Entry.Header -> GroupHeader(entry, onToggleGroup, onDoneAll, Modifier.animateItem())
                is Entry.Stack -> StackRow(entry, state.prefs.density, onClick = { onToggleGroup(entry.group) }, modifier = Modifier.animateItem())
                is Entry.BundleRow -> BundleRowView(
                    entry,
                    state.prefs.density,
                    state.prefs.swipe,
                    enabled = state.selected.isEmpty(),
                    onToggle = { onToggleBundle(entry.key) },
                    onDoneAll = { onDoneBundle(entry.ids) },
                    modifier = Modifier.animateItem(),
                )
                is Entry.Section -> SectionRow(entry, Modifier.animateItem())
                is Entry.Day -> DayRow(entry, Modifier.animateItem())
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

/** The list bar (web `.bar`): menu, then the title in the display face (20/28, 650). */
@Composable
internal fun ListBar(title: String, offline: Boolean, onMenu: () -> Unit, onSearch: (() -> Unit)? = null) {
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
        if (onSearch != null) IconButton(MaelIcons.Search, "Search", onClick = onSearch)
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
