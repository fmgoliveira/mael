package app.mael.ui.search

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.AppContainer
import app.mael.data.proto.ContactSuggestion
import app.mael.data.proto.ThreadSummary
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What the search screen draws. */
data class SearchState(
    val chips: List<String> = emptyList(),
    val text: String = "",
    val results: List<ThreadSummary> = emptyList(),
    val loading: Boolean = false,
    val loadingMore: Boolean = false,
    val failed: Boolean = false,
    val more: Boolean = false,
    /** True once a query has been answered (so "nothing found" is not shown before the first answer). */
    val answered: Boolean = false,
    val contacts: List<ContactSuggestion> = emptyList(),
    val recents: List<String> = emptyList(),
    /** Older mail from the providers: idle, running, or a note once finished. */
    val remoteBusy: Boolean = false,
    val remoteNote: String? = null,
) {
    val query: String get() = joinQuery(chips, text)
}

/** Server search (web `search.svelte.ts` + `SearchField`): a newer query makes an older answer irrelevant. */
class SearchViewModel(private val c: AppContainer, initial: String) : ViewModel() {
    private val _state = MutableStateFlow(SearchState(recents = c.recentSearches.list()))
    val state: StateFlow<SearchState> = _state

    private var cursor: String? = null
    private var token = 0
    private var runJob: Job? = null
    private var contactJob: Job? = null

    init {
        if (initial.isNotBlank()) {
            val (chips, text) = splitQuery(initial)
            _state.update { it.copy(chips = chips, text = text) }
            runNow()
        }
    }

    /** The text field changed: a finished operator followed by a space turns into a chip. Returns the text to keep in the field. */
    fun onText(raw: String): String {
        var text = raw
        val (found, rest) = splitQuery(raw)
        if (found.isNotEmpty() && raw.endsWith(" ")) {
            text = if (rest.isEmpty()) "" else "$rest "
            _state.update { it.copy(chips = it.chips + found.filter { f -> f !in it.chips }, text = text) }
        } else {
            _state.update { it.copy(text = raw) }
        }
        loadContacts(text)
        schedule()
        return text
    }

    fun removeChip(chip: String) {
        _state.update { it.copy(chips = it.chips - chip) }
        schedule()
    }

    /** Fills the whole query (a recent search). Returns the text for the field. */
    fun setQuery(q: String): String {
        val (chips, text) = splitQuery(q)
        _state.update { it.copy(chips = chips, text = text) }
        runNow()
        return text
    }

    /** Waits for a pause in typing, then searches. */
    private fun schedule() {
        runJob?.cancel()
        runJob = viewModelScope.launch {
            delay(300)
            run()
        }
    }

    /** Searches at once (the keyboard's search key). */
    fun runNow() {
        runJob?.cancel()
        runJob = viewModelScope.launch { run() }
        val q = _state.value.query
        if (q.isNotBlank()) c.recentSearches.remember(q)
    }

    private suspend fun run() {
        val q = _state.value.query.trim()
        val mine = ++token
        cursor = null
        if (q.isEmpty()) {
            _state.update { it.copy(results = emptyList(), more = false, loading = false, failed = false, answered = false, remoteNote = null, recents = c.recentSearches.list()) }
            return
        }
        _state.update { it.copy(loading = true, remoteNote = null) }
        try {
            val page = c.mail.search(q)
            if (mine != token) return
            cursor = page.nextCursor
            _state.update { it.copy(results = page.threads, more = page.nextCursor != null, failed = false, answered = true, loading = false) }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (_: Exception) {
            if (mine == token) _state.update { it.copy(failed = true, loading = false) }
        }
    }

    /** Appends the next page. */
    fun more() {
        val next = cursor ?: return
        val s = _state.value
        if (s.loading || s.loadingMore) return
        val mine = token
        _state.update { it.copy(loadingMore = true) }
        viewModelScope.launch {
            try {
                val page = c.mail.search(s.query.trim(), next)
                if (mine != token) return@launch
                cursor = page.nextCursor
                _state.update { it.copy(results = it.results + page.threads, more = page.nextCursor != null) }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
                // The button stays; try again.
            } finally {
                _state.update { it.copy(loadingMore = false) }
            }
        }
    }

    /** Asks the mail providers for older matches, then repeats the search over what arrived. */
    fun searchProviders() {
        val q = _state.value.query.trim()
        if (q.isEmpty() || _state.value.remoteBusy) return
        _state.update { it.copy(remoteBusy = true, remoteNote = null) }
        viewModelScope.launch {
            val note = try {
                val r = c.mail.searchProviders(q)
                when {
                    r.failed > 0 && r.imported == 0 -> "The provider could not be searched. Try again later."
                    r.imported == 0 -> "Nothing older found."
                    else -> "${r.imported} older ${if (r.imported == 1) "message" else "messages"} added."
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
                "The provider could not be searched. Try again later."
            }
            _state.update { it.copy(remoteBusy = false, remoteNote = note) }
            run()
            _state.update { it.copy(remoteNote = note) }
        }
    }

    /** Contacts for `from:` and `to:` while one of them is being typed. */
    private fun loadContacts(text: String) {
        contactJob?.cancel()
        val at = operatorAt(text)
        if (at == null || (at.op != "from" && at.op != "to") || at.q.isEmpty()) {
            _state.update { it.copy(contacts = emptyList()) }
            return
        }
        contactJob = viewModelScope.launch {
            delay(150)
            val list = runCatching { c.mail.suggestContacts(at.q) }.getOrDefault(emptyList())
            _state.update { it.copy(contacts = list) }
        }
    }

    /** A thread was opened from the results: keep the search for next time. */
    fun opened() {
        val q = _state.value.query
        if (q.isNotBlank()) c.recentSearches.remember(q)
    }
}
