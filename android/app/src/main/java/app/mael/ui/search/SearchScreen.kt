package app.mael.ui.search

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import app.mael.ui.inbox.DayRow
import app.mael.ui.inbox.Entry
import app.mael.ui.inbox.buildGroupedEntries
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.data.proto.Account
import app.mael.data.proto.Mailbox
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.EmptyState
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.MenuItem
import app.mael.ui.components.TextField
import app.mael.ui.components.TouchTarget
import app.mael.ui.components.popSurface
import app.mael.ui.inbox.MessageRow
import app.mael.ui.nav.sharedThread
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import app.mael.data.settings.DevicePrefs

/**
 * Search (web `SearchField` + the search view of `ListPane`): operators turn into chips, the word being
 * typed suggests operators, their values and contacts, and the server's answer is a list of conversations.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SearchScreen(container: AppContainer, initial: String, title: String = "", sort: String = "", group: String = "", onBack: () -> Unit, onOpenThread: (String) -> Unit) {
    val vm: SearchViewModel = viewModel(key = "search:$initial") { SearchViewModel(container, initial) }
    val s by vm.state.collectAsStateWithLifecycle()
    val field = remember { TextFieldState() }
    val focus = remember { FocusRequester() }
    val colors = MaelTheme.colors
    val mailboxes by produceState(emptyList<Mailbox>()) { container.mail.mailboxes.collect { value = it } }
    val accounts by produceState(emptyList<Account>()) { container.mail.accounts.collect { value = it } }
    val own by produceState(emptySet<String>()) { container.mail.ownAddresses.collect { value = it } }
    val prefs by produceState(DevicePrefs()) { container.prefs.prefs.collect { value = it } }

    LaunchedEffect(Unit) {
        field.setTextAndPlaceCursorAtEnd(s.text)
        if (initial.isBlank()) focus.requestFocus()
    }
    // Typing: finished operators become chips, the rest is searched after a pause.
    LaunchedEffect(vm) {
        snapshotFlow { field.text.toString() }.collect { raw ->
            if (raw == vm.state.value.text) return@collect
            val keep = vm.onText(raw)
            if (keep != raw) field.setTextAndPlaceCursorAtEnd(keep)
        }
    }

    val text = s.text
    val opAt = operatorAt(text)
    val nameAt = if (opAt == null) operatorNameAt(text) else null
    val now = remember { System.currentTimeMillis() }

    /** Replaces the word being typed with [token] and a space (which turns it into a chip). */
    fun complete(start: Int, token: String, space: Boolean = true) {
        field.setTextAndPlaceCursorAtEnd(text.substring(0, start) + token + if (space) " " else "")
    }

    val suggestions: List<Suggestion> = when {
        opAt != null && (opAt.op == "from" || opAt.op == "to") ->
            s.contacts.map { c ->
                val v = c.email
                Suggestion(c.name ?: c.email, if (c.name != null) c.email else null, MaelIcons.User) { complete(opAt.start, "${opAt.neg}${opAt.op}:$v") }
            }
        opAt != null ->
            valueSuggestions(opAt.op, opAt.q, mailboxes, accounts, now, opAt.neg).map { v ->
                Suggestion(v.label, v.sub, MaelIcons.Search) { complete(opAt.start, v.token) }
            }
        nameAt != null ->
            operatorNames(nameAt.first).map { o ->
                Suggestion(o.token, o.hint, MaelIcons.Search) { complete(nameAt.second, o.token, space = false) }
            }
        text.isBlank() && s.chips.isEmpty() ->
            s.recents.map { r ->
                Suggestion(r, null, MaelIcons.Clock) { field.setTextAndPlaceCursorAtEnd(vm.setQuery(r)); }
            }
        else -> emptyList()
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().imePadding()) {
        Row(
            Modifier.fillMaxWidth().height(68.dp).padding(start = MaelSpacing.space2, end = MaelSpacing.space4),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        ) {
            IconButton(MaelIcons.ChevronLeft, "Back", onClick = onBack)
            TextField(
                state = field,
                label = null,
                placeholder = if (s.chips.isEmpty()) "from:ann has:attachment after:2026-01-01" else "",
                modifier = Modifier.weight(1f).focusRequester(focus).semantics { contentDescription = "Search mail" },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                onKeyboardAction = KeyboardActionHandler { vm.runNow() },
                trailing = {
                    if (text.isNotEmpty() || s.chips.isNotEmpty()) {
                        IconButton(MaelIcons.X, "Clear search", onClick = {
                            field.clearText()
                            s.chips.forEach(vm::removeChip)
                        }, iconSize = 16.dp)
                    }
                },
            )
        }
        if (title.isNotEmpty()) {
            Text(
                title,
                style = MaelTheme.type.label,
                color = MaelTheme.colors.inkMuted,
                modifier = Modifier.padding(horizontal = MaelSpacing.space5).padding(bottom = MaelSpacing.space1),
            )
        }
        if (s.chips.isNotEmpty()) {
            FlowRow(
                Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space4),
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
                verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
            ) {
                s.chips.forEach { OperatorChip(it) { vm.removeChip(it) } }
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val q = s.query.trim()
            when {
                q.isEmpty() && suggestions.isEmpty() -> EmptyState("Search every account. Try from:, has:attachment, is:unread or after:2026-01-01.")
                s.failed -> EmptyState("The search failed. Check the connection and try again.")
                else -> Results(vm, s, sort, group, mailboxes, own, prefs, container, onOpenThread)
            }
            if (suggestions.isNotEmpty()) {
                Column(
                    Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3).popSurface(colors).padding(MaelSpacing.space1),
                ) {
                    suggestions.take(8).forEach { sg ->
                        MenuItem(
                            text = sg.label,
                            onClick = sg.onPick,
                            icon = sg.icon,
                            trailing = if (sg.sub != null) {
                                { Text(sg.sub, style = MaelTheme.type.caption, color = colors.inkSubtle, maxLines = 1) }
                            } else {
                                null
                            },
                        )
                    }
                }
            }
        }
    }
}

