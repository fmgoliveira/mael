package app.mael.ui.composer

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.AppContainer
import app.mael.data.mail.Toast
import app.mael.data.mail.Undoable
import app.mael.data.net.ApiException
import app.mael.data.proto.Address
import app.mael.data.proto.ComposeCheckRequest
import app.mael.data.proto.ComposeCheckResponse
import app.mael.data.proto.ComposeKind
import app.mael.data.proto.ShareCreate
import app.mael.data.proto.ShareCreated
import app.mael.data.proto.TrustRecipient
import kotlinx.coroutines.withTimeoutOrNull
import app.mael.data.proto.Draft
import app.mael.data.proto.DraftAttachment
import app.mael.data.proto.DraftList
import app.mael.data.proto.Identity
import app.mael.data.proto.Message
import app.mael.data.proto.Op
import app.mael.data.proto.ReplyIdentity
import app.mael.data.proto.Signature
import app.mael.data.proto.Template
import app.mael.data.reader.escapeHtml
import app.mael.data.settings.SyncedSettings
import app.mael.ui.settings.say
import app.mael.ui.format.whenText
import app.mael.ui.nav.Routes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.UUID
import okhttp3.OkHttpClient

/** Largest file the server takes (server `MAX_UPLOAD`). */
private const val MAX_UPLOAD = 30L * 1024 * 1024

/** Edits settle for this long before the draft is saved (as on the web). */
private const val AUTOSAVE_MS = 2_000L

enum class SaveStatus { Idle, Saving, Saved }

/** What the pre-send checks found for a message that has not been queued yet. */
data class PendingSend(val findings: List<Finding>, val at: Long?)

/** A template and the blanks the person has to answer before it is inserted. */
data class TemplateFill(val template: Template, val blanks: List<Blank>)

data class ComposerState(
    val loading: Boolean = true,
    val title: String = "New message",
    val identities: List<Identity> = emptyList(),
    val identityId: String = "",
    val showCc: Boolean = false,
    val showBcc: Boolean = false,
    val attachments: List<DraftAttachment> = emptyList(),
    val uploading: Int = 0,
    val status: SaveStatus = SaveStatus.Idle,
    val sending: Boolean = false,
    /** Why the message cannot go yet, shown when the person tries. */
    val problem: String? = null,
    /** The signature in the message (null: none) and the ones to choose from. */
    val signatureId: String? = null,
    val signatures: List<Signature> = emptyList(),
    val templates: List<Template> = emptyList(),
    /** Remind me if nobody answers within this many days (null: no reminder). */
    val remindDays: Int? = null,
    /** A template waiting for its blanks to be filled in. */
    val templateFill: TemplateFill? = null,
    /** Findings of the pre-send checks, waiting for "Go back" or "Send anyway". */
    val preSend: PendingSend? = null,
    /** Files that went out as download links from this message (their block is in the body). */
    val links: List<LinkedFile> = emptyList(),
    /** Expiry chosen for the next link, in days, and the size above which a link is offered. */
    val linkDays: Int = 14,
    val shareThresholdMb: Int = 20,
    /** The person said no to the "send as link" suggestion. */
    val linkDeclined: Boolean = false,
) {
    val identity: Identity? get() = identities.firstOrNull { it.id == identityId }
}

/**
 * One message being written (port of web `compose.svelte.ts`): native fields here, the body in the shared
 * editor bundle (see [EditorBridge]). Drafts autosave through the op queue, so they work offline too.
 */
class ComposerViewModel(private val c: AppContainer, private val route: Routes.Composer) : ViewModel() {
    val bridge = EditorBridge()

    /** Puts a line of text and a bullet list at the cursor ("Insert availability"). */
    fun insertList(lead: String, items: List<String>) {
        viewModelScope.launch {
            if (!bridge.insertList(lead, items)) notices.tryEmit("Could not insert the times.")
        }
    }
    val to = TextFieldState()
    val cc = TextFieldState()
    val bcc = TextFieldState()
    val subject = TextFieldState()

