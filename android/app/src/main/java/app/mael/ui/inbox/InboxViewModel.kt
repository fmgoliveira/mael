package app.mael.ui.inbox

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.AppContainer
import app.mael.data.mail.Undoable
import app.mael.data.mail.newLabelId
import app.mael.data.proto.Account
import app.mael.data.proto.Category
import app.mael.data.proto.Draft
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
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
    /** Every mailbox of every account, for the drawer's folder trees and the label chips. */
    val mailboxes: List<Mailbox> = emptyList(),
    /** Unread (or, for drafts, total) counts shown in the drawer, by view id. */
    val counts: Map<String, Int> = emptyMap(),
    /** Drafts written in Mael, shown above the mail in the Drafts view. */
    val drafts: List<Draft> = emptyList(),
) {
    /** Custom label names of a thread, for its chips. */
    fun labelsOf(t: ThreadSummary): List<String> {
        if (t.labels.isEmpty()) return emptyList()
        val custom = customNames
        // The shared empty list when none is custom, so a row's argument stays the same object.
        return t.labels.mapNotNull { custom[it] }.ifEmpty { emptyList() }
    }

    private val customNames: Map<String, String> by lazy {
        mailboxes.filter { it.role == MailboxRole.Custom }.associate { it.id to it.name.substringAfterLast('/') }
    }

    /** Account colour by id, shown only in unified views with more than one account. */
    val accountColors: Map<String, Int> get() =
        if (accounts.size > 1 && view == ALL_INBOXES) accounts.associate { it.id to it.color } else emptyMap()

    val title: String get() = viewTitle(view, accounts, mailboxes)
}