private class Suggestion(val label: String, val sub: String?, val icon: androidx.compose.ui.graphics.vector.ImageVector, val onPick: () -> Unit)

/** A finished operator (web `.chip`): its words, and a 44dp-tall target to remove it. */
@Composable
private fun OperatorChip(token: String, onRemove: () -> Unit) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Row(
        Modifier
            .defaultMinSize(minHeight = 28.dp)
            .clip(shape)
            .background(colors.activeFill, shape)
            .clickable(onClickLabel = "Remove", onClick = onRemove)
            .semantics { contentDescription = "Filter ${chipLabel(token)}. Tap to remove." }
            .padding(start = MaelSpacing.space3, end = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(chipLabel(token), style = MaelTheme.type.label, color = colors.accentInk, maxLines = 1)
        Icon(MaelIcons.X, size = 14.dp, tint = colors.inkSubtle)
    }
}

@Composable
private fun Results(
    vm: SearchViewModel,
    s: SearchState,
    sort: String,
    group: String,
    mailboxes: List<Mailbox>,
    own: Set<String>,
    prefs: DevicePrefs,
    container: AppContainer,
    onOpen: (String) -> Unit,
) {
    val colors = MaelTheme.colors
    val accounts by produceState(emptyList<Account>()) { container.mail.accounts.collect { value = it } }
    val colorOf = if (accounts.size > 1) accounts.associate { it.id to it.color } else emptyMap()
    val list = rememberLazyListState()
    LazyColumn(
        state = list,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = MaelSpacing.space2, end = MaelSpacing.space2, bottom = MaelSpacing.space8),
    ) {
        if (s.loading && s.results.isEmpty()) {
            item("loading") { Note("Searching…") }
        }
        if (s.answered && !s.loading && s.results.isEmpty()) {
            item("none") { Note("Nothing matches. Searching older mail may help.") }
        }
        val entries = remember(s.results, sort, group, mailboxes) {
            val sorted = when (sort) {
                "DateAsc" -> s.results.sortedBy { it.lastDate }
                "UnreadFirst" -> s.results.sortedWith(compareByDescending<app.mael.data.proto.ThreadSummary> { it.unread }.thenByDescending { it.lastDate })
                else -> s.results
            }
            val by = app.mael.data.proto.ViewGroup.entries.firstOrNull { it.name == group } ?: app.mael.data.proto.ViewGroup.None
            buildGroupedEntries(sorted, by, mailboxes.associateBy { it.id })
        }
        items(entries, key = { it.key }) { e ->
            when (e) {
                is Entry.Day -> DayRow(e)
                is Entry.Thread -> MessageRow(
                    thread = e.thread,
                    density = prefs.density,
                    own = own,
                    accountColor = colorOf[e.thread.accountId]?.let { colors.account(it - 1) },
                    selected = false,
                    onClick = { vm.opened(); onOpen(e.thread.id) },
                    onLongClick = {},
                    modifier = Modifier.sharedThread(e.thread.id),
                )
                else -> Unit
            }
        }
        if (s.answered || s.results.isNotEmpty()) {
            item("foot") {
                Column(
                    Modifier.fillMaxWidth().padding(MaelSpacing.space3),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
                ) {
                    if (s.more) {
                        Button("Show more", onClick = vm::more, variant = ButtonVariant.Ghost, size = ButtonSize.Sm, loading = s.loadingMore)
                    }
                    Button("Search older mail on the provider", onClick = vm::searchProviders, variant = ButtonVariant.Ghost, size = ButtonSize.Sm, loading = s.remoteBusy)
                    s.remoteNote?.let { Text(it, style = MaelTheme.type.caption, color = colors.inkSubtle, textAlign = androidx.compose.ui.text.style.TextAlign.Center) }
                }
            }
        }
    }
}

@Composable
private fun Note(text: String) {
    Text(
        text,
        style = MaelTheme.type.body,
        color = MaelTheme.colors.inkMuted,
        modifier = Modifier.fillMaxWidth().padding(MaelSpacing.space5),
    )
}
