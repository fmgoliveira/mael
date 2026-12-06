package app.mael.ui.inbox

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.AppContainer
import app.mael.data.mail.Undoable
import app.mael.data.proto.Account
import app.mael.data.proto.Category
import app.mael.data.proto.ThreadSummary
import app.mael.data.settings.DevicePrefs
import app.mael.data.settings.SyncedSettings
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

/** Everything the inbox draws. */
data class InboxState(
    val loaded: Boolean = false,
    val view: String = ALL_INBOXES,
    val entries: List<Entry> = emptyList(),
    val threads: Map<String, ThreadSummary> = emptyMap(),
    val accounts: List<Account> = emptyList(),
    val own: Set<String> = emptySet(),
    val prefs: DevicePrefs = DevicePrefs(),
    val settings: SyncedSettings = SyncedSettings(),
    val tab: Category = Category.People,
    val selected: Set<String> = emptySet(),
) {
    /** Account colour by id, shown only in unified views with more than one account. */
    val accountColors: Map<String, Int> get() =
        if (accounts.size > 1 && view == ALL_INBOXES) accounts.associate { it.id to it.color } else emptyMap()

    val title: String get() =
        if (view == ALL_INBOXES) "Inbox" else accounts.firstOrNull { "account:${it.id}" == view }?.name ?: "Inbox"
}

const val ALL_INBOXES = "all_inboxes"

@OptIn(ExperimentalCoroutinesApi::class)
class InboxViewModel(private val c: AppContainer) : ViewModel() {
    private val view = MutableStateFlow(ALL_INBOXES)
    private val tab = MutableStateFlow(Category.People)
    private val selected = MutableStateFlow<Set<String>>(emptySet())

    /** Toasts with Undo. */
    val toasts = MutableSharedFlow<Undoable>(extraBufferCapacity = 4)

    /** Failed ops from the queue, as plain messages. */
    val errors = c.queue.failures.map { "Couldn't apply that change: ${it.reason}" }

    val refreshing: StateFlow<Boolean> = c.engine.syncing
    val offline: StateFlow<Boolean> = combine(c.engine.online, c.queue.offline) { online, queued -> !online || queued }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    /** The unified inbox, or one account's part of it. */
    private val threads = view.flatMapLatest { v ->
        c.mail.view(ALL_INBOXES).map { list -> if (v == ALL_INBOXES) list else list.filter { "account:${it.accountId}" == v } }
    }

    val state: StateFlow<InboxState> = combine(
        combine(view, threads, tab, selected, ::Quad),
        c.mail.accounts,
        c.mail.ownAddresses,
        c.prefs.prefs,
        c.mail.settings,
    ) { q, accounts, own, prefs, settings ->
        val (v, list, t, sel) = q
        val options = SmartOptions(settings.smartInbox, settings.collapsedGroups, settings.hiddenGroups, t)
        InboxState(
            loaded = true,
            view = v,
            entries = buildEntries(list, options),
            threads = list.associateBy { it.id },
            accounts = accounts,
            own = own,
            prefs = prefs,
            settings = settings,
            tab = t,
            selected = sel.filterTo(HashSet()) { id -> list.any { it.id == id } },
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), InboxState())

    private data class Quad(val a: String, val b: List<ThreadSummary>, val c: Category, val d: Set<String>)

    fun setView(v: String) {
        view.value = v
        selected.value = emptySet()
    }

    fun setTab(t: Category) {
        tab.value = t
    }

    fun refresh() {
        viewModelScope.launch { c.engine.syncNow() }
    }

    fun toggleSelect(id: String) = selected.update { if (id in it) it - id else it + id }
    fun clearSelection() {
        selected.value = emptySet()
    }

    private fun targets(ids: Collection<String>) = ids.mapNotNull { state.value.threads[it] }

    /** Runs a list action on [ids] (a swipe or the selection bar). Snooze needs [until]. */
    fun act(action: SwipeAction, ids: Collection<String>, until: Pair<Long, String>? = null) {
        val ts = targets(ids)
        if (ts.isEmpty()) return
        viewModelScope.launch {
            val undo = when (action) {
                SwipeAction.Done -> c.actions.done(ts)
                SwipeAction.Delete -> c.actions.trash(ts)
                SwipeAction.Pin -> c.actions.pin(ts).let { null }
                SwipeAction.MarkRead -> c.actions.markRead(ts).let { null }
                SwipeAction.Snooze -> until?.let { (at, label) -> c.actions.snooze(ts, at, label) }
                SwipeAction.None -> null
            }
            selected.value = emptySet()
            undo?.let { toasts.tryEmit(it) }
        }
    }

    fun undo(u: Undoable) {
        viewModelScope.launch { c.actions.undo(u) }
    }

    /** Folds or unfolds a Smart Inbox bundle (synced `collapsedGroups`). */
    fun toggleGroup(group: Group) {
        val now = state.value.settings.collapsedGroups
        val next = if (group.key in now) now - group.key else now + group.key
        viewModelScope.launch { c.mail.setSetting("collapsedGroups", JsonArray(next.sorted().map(::JsonPrimitive))) }
    }

    /** "Mark all done" on a bundle. */
    fun doneAll(group: Group) {
        val ids = state.value.threads.values.filter { !it.pinned && it.category == group.category }.map { it.id }
        act(SwipeAction.Done, ids)
    }
}