    /** People from the synced threads, for recipient suggestions. */
    val contacts: StateFlow<List<Contact>> = combine(c.mail.threads, c.mail.ownAddresses, ::buildContacts)
        .flowOn(Dispatchers.Default)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** People matching the `@query` being typed in the body (empty when none is being typed). */
    val mentionResults: StateFlow<List<Contact>> = combine(bridge.mention, contacts) { q, all ->
        if (q.isNullOrEmpty()) emptyList() else suggest(all, q, emptySet(), 5)
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** Writes the mention into the body and adds the person to To (unless they are already a recipient). */
    fun pickMention(person: Contact) {
        viewModelScope.launch {
            if (!bridge.insertMention(person.name, person.email)) return@launch
            val have = (parseAddresses(to.text.toString()).first + parseAddresses(cc.text.toString()).first + parseAddresses(bcc.text.toString()).first)
                .map { it.email.lowercase() }
            if (person.email.lowercase() in have) return@launch
            val (done, typed) = splitRecipients(to.text.toString())
            to.setTextAndPlaceCursorAtEnd(joinRecipients(done + formatAddresses(listOf(person.address)), typed))
        }
    }

    private val _state = MutableStateFlow(ComposerState())
    val state: StateFlow<ComposerState> = _state

    /** Fetches the pictures of the person's own signature and text for the editor (no account credentials). */
    val pictures: OkHttpClient get() = c.baseHttp

    /** One-off messages for this screen (upload failures). */
    val notices = MutableSharedFlow<String>(extraBufferCapacity = 4)

    private val draftId = route.draftId ?: UUID.randomUUID().toString()
    private var inReplyTo: String? = null

    /** The message being forwarded (not saved in the draft: only the pre-send check needs it). */
    private var forwardOf: String? = null
    private var quote: String? = null
    private var signatureId: String? = null
    private var signatureHtml = ""
    private var editorHtml = ""
    private var editorEmpty = true
    private var built = false
    private var touched = false
    private var persisted = route.draftId != null

    /** A draft message held by the provider that this composer took over; discarded once the copy is saved. */
    private var sourceDraft: Pair<String, String>? = null
    private var dark = false
    private var autosave: Job? = null
    private var settings = SyncedSettings()

    init {
        viewModelScope.launch {
            settings = c.mail.settings.first()
            _state.update { it.copy(linkDays = settings.shareExpiryDays, shareThresholdMb = settings.shareThresholdMb) }
            build()
            built = true
            seed()
            _state.update { it.copy(loading = false) }
            // Field edits (after the initial fill) count as changes.
            merge(
                snapshotFlow { to.text.toString() }.drop(1),
                snapshotFlow { cc.text.toString() }.drop(1),
                snapshotFlow { bcc.text.toString() }.drop(1),
                snapshotFlow { subject.text.toString() }.drop(1),
            ).collect { changed() }
        }
        viewModelScope.launch { bridge.readies.collect { if (built) seed() } }
        // The signature's text was edited in place: it stays the chosen one, with its new text for this message.
        viewModelScope.launch {
            bridge.signatureEdits.collect { e ->
                if (e.id != signatureId || e.html == signatureHtml) return@collect
                signatureHtml = e.html
                changed()
            }
        }
        viewModelScope.launch { c.mail.signatures.collect { list -> _state.update { it.copy(signatures = list) } } }
        viewModelScope.launch {
            runCatching { c.settingsApi.templates() }.onSuccess { list -> _state.update { it.copy(templates = list) } }
        }
        viewModelScope.launch {
            bridge.changes.collect { e ->
                editorEmpty = e.empty
                editorHtml = bridge.getHtml()
                changed()
            }
        }
    }

    /** The app theme, for the editor page. */
    fun setDark(value: Boolean) {
        if (dark == value) return
        dark = value
        viewModelScope.launch { bridge.setTheme(value) }
    }

    /** Fills a fresh editor page (first load, or a new WebView after rotation). */
    private suspend fun seed() {
        bridge.setTheme(dark)
        bridge.setHtml(editorHtml)
        bridge.insertSignature(signatureId, signatureHtml)
        bridge.setQuote(quote)
    }

    private suspend fun build() {
        val identities = c.mail.identities.first().filter { !it.hidden }
        _state.update { it.copy(identities = identities) }
        val kind = ReplyKind.from(route.mode)
        when {
            route.mode == "draft" && route.draftId != null -> openDraft(route.draftId)
            route.mode == "draft_message" && route.threadId != null && route.messageId != null ->
                openDraftMessage(route.threadId, route.messageId, identities)
            kind != null && route.threadId != null -> openReply(kind, identities)
            else -> openNew(identities)
        }
    }

    private suspend fun openNew(identities: List<Identity>) {
        setIdentity(pickIdentity(identities, null, null)?.id.orEmpty(), reply = false, initial = true)
        fill(to, parseAddresses(route.to.orEmpty()).first)
        fill(cc, parseAddresses(route.cc.orEmpty()).first)
        fill(bcc, parseAddresses(route.bcc.orEmpty()).first)
        _state.update { it.copy(showCc = cc.text.isNotEmpty(), showBcc = bcc.text.isNotEmpty()) }
        route.subject?.let { subject.setTextAndPlaceCursorAtEnd(it) }
        route.body?.let { editorHtml = plainToHtml(it); editorEmpty = it.isBlank() }
        if (!route.subject.isNullOrBlank() || !route.body.isNullOrBlank()) touched = true
    }

    private suspend fun openDraft(id: String) {
        val d = runCatching { c.api.get("drafts", DraftList.serializer()).drafts.firstOrNull { it.id == id } }.getOrNull()
        if (d == null) {
            notices.tryEmit("That draft is no longer there.")
            openNew(_state.value.identities)
            return
        }
        val split = bridge.extractSignature(d.bodyHtml)
        signatureId = split.id
        signatureHtml = split.html
        _state.update { it.copy(signatureId = split.id) }
        editorHtml = split.rest
        editorEmpty = split.rest.isBlank()
        inReplyTo = d.inReplyTo
        fill(to, d.to)
        fill(cc, d.cc)
        fill(bcc, d.bcc)
        subject.setTextAndPlaceCursorAtEnd(d.subject)
        _state.update {
            it.copy(identityId = d.identityId, attachments = d.attachments, showCc = d.cc.isNotEmpty(), showBcc = d.bcc.isNotEmpty(), title = "Draft")
        }
    }

    /**
     * Takes over a draft that the provider holds (written in another mail app). It becomes a Mael draft on the
     * first save; until then the original stays where it is, so leaving without a change loses nothing.
     */
    private suspend fun openDraftMessage(threadId: String, messageId: String, identities: List<Identity>) {
        val messages = c.mail.messages(threadId).first()
        val m = messages.firstOrNull { it.id == messageId && it.flags.draft }
        if (m == null) {
            notices.tryEmit("That draft is no longer there.")
            openNew(identities)
            return
        }
        val body = try {
            c.mail.body(m.id)
        } catch (_: Exception) {
            notices.tryEmit("Couldn't load the draft. Check your connection.")
            openNew(identities)
            return
        }
        val from = m.headers.from.firstOrNull()?.email?.lowercase()
        val identity = identities.firstOrNull { it.accountId == m.accountId && it.email.lowercase() == from }
            ?: pickIdentity(identities, m, m.accountId)
        val split = bridge.extractSignature(body.html ?: plainToHtml(body.text.orEmpty()))
        signatureId = split.id
        signatureHtml = split.html
        editorHtml = split.rest
        editorEmpty = split.rest.isBlank()
        m.headers.inReplyTo?.let { ref -> inReplyTo = messages.firstOrNull { it.headers.messageId == ref }?.id }
        fill(to, m.headers.to)
        fill(cc, m.headers.cc)
        fill(bcc, m.headers.bcc)
        subject.setTextAndPlaceCursorAtEnd(m.headers.subject)
        _state.update {
            it.copy(
                identityId = identity?.id.orEmpty(),
                signatureId = split.id,
                showCc = m.headers.cc.isNotEmpty(),
                showBcc = m.headers.bcc.isNotEmpty(),
                title = "Draft",
            )
        }
        sourceDraft = threadId to messageId
    }

    /** Once the Mael copy exists, the provider's own draft goes to the trash (once). */
    private suspend fun releaseSource() {
        val (thread, message) = sourceDraft ?: return
        sourceDraft = null
        c.mail.perform(Op.DiscardDraftMessage(thread, message))
    }

    private suspend fun openReply(kind: ReplyKind, identities: List<Identity>) {
        val messages = c.mail.messages(route.threadId!!).first()
        val m: Message? = messages.firstOrNull { it.id == route.messageId } ?: messages.maxByOrNull { it.headers.date }
        if (m == null) {
            notices.tryEmit("Couldn't load the message to answer.")
            openNew(identities)
            return
        }
        var identity = pickIdentity(identities, m, m.accountId)
        runCatching { c.api.get("messages/${m.id}/reply-identity", ReplyIdentity.serializer()) }
            .getOrNull()?.let { r -> identities.firstOrNull { it.id == r.identityId }?.let { identity = it } }
        setIdentity(identity?.id.orEmpty(), reply = kind != ReplyKind.Forward, initial = true)
        subject.setTextAndPlaceCursorAtEnd(prefixedSubject(m.headers.subject, kind))
        if (kind != ReplyKind.Forward) {
            val (t, cc2) = replyRecipients(m, kind, c.mail.ownAddresses.first())
            fill(to, t)
            fill(cc, cc2)
            _state.update { it.copy(showCc = cc2.isNotEmpty()) }
            inReplyTo = m.id
        } else {
            forwardOf = m.id
        }
        quote = try {
            val body = c.mail.body(m.id)
            bridge.quote(m, body.html, body.text, kind)
        } catch (_: Exception) {
            bridge.quote(m, null, m.snippet, kind)
        }
        _state.update {
            it.copy(title = when (kind) { ReplyKind.Forward -> "Forward"; ReplyKind.ReplyAll -> "Reply all"; ReplyKind.Reply -> "Reply" })
        }
    }

    private fun fill(field: TextFieldState, list: List<Address>) = field.setTextAndPlaceCursorAtEnd(formatAddresses(list))

    private suspend fun signatureOf(id: String?): String =
        id?.let { sid -> c.mail.signatures.first().firstOrNull { it.id == sid }?.html }.orEmpty()

    /** Changes the From identity; the signature follows when it was the old identity's default. */
    fun chooseIdentity(id: String) {
        viewModelScope.launch {
            setIdentity(id, reply = inReplyTo != null, initial = false)
            bridge.insertSignature(signatureId, signatureHtml)
            changed()
        }
    }

    private suspend fun setIdentity(id: String, reply: Boolean, initial: Boolean) {
        val identities = _state.value.identities
        fun defaultOf(identityId: String) = identities.firstOrNull { it.id == identityId }
            ?.let { if (reply) it.signatureReply else it.signatureNew }
        val wasDefault = initial || signatureId == null || signatureId == defaultOf(_state.value.identityId)
        _state.update { it.copy(identityId = id) }
        if (wasDefault) {
            signatureId = defaultOf(id)
            signatureHtml = signatureOf(signatureId)
            _state.update { it.copy(signatureId = signatureId) }
        }
    }

    /** Puts another signature in the message, or none. */
    fun chooseSignature(id: String?) {
        viewModelScope.launch {
            signatureId = id
            signatureHtml = signatureOf(id)
            _state.update { it.copy(signatureId = id) }
            bridge.insertSignature(signatureId, signatureHtml)
            changed()
        }
    }

    private fun templateContext(): VarContext {
        val me = _state.value.identity
        return VarContext(
            to = recipients(to).first.firstOrNull(),
            me = me?.let { Address(it.name, it.email) },
            subject = subject.text.toString(),
        )
    }

    /**
     * Adds a template's text after what is written; its subject when there is none. Blanks the variables
     * cannot answer (`{{?label}}`, an unknown recipient) open the fill dialog first.
     */
    fun applyTemplate(id: String) {
        val t = _state.value.templates.firstOrNull { it.id == id } ?: return
        val texts = listOfNotNull(t.subject.takeIf { subject.text.isBlank() }, t.html)
        val blanks = blanksFor(texts, templateContext())
        if (blanks.isEmpty()) insertTemplate(t, emptyMap()) else _state.update { it.copy(templateFill = TemplateFill(t, blanks)) }
    }

    fun cancelTemplateFill() = _state.update { it.copy(templateFill = null) }

    /** Inserts the template with the answers to its blanks. */
    fun insertTemplate(t: Template, values: Map<String, String>) {
        _state.update { it.copy(templateFill = null) }
        viewModelScope.launch {
            val ctx = templateContext()
            editorHtml = bridge.getHtml() + resolveTemplate(t.html, ctx, values, html = true)
            editorEmpty = editorHtml.isBlank()
            bridge.setHtml(editorHtml)
            val s = t.subject
            if (!s.isNullOrBlank() && subject.text.isBlank()) subject.setTextAndPlaceCursorAtEnd(resolveTemplate(s, ctx, values, html = false))
            changed()
        }
    }

    fun setRemind(days: Int?) = _state.update { it.copy(remindDays = days) }

    fun toggleCc() = _state.update { it.copy(showCc = !it.showCc) }
    fun toggleBcc() = _state.update { it.copy(showBcc = !it.showBcc) }

    /** Any edit: marks the message touched and restarts the autosave countdown. */
    private fun changed() {
        touched = true
        _state.update { it.copy(status = SaveStatus.Idle, problem = null) }
        autosave?.cancel()
        autosave = viewModelScope.launch {
            delay(AUTOSAVE_MS)
            // Not save(): that cancels this very job, which then stops at its first suspension and leaves
            // the header on "Saving…" with nothing stored.
            persist()
        }
    }

    private fun hasContent(): Boolean =
        to.text.isNotBlank() || cc.text.isNotBlank() || bcc.text.isNotBlank() || !editorEmpty || subject.text.isNotBlank()

    private fun recipients(field: TextFieldState) = parseAddresses(field.text.toString())

    private suspend fun toDraft(): Draft {
        val body = bridge.body(settings.signatureAbove, settings.signatureDelimiter)
        val s = _state.value
        return Draft(
            id = draftId,
            identityId = s.identityId,
            inReplyTo = inReplyTo,
            to = recipients(to).first,
            cc = recipients(cc).first,
            bcc = recipients(bcc).first,
            subject = subject.text.toString(),
            bodyHtml = body.html,
            bodyText = body.text,
            attachments = s.attachments,
        )
    }

    /** Saves the draft now (cancels the pending autosave). */
    private suspend fun save(): Draft? {
        autosave?.cancel()
        return persist()
    }

    /** Writes the draft to the op queue (no autosave bookkeeping, so the autosave job can call it). */
    private suspend fun persist(): Draft? {
        if (!touched || !hasContent() || _state.value.identityId.isEmpty()) return null
        _state.update { it.copy(status = SaveStatus.Saving) }
        val draft = toDraft()
        c.mail.perform(Op.SaveDraft(draft))
        persisted = true
        releaseSource()
        _state.update { it.copy(status = SaveStatus.Saved) }
        return draft
    }

    /** Leaves the composer: anything written is kept as a draft; an empty one disappears. */
    fun close(then: () -> Unit) {
        viewModelScope.launch {
            if (touched && hasContent()) {
                save()
                c.pendingToast.value = Toast("Draft saved", fromComposer = true)
            } else if (persisted) {
                c.mail.perform(Op.DeleteDraft(draftId))
            }
            then()
        }
    }

    /** Deletes the draft everywhere. */
    fun discard(then: () -> Unit) {
        autosave?.cancel()
        viewModelScope.launch {
            if (persisted) c.mail.perform(Op.DeleteDraft(draftId))
            releaseSource()
            c.pendingToast.value = Toast("Draft discarded", fromComposer = true)
            then()
        }
    }

    /** What blocks sending, or null. */
    private fun problem(): String? {
        if (_state.value.identityId.isEmpty()) return "Choose an address to send from."
        val bad = listOf(to, cc, bcc).flatMap { recipients(it).second }
        if (bad.isNotEmpty()) return "Check ${if (bad.size == 1) "this address" else "these addresses"}: ${bad.joinToString(", ")}"
        if (listOf(to, cc, bcc).all { recipients(it).first.isEmpty() }) return "Add at least one recipient."
        if (_state.value.uploading > 0) return "Wait for the attachments to finish uploading."
        return null
    }

    /**
     * Queues the message. Without [at] it goes out after the undo window; with [at] (epoch ms) it waits for
     * that time. Undo takes it back into a draft either way.
     */
    fun send(at: Long? = null, then: () -> Unit, confirmed: Boolean = false) {
        val s = _state.value
        if (s.sending) return
        problem()?.let { p -> _state.update { it.copy(problem = p) }; return }
        _state.update { it.copy(sending = true) }
        viewModelScope.launch {
            try {
                if (!confirmed) {
                    // Advice before the undo window starts; "Send anyway" comes back with `confirmed`.
                    val findings = preSendFindings(at)
                    if (findings.isNotEmpty()) {
                        _state.update { it.copy(sending = false, preSend = PendingSend(findings, at)) }
                        return@launch
                    }
                }
                touched = true
                autosave?.cancel()
                val draft = toDraft()
                c.mail.perform(Op.SaveDraft(draft))
                releaseSource()
                val queued = c.mail.perform(Op.Send(draftId, sendAt = at, remindAfterDays = s.remindDays))
                val window = settings.undoSeconds
                val message = if (at != null) "Scheduled for ${whenText(at)}" else "Message sent"
                val undo = if (at != null || window > 0) {
                    Undoable(message, queued, listOf(Op.CancelSend(draftId), Op.SaveDraft(draft)))
                } else {
                    null
                }
                c.pendingToast.value = Toast(message, undo, long = undo != null, fromComposer = true)
                then()
            } catch (_: Exception) {
                _state.update { it.copy(sending = false, problem = "Couldn't queue the message. It is saved as a draft.") }
            }
        }
    }

    /** All findings for the message about to go out; a slow or unreachable server only means fewer checks. */
    private suspend fun preSendFindings(at: Long?): List<Finding> {
        val out = mutableListOf<Finding>()
        val s = _state.value
        if (settings.presendAttachment && s.links.isEmpty() && forgottenAttachment(bridge.getHtml(), s.attachments)) out += AttachmentFinding
        // A scheduled message that outlives a link would send the reader to a dead address.
        if (at != null) out += s.links.filter { it.expiresAt <= at }.map(::expiringFinding)
        if (settings.presendAccount || settings.presendRecipient) {
            val request = ComposeCheckRequest(
                identityId = s.identityId,
                kind = when {
                    inReplyTo != null -> ComposeKind.Reply
                    forwardOf != null -> ComposeKind.Forward
                    else -> ComposeKind.New
                },
                source = inReplyTo ?: forwardOf,
                to = recipients(to).first.map { it.email },
                cc = recipients(cc).first.map { it.email },
                bcc = recipients(bcc).first.map { it.email },
                checkAccount = settings.presendAccount,
                checkRecipients = settings.presendRecipient,
            )
            val answer = withTimeoutOrNull(CHECK_TIMEOUT_MS) {
                runCatching { c.api.post("compose/check", request, ComposeCheckRequest.serializer(), ComposeCheckResponse.serializer()) }.getOrNull()
            }
            if (answer != null) out += answer.warnings.map(::describe)
        }
        return out
    }

    fun dismissPreSend() = _state.update { it.copy(preSend = null) }

    /** "Don't warn about this recipient again": remembered on the server, and the finding goes away. */
    fun trustRecipient(email: String, then: (PendingSend) -> Unit) {
        viewModelScope.launch {
            val ok = runCatching { c.api.postIgnoring("compose/trust", TrustRecipient(email), TrustRecipient.serializer()) }.isSuccess
            if (!ok) {
                notices.tryEmit("Couldn't save that. Try again.")
                return@launch
            }
            val p = _state.value.preSend ?: return@launch
            val left = p.copy(findings = p.findings.filter { it.trust != email })
            if (left.findings.isEmpty()) then(left) else _state.update { it.copy(preSend = left) }
        }
    }

    /**
     * Uploads picked or shared files and attaches them. Failures are reported per file. A file over the
     * size of a mail attachment is streamed to the server and goes out as a download link straight away.
     */
    fun attach(resolver: ContentResolver, uris: List<Uri>) {
        for (uri in uris) {
            _state.update { it.copy(uploading = it.uploading + 1) }
            viewModelScope.launch {
                try {
                    val (name, size, mime) = withContext(Dispatchers.IO) { meta(resolver, uri) }
                    if (size > MAX_UPLOAD) {
                        val a = c.api.uploadStream(
                            "uploads/large?filename=${Uri.encode(name)}",
                            size,
                            mime,
                            { resolver.openInputStream(uri) ?: throw java.io.IOException("unreadable") },
                            DraftAttachment.serializer(),
                        )
                        makeLinks(listOf(a), _state.value.linkDays)
                    } else {
                        val (_, _, bytes) = withContext(Dispatchers.IO) { read(resolver, uri) }
                            ?: run { notices.tryEmit("That file is over 30 MB."); return@launch }
                        val a = c.api.upload("uploads?filename=${Uri.encode(name)}", bytes, mime, DraftAttachment.serializer())
                        _state.update { it.copy(attachments = it.attachments + a) }
                        changed()
                    }
                } catch (e: Exception) {
                    notices.tryEmit(if (e is ApiException && e.status == 413) e.say("That file is too large.") else "Couldn't upload that file.")
                } finally {
                    _state.update { it.copy(uploading = it.uploading - 1) }
                }
            }
        }
    }

    fun setLinkDays(days: Int) = _state.update { it.copy(linkDays = days) }

    fun declineLink() = _state.update { it.copy(linkDeclined = true) }

    /** "Send as link" for these attachments (all of them when [ids] is empty). */
    fun linkAttachments(ids: List<String> = emptyList()) {
        val files = _state.value.attachments.filter { it.contentId == null && (ids.isEmpty() || it.id in ids) }
        viewModelScope.launch { makeLinks(files, _state.value.linkDays) }
    }

    /** Turns uploaded files into download links and puts their block in the message. */
    private suspend fun makeLinks(files: List<DraftAttachment>, days: Int) {
        if (files.isEmpty()) return
        _state.update { it.copy(uploading = it.uploading + 1) }
        val made = mutableListOf<LinkedFile>()
        try {
            for (a in files) {
                try {
                    val s = c.api.post("shares", ShareCreate(a.id, days, draftId), ShareCreate.serializer(), ShareCreated.serializer())
                    made += LinkedFile(s.id, s.filename, s.size, s.url, s.expiresAt)
                    _state.update { st -> st.copy(attachments = st.attachments.filter { it.id != a.id }) }
                } catch (e: Exception) {
                    notices.tryEmit(e.say("Couldn't make a link for ${a.filename}."))
                }
            }
        } finally {
            _state.update { it.copy(uploading = it.uploading - 1) }
        }
        if (made.isEmpty()) return
        _state.update { it.copy(links = it.links + made) }
        editorHtml = bridge.getHtml() + linksBlock(made)
        editorEmpty = editorHtml.isBlank()
        bridge.setHtml(editorHtml)
        changed()
    }

    private var sharedAttached = false

    /** Uploads the files another app shared into this message, once (the screen may be recreated). */
    fun attachShared(resolver: ContentResolver) {
        if (sharedAttached || route.attachments.isEmpty()) return
        sharedAttached = true
        attach(resolver, route.attachments.map(Uri::parse))
    }

    fun removeAttachment(id: String) {
        _state.update { s -> s.copy(attachments = s.attachments.filterNot { it.id == id }) }
        changed()
    }

    /** Runs a toolbar command; a refused link is reported. */
    fun format(command: EditorCommand, arg: String? = null) {
        viewModelScope.launch {
            val ok = bridge.exec(command, arg)
            if (!ok && command == EditorCommand.Link) notices.tryEmit("Links must start with http:, https: or mailto:")
        }
    }

    override fun onCleared() {
        bridge.detach()
    }
}

/** Name, media type and bytes of a picked file, or null when it is over the upload limit. */
/** Name, size (-1 when unknown) and media type of a picked file, without reading it. */
private fun meta(resolver: ContentResolver, uri: Uri): Triple<String, Long, String> {
    var name = "file"
    var size = -1L
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cur ->
        if (cur.moveToFirst()) {
            cur.getString(0)?.let { name = it }
            if (!cur.isNull(1)) size = cur.getLong(1)
        }
    }
    return Triple(name, size, resolver.getType(uri) ?: "application/octet-stream")
}

private fun read(resolver: ContentResolver, uri: Uri): Triple<String, String, ByteArray>? {
    var name = "file"
    var size = -1L
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cur ->
        if (cur.moveToFirst()) {
            cur.getString(0)?.let { name = it }
            if (!cur.isNull(1)) size = cur.getLong(1)
        }
    }
    if (size > MAX_UPLOAD) return null
    val bytes = resolver.openInputStream(uri)?.use { input ->
        val out = java.io.ByteArrayOutputStream()
        val chunk = ByteArray(64 * 1024)
        while (true) {
            val n = input.read(chunk)
            if (n < 0) break
            out.write(chunk, 0, n)
            if (out.size() > MAX_UPLOAD) return null
        }
        out.toByteArray()
    } ?: throw java.io.IOException("unreadable")
    val mime = resolver.getType(uri) ?: "application/octet-stream"
    return Triple(name, mime, bytes)
}

/** Plain text as editor paragraphs (a shared text or mailto: body), as on the web. */
fun plainToHtml(text: String): String = text.split('\n').joinToString("") { "<p>${escapeHtml(it)}</p>" }