/** The heading of a view: "Inbox", "Snoozed", an account's name, a folder's name. */
fun viewTitle(view: String, accounts: List<Account>, mailboxes: List<Mailbox>): String {
    val arg = view.substringAfter(':', "")
    return when (view.substringBefore(':')) {
        ALL_INBOXES -> "Inbox"
        "account" -> accounts.firstOrNull { it.id == arg }?.name ?: "Inbox"
        "mailbox" -> mailboxes.firstOrNull { it.id == arg }?.name?.substringAfterLast('/') ?: "Folder"
        "pinned" -> "Pinned"
        "snoozed" -> "Snoozed"
        "new_senders" -> "New senders"
        "drafts" -> "Drafts"
        "sent" -> "Sent"
        "done" -> "Done"
        "spam" -> "Spam"
        "trash" -> "Trash"
        else -> "Inbox"
    }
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

    /** The unified inbox, one account's part of it, or any other view (all from the local cache). */
    private val threads = view.flatMapLatest { v ->
        when {
            v == ALL_INBOXES -> c.mail.view(ALL_INBOXES)
            v.startsWith("account:") -> c.mail.view(ALL_INBOXES).map { list -> list.filter { "account:${it.accountId}" == v } }
            else -> c.mail.view(v)
        }
    }

    /** Drawer counts: unread in the inbox and per account, new senders, drafts. */
    private val counts = combine(c.mail.view(ALL_INBOXES), c.mail.view("new_senders"), c.mail.view("drafts"), c.mail.drafts) { inbox, screened, providerDrafts, own ->
        buildMap {
            put(ALL_INBOXES, inbox.count { it.unread })
            inbox.filter { it.unread }.groupingBy { it.accountId }.eachCount().forEach { (id, n) -> put("account:$id", n) }
            put("new_senders", screened.size)
            put("drafts", providerDrafts.size + own.size)
        }
    }

    /** Bundle rows opened in the list; kept while the screen lives, so new mail does not close one. */
    private val expandedBundles = MutableStateFlow<Set<String>>(emptySet())

    fun toggleBundle(key: String) = expandedBundles.update { if (key in it) it - key else it + key }

    private val folders = combine(c.mail.mailboxes, counts, c.mail.drafts) { mailboxes, counts, drafts -> Triple(mailboxes, counts, drafts) }

    val state: StateFlow<InboxState> = combine(
        combine(view, threads, tab, selected, ::Quad),
        combine(c.mail.accounts, c.mail.ownAddresses, expandedBundles, ::Triple),
        c.prefs.prefs,
        c.mail.settings,
        folders,
    ) { q, (accounts, own, expanded), prefs, settings, (mailboxes, counts, drafts) ->
        val (v, list, t, sel) = q
        // Grouping only makes sense for the unified inbox; every other view is chronological (as on the web).
        val mode = if (v == ALL_INBOXES) settings.smartInbox else SmartInboxMode.Off
        val options = SmartOptions(
            mode, settings.collapsedGroups, settings.hiddenGroups, t,
            dates = v == ALL_INBOXES, bundlesOff = settings.bundlesOff, expandedBundles = expanded,
        )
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
            mailboxes = mailboxes,
            counts = counts,
            drafts = if (v == "drafts") drafts else emptyList(),
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), InboxState())

    private data class Quad(val a: String, val b: List<ThreadSummary>, val c: Category, val d: Set<String>)

    fun setView(v: String) {
        view.value = v
        selected.value = emptySet()
    }

    /** Deletes a draft written in Mael. */
    fun deleteDraft(d: Draft) {
        viewModelScope.launch { c.mail.perform(app.mael.data.proto.Op.DeleteDraft(d.id)) }
    }

    fun setTab(t: Category) {
        tab.value = t
    }

    /** True only while a pull-to-refresh the person started runs; background syncs must not show the pull handle. */
    val pulling = MutableStateFlow(false)

    fun refresh() {
        if (pulling.value) return
        pulling.value = true
        viewModelScope.launch {
            try {
                c.engine.syncNow()
            } finally {
                pulling.value = false
            }
        }
    }

    fun toggleSelect(id: String) = selected.update { if (id in it) it - id else it + id }
    fun clearSelection() {
        selected.value = emptySet()
    }

    /** Saved views and the number of messages waiting to send, for the drawer (fetched when it opens). */
    val views = MutableStateFlow<List<app.mael.data.proto.View>>(emptyList())
    val scheduledCount = MutableStateFlow(0)

    /** Reloads [views] and [scheduledCount]; failures keep what is shown (offline). */
    fun refreshLibrary() {
        viewModelScope.launch { runCatching { c.mail.views() }.onSuccess { views.value = it } }
        viewModelScope.launch { runCatching { c.mail.scheduled() }.onSuccess { scheduledCount.value = it.size } }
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
                // These need a choice first: see [move] and [label].
                SwipeAction.Move, SwipeAction.Label, SwipeAction.None -> null
            }
            selected.value = emptySet()
            undo?.let { toasts.tryEmit(it) }
        }
    }

    /** Moves [ids] to a folder (picked after a swipe or from the selection bar). */
    fun move(ids: Collection<String>, mailboxId: String, name: String) {
        val ts = targets(ids)
        if (ts.isEmpty()) return
        viewModelScope.launch {
            val undo = c.actions.move(ts, mailboxId, name)
            selected.value = emptySet()
            undo?.let { toasts.tryEmit(it) }
        }
    }

    /** Adds or removes one label on [ids]. */
    fun label(ids: Collection<String>, mailboxId: String, remove: Boolean) {
        val ts = targets(ids)
        if (ts.isEmpty()) return
        viewModelScope.launch {
            val undo = if (remove) c.actions.label(ts, emptyList(), listOf(mailboxId)) else c.actions.label(ts, listOf(mailboxId), emptyList())
            selected.value = emptySet()
            undo?.let { toasts.tryEmit(it) }
        }
    }

    /** Creates the label [name] and puts it on [ids]; the selection stays so the sheet can show the tick. */
    fun createLabel(ids: Collection<String>, accountId: String, name: String) {
        val ts = targets(ids)
        viewModelScope.launch { c.actions.createLabel(ts, accountId, name, newLabelId()) }
    }

    /** The threads behind [ids], for the pickers. */
    fun threadsFor(ids: Collection<String>): List<ThreadSummary> = targets(ids)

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
