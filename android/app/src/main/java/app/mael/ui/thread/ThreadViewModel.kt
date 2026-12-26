package app.mael.ui.thread

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.AppContainer
import app.mael.data.mail.Toast
import app.mael.data.mail.Undoable
import app.mael.data.mail.newLabelId
import app.mael.data.net.ApiException
import app.mael.data.net.normalizeServerUrl
import app.mael.data.proto.BundleChoice
import app.mael.data.proto.Draft
import app.mael.data.proto.Message
import app.mael.data.proto.Op
import app.mael.data.proto.MessageBody
import app.mael.data.proto.ThreadSummary
import app.mael.data.settings.MarkReadMode
import app.mael.data.settings.SyncedSettings
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.HttpUrl

/** A message body as the card sees it. */
sealed interface BodyState {
    data object Loading : BodyState
    data class Ready(val body: MessageBody) : BodyState
    data class Failed(val message: String) : BodyState
}

data class ThreadState(
    val loaded: Boolean = false,
    val thread: ThreadSummary? = null,
    val messages: List<Message> = emptyList(),
    /** Replies being written in Mael (saved drafts answering a message of this conversation). */
    val drafts: List<Draft> = emptyList(),
    val own: Set<String> = emptySet(),
    val settings: SyncedSettings = SyncedSettings(),
    /** Per-message override of the default (last or unread messages open). */
    val toggled: Map<String, Boolean> = emptyMap(),
    val bodies: Map<String, BodyState> = emptyMap(),
    /** Messages whose remote images the person allowed this time. */
    val imagesShown: Set<String> = emptySet(),
    /** Per-message dark-mode choice in a dark app: true = dark version, false = original colours. */
    val darkOverride: Map<String, Boolean> = emptyMap(),
) {
    /** Whether styled mail in [m] is shown in its dark version (the per-message choice, else the synced setting). */
    fun darkFor(m: Message): Boolean = darkOverride[m.id] ?: settings.darkMail

    fun isOpen(m: Message, index: Int): Boolean = toggled[m.id] ?: (index == messages.lastIndex || !m.flags.seen)

    fun imagesAllowed(m: Message): Boolean =
        m.id in imagesShown || m.headers.from.any { it.email.lowercase() in settings.trustedImageSenders }

    /** The message a reply answers: the newest that is not a draft. */
    val last: Message? get() = messages.lastOrNull { !it.flags.draft } ?: messages.lastOrNull()
}

class ThreadViewModel(private val c: AppContainer, private val threadId: String) : ViewModel() {
    private val toggled = MutableStateFlow<Map<String, Boolean>>(emptyMap())
    private val bodies = MutableStateFlow<Map<String, BodyState>>(emptyMap())
    private val imagesShown = MutableStateFlow<Set<String>>(emptySet())
    private val darkOverride = MutableStateFlow<Map<String, Boolean>>(emptyMap())
    private val refreshed = MutableStateFlow(false)
    private var markReadJob: Job? = null

    val state: StateFlow<ThreadState> = combine(
        combine(
            c.mail.thread(threadId),
            combine(c.mail.messages(threadId), c.mail.mailboxes) { ms, boxes ->
                conversationMessages(ms.sortedBy { m -> m.headers.date }, boxes)
            },
            refreshed,
            ::Triple,
        ),
        combine(c.mail.ownAddresses, c.mail.drafts, ::Pair),
        c.mail.settings,
        combine(toggled, bodies, imagesShown, darkOverride) { tg, bd, img, dk -> Quad(tg, bd, img, dk) },
    ) { (thread, messages, done), (own, drafts), settings, (tg, bd, img, dk) ->
        ThreadState(
            loaded = done || messages.isNotEmpty(),
            thread = thread,
            messages = messages,
            drafts = if (messages.isEmpty()) emptyList() else messages.mapTo(HashSet()) { it.id }.let { ids -> drafts.filter { it.inReplyTo in ids } },
            own = own,
            settings = settings,
            toggled = tg,
            bodies = bd,
            imagesShown = img,
            darkOverride = dk,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), ThreadState())

    /** The signed-in server, the base of reader pages. */
    suspend fun server(): HttpUrl? = c.auth.session.first()?.serverUrl?.let(::normalizeServerUrl)

    init {
        // Opened: its new-mail notification has done its job.
        c.notifier.cancel(threadId)
        viewModelScope.launch {
            runCatching { c.mail.refreshThread(threadId) }
            refreshed.value = true
        }
        // Mark read on open, following the synced setting.
        markReadJob = viewModelScope.launch {
            val t = c.mail.thread(threadId).first { it != null } ?: return@launch
            val mode = c.mail.settings.first().markRead
            if (!t.unread || mode == MarkReadMode.Manual) return@launch
            if (mode == MarkReadMode.Delay) delay(1_000)
            c.actions.markRead(listOf(t), read = true)
        }
    }

    fun toggle(m: Message, index: Int) {
        val open = state.value.isOpen(m, index)
        toggled.update { it + (m.id to !open) }
    }

    /** Loads a body once (cache first); a failed load can be retried. */
    fun loadBody(id: String) {
        val now = bodies.value[id]
        if (now is BodyState.Ready || now is BodyState.Loading) return
        bodies.update { it + (id to BodyState.Loading) }
        viewModelScope.launch {
            val next = try {
                BodyState.Ready(c.mail.body(id))
            } catch (e: ApiException) {
                BodyState.Failed(e.error?.message ?: "Couldn't load this message.")
            } catch (_: Exception) {
                BodyState.Failed("Couldn't load this message. Check your connection.")
            }
            bodies.update { it + (id to next) }
        }
    }

    /** Answers the invitation in message [id]; the card shows the answer from the updated body. Throws on failure. */
    suspend fun rsvp(id: String, response: app.mael.data.proto.RsvpResponse) {
        c.mail.rsvp(id, response)
        bodies.update { all ->
            val b = (all[id] as? BodyState.Ready)?.body ?: return@update all
            val inv = b.invite ?: return@update all
            all + (id to BodyState.Ready(b.copy(invite = inv.copy(myStatus = response))))
        }
    }

    fun showImages(id: String) = imagesShown.update { it + id }

    /** Takes back what a toast offers to undo (a reply sent from here, within its undo window). */
    fun undo(u: Undoable) {
        viewModelScope.launch { c.actions.undo(u) }
    }

    /** Flips one message between its dark version and its original colours. */
    /** Throws away a draft that sits in this conversation (it goes to the trash on the provider). */
    fun discardDraft(m: Message) {
        viewModelScope.launch { c.mail.perform(Op.DiscardDraftMessage(m.threadId, m.id)) }
    }

    /** Deletes a Mael draft of this conversation. */
    fun deleteDraft(d: Draft) {
        viewModelScope.launch { c.mail.perform(Op.DeleteDraft(d.id)) }
    }

    fun toggleDark(m: Message) = darkOverride.update { it + (m.id to !state.value.darkFor(m)) }

    private data class Quad(
        val toggled: Map<String, Boolean>,
        val bodies: Map<String, BodyState>,
        val images: Set<String>,
        val dark: Map<String, Boolean>,
    )

    /** Always show remote images from this sender (synced `trustedImageSenders`). */
    fun trustSender(email: String) {
        val next = state.value.settings.trustedImageSenders + email.lowercase()
        viewModelScope.launch { c.mail.setSetting("trustedImageSenders", JsonArray(next.sorted().map(::JsonPrimitive))) }
    }

    /** Stop phishing warnings for this sender on every device (they are cleared by the server). */
    fun trustSenderWarnings(email: String) {
        viewModelScope.launch { c.mail.perform(Op.TrustSender(email)) }
    }

    /** Chooses how this sender is bundled in the inbox (never, always in a bundle, or automatic). */
    fun setBundle(email: String, choice: BundleChoice) {
        viewModelScope.launch { c.mail.perform(Op.SetBundle(email, choice)) }
    }

    /** Saves the private note (empty removes it). Queued, so it also works offline. */
    fun setNote(text: String) {
        viewModelScope.launch { c.mail.perform(Op.SetNote(threadId, text)) }
    }

    private fun current(): List<ThreadSummary> = listOfNotNull(state.value.thread)

    /** Actions that take the thread out of view: the Undo toast is handed to the inbox. */
    fun leaveWith(action: suspend (List<ThreadSummary>) -> Undoable?, then: () -> Unit) {
        val ts = current()
        if (ts.isEmpty()) return
        viewModelScope.launch {
            action(ts)?.let { c.pendingToast.value = Toast(it.message, it) }
            then()
        }
    }

    fun done(then: () -> Unit) = leaveWith(c.actions::done, then)
    fun trash(then: () -> Unit) = leaveWith(c.actions::trash, then)
    fun snooze(at: Long, label: String, then: () -> Unit) = leaveWith({ c.actions.snooze(it, at, label) }, then)

    /** Moves the conversation to [mailboxId] and leaves it (Undo on the inbox). */
    fun move(mailboxId: String, name: String, then: () -> Unit) = leaveWith({ c.actions.move(it, mailboxId, name) }, then)

    /** Adds or removes one label; the conversation stays open. */
    fun label(mailboxId: String, remove: Boolean) {
        viewModelScope.launch {
            if (remove) c.actions.label(current(), emptyList(), listOf(mailboxId)) else c.actions.label(current(), listOf(mailboxId), emptyList())
        }
    }

    /** Creates the label [name] and puts it on the conversation. */
    fun createLabel(accountId: String, name: String) {
        viewModelScope.launch { c.actions.createLabel(current(), accountId, name, newLabelId()) }
    }

    fun pin() {
        viewModelScope.launch { c.actions.pin(current()) }
    }

    fun markUnread(then: () -> Unit) {
        markReadJob?.cancel()
        viewModelScope.launch {
            c.actions.markRead(current(), read = false)
            then()
        }
    }
}
