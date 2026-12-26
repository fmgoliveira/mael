package app.mael.ui.thread

import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.filter
import app.mael.ui.components.ToastHost
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarDuration
import app.mael.data.proto.Bundle
import app.mael.data.proto.BundleChoice
import app.mael.data.proto.Category
import app.mael.data.proto.Op
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.defaultMinSize
import app.mael.ui.components.TouchTarget
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.data.proto.Account
import app.mael.data.proto.Draft
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.RsvpResponse
import app.mael.data.reader.DarkLook
import app.mael.data.reader.darkLook
import app.mael.ui.components.Avatar
import app.mael.ui.components.Banner
import app.mael.ui.components.Button
import app.mael.ui.components.CodeChip
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.EmptyState
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.LabelChip
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.MenuItem
import app.mael.ui.components.MailboxPickerSheet
import app.mael.ui.components.PickerKind
import app.mael.data.proto.Mailbox
import app.mael.ui.components.Sheet
import app.mael.ui.components.TimeSheet
import app.mael.ui.components.maelShadow
import app.mael.ui.components.softCard
import app.mael.ui.format.displayName
import app.mael.ui.format.formatBytes
import app.mael.ui.format.fullTime
import app.mael.ui.format.listTime
import app.mael.ui.format.whenText
import app.mael.ui.nav.Routes
import app.mael.ui.nav.sharedThread
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import okhttp3.HttpUrl
import okhttp3.OkHttpClient

/**
 * A conversation (web `ThreadView`): back, the subject and its meta line, the message cards (each open body
 * in a locked-down WebView), and the floating action dock, which hides while you scroll down.
 */
@Composable
fun ThreadScreen(
    container: AppContainer,
    threadId: String,
    onBack: () -> Unit,
    onCompose: (Routes.Composer) -> Unit,
) {
    val vm: ThreadViewModel = viewModel(key = threadId) { ThreadViewModel(container, threadId) }
    val state by vm.state.collectAsStateWithLifecycle()
    val server by produceState<HttpUrl?>(null) { value = vm.server() }
    val accounts by produceState(emptyList<Account>()) { container.mail.accounts.collect { value = it } }
    var snoozing by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    var addingNote by remember(threadId) { mutableStateOf(false) }
    var noteAsked by remember(threadId) { mutableStateOf(false) }
    var labelError by remember { mutableStateOf<String?>(null) }
    var picking by remember { mutableStateOf<PickerKind?>(null) }
    LaunchedEffect(Unit) {
        container.queue.failures.collect { f -> if (picking != null && f.op.op is Op.CreateLabel) labelError = "Couldn't create the label: ${f.reason}" }
    }
    val mailboxes by produceState(emptyList<Mailbox>()) { container.mail.mailboxes.collect { value = it } }
    val reply: (String, Message?) -> Unit = { mode, m -> m?.let { onCompose(Routes.Composer(mode, threadId = it.threadId, messageId = it.id)) } }
    val thread = state.thread
    // The dock steps aside while reading down and comes back on the way up (or at the end).
    // Read only inside [Isolated], so showing or hiding the dock does not recompose the conversation.
    val dockShown = rememberSaveable { mutableStateOf(true) }
    // Back from the composer (a reply, a draft kept or dropped): say so here, with its Undo.
    val toasts = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    LaunchedEffect(vm) {
        container.pendingToast.filter { it?.fromComposer == true }.filterNotNull().collect { t ->
            container.pendingToast.value = null
            val r = toasts.showSnackbar(
                t.message,
                actionLabel = t.undo?.let { "Undo" },
                duration = if (t.long) SnackbarDuration.Long else SnackbarDuration.Short,
            )
            if (r == SnackbarResult.ActionPerformed) t.undo?.let(vm::undo)
        }
    }

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().statusBarsPadding()) {
            Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
                IconButton(MaelIcons.ChevronLeft, "Back to list", onClick = onBack)
            }
            when {
                thread == null && state.loaded -> EmptyState("This conversation is gone. It may have been moved or deleted on another device.")
                thread == null -> Skeleton(Modifier.padding(MaelSpacing.space4))
                else -> ConversationList(
                    messages = state.messages,
                    onDock = { dockShown.value = it },
                    tail = {
                        Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                            state.drafts.forEach { d ->
                                DraftCard(
                                    draft = d,
                                    onEdit = { onCompose(Routes.Composer("draft", draftId = d.id)) },
                                    onDiscard = { vm.deleteDraft(d); scope.launch { toasts.showSnackbar("Draft discarded") } },
                                )
                            }
                        }
                    },
                    head = {
                        Column {
                            Head(
                                subject = thread.subject,
                                account = accounts.firstOrNull { it.id == thread.accountId }?.takeIf { accounts.size > 1 },
                                pinned = thread.pinned,
                                snoozedUntil = thread.snoozedUntil,
                                count = thread.messageCount,
                                modifier = Modifier.sharedThread(thread.id, always = true),
                            )
                            if (!thread.note.isNullOrEmpty() || addingNote) {
                                NoteCard(
                                    threadId = thread.id,
                                    note = thread.note,
                                    onSave = vm::setNote,
                                    autoFocus = noteAsked,
                                    onEmpty = { if (thread.note.isNullOrEmpty()) { addingNote = false; noteAsked = false } },
                                )
                            }
                        }
                    },
                ) { i, m ->
                    val open = state.isOpen(m, i)
                    LaunchedEffect(open, m.id) { if (open) vm.loadBody(m.id) }
                    MessageCard(
                        message = m,
                        open = open,
                        own = state.own,
                        body = state.bodies[m.id],
                        allowImages = state.imagesAllowed(m),
                        dark = state.darkFor(m),
                        original = state.darkOverride[m.id] == false,
                        server = server,
                        baseHttp = container.baseHttp,
                        apiHttp = container.apiHttp,
                        onToggle = { vm.toggle(m, i) },
                        onRetry = { vm.loadBody(m.id) },
                        onShowImages = { vm.showImages(m.id) },
                        onTrustSender = { m.headers.from.firstOrNull()?.let { vm.trustSender(it.email) } },
                        onTrustWarnings = { m.headers.from.firstOrNull()?.let { vm.trustSenderWarnings(it.email) } },
                        onToggleDark = { vm.toggleDark(m) },
                        onReply = { mode -> reply(mode, m) },
                        onEditDraft = { onCompose(Routes.Composer("draft_message", threadId = m.threadId, messageId = m.id)) },
                        onDiscardDraft = { vm.discardDraft(m); scope.launch { toasts.showSnackbar("Draft discarded") } },
                        onRsvp = { r -> vm.rsvp(m.id, r) },
                        onToast = { text -> scope.launch { toasts.showSnackbar(text) } },
                    )
                }
            }
        }
        if (thread != null) Isolated(Modifier.align(Alignment.BottomCenter)) {
            Dock(
                shown = dockShown.value,
                pinned = thread.pinned,
                onReply = { reply("reply", state.last) },
                onReplyAll = { reply("reply_all", state.last) },
                onForward = { reply("forward", state.last) },
                onSnooze = { snoozing = true },
                onDone = { vm.done(onBack) },
                onPin = vm::pin,
                onMore = { more = true },
            )
        }
        ToastHost(toasts, Modifier.align(Alignment.BottomCenter).padding(bottom = 64.dp))
    }

    Sheet(more, onDismiss = { more = false }) {
        MenuItem("Move to…", onClick = { more = false; picking = PickerKind.Move }, icon = MaelIcons.Folder)
        MenuItem("Labels…", onClick = { more = false; picking = PickerKind.Label }, icon = MaelIcons.Tag)
        MenuItem("Mark as unread", onClick = { more = false; vm.markUnread(onBack) }, icon = MaelIcons.Mail)
        if (thread?.let { it.note.isNullOrEmpty() } == true && !addingNote) {
            MenuItem("Add private note", onClick = { more = false; addingNote = true; noteAsked = true }, icon = MaelIcons.Note)
        }
        val sender = thread?.participants?.firstOrNull()?.email
        if (thread?.category == Category.Notifications && sender != null) {
            MenuItem("Never bundle this sender", onClick = { more = false; vm.setBundle(sender, BundleChoice.Never) }, icon = MaelIcons.X)
            Bundle.entries.filter { it != thread?.bundle }.forEach { b ->
                val choice = BundleChoice.entries.first { it.name == b.name }
                MenuItem("Always bundle in ${b.title}", onClick = { more = false; vm.setBundle(sender, choice) }, icon = MaelIcons.Layers)
            }
        }
        MenuItem("Delete", onClick = { more = false; vm.trash(onBack) }, icon = MaelIcons.Trash, danger = true)
    }
    val kind = picking
    if (kind != null && thread != null) {
        MailboxPickerSheet(
            kind = kind,
            threads = listOf(thread),
            mailboxes = mailboxes,
            accounts = accounts,
            onPick = { r ->
                picking = null
                if (kind == PickerKind.Move) vm.move(r.id, r.name, onBack) else vm.label(r.id, remove = r.checked)
            },
            onDismiss = { picking = null; labelError = null },
            onCreate = { account, name -> labelError = null; vm.createLabel(account, name) },
            error = labelError,
        )
    }
    if (snoozing) {
        TimeSheet(
            title = "Snooze until",
            snooze = true,
            onPick = { p ->
                snoozing = false
                vm.snooze(p.at, p.label, onBack)
            },
            onDismiss = { snoozing = false },
        )
    }
}

/** Its own recomposition scope: state read in [content] recomposes only [content]. */
@Composable
private fun Isolated(modifier: Modifier, content: @Composable () -> Unit) = Box(modifier) { content() }

/** Subject (web `.t-title`) and the meta line: account, Pinned, Snoozed until…, message count. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun Head(subject: String, account: Account?, pinned: Boolean, snoozedUntil: Long?, count: Int, modifier: Modifier = Modifier) {
    val colors = MaelTheme.colors
    Column(modifier.padding(start = MaelSpacing.space1, end = MaelSpacing.space1, bottom = MaelSpacing.space2)) {
        Text(
            subject.ifBlank { "(no subject)" },
            style = MaelTheme.type.title,
            color = colors.ink,
            modifier = Modifier.padding(bottom = MaelSpacing.space2).semantics { heading() },
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
            if (account != null) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                    Box(Modifier.size(8.dp).background(colors.account(account.color - 1), CircleShape))
                    Text(account.name, style = MaelTheme.type.caption, color = colors.inkSubtle)
                }
            }
            if (pinned) LabelChip("Pinned", colors.snoozeSoft, colors.snooze)
            if (snoozedUntil != null) LabelChip("Snoozed until ${whenText(snoozedUntil)}", colors.snoozeSoft, colors.snooze)
            Text("$count ${if (count == 1) "message" else "messages"}", style = MaelTheme.type.caption, color = colors.inkSubtle)
        }
    }
}

/** Grey bars that breathe while something loads (web `.skeleton`); still with reduced motion. */
@Composable
private fun Skeleton(modifier: Modifier = Modifier, lines: Int = 3, height: Int = 40) {
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    val fade by rememberInfiniteTransition(label = "skeleton").animateFloat(
        1f,
        if (reduced) 1f else 0.5f,
        infiniteRepeatable(tween(MaelDuration.durSlow, easing = MaelEasing.easeInOut), RepeatMode.Reverse),
        label = "fade",
    )
    Column(modifier.fillMaxWidth().graphicsLayer { alpha = fade }, verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        repeat(lines) { i ->
            Box(
                Modifier.fillMaxWidth(if (i == lines - 1 && lines > 1) 0.6f else 1f).height(height.dp)
                    .background(colors.bgInset, RoundedCornerShape(if (height > 20) MaelRadius.radiusMd else MaelRadius.radiusXs)),
            )
        }
    }
}

/**
 * One message (web `MessageCard`): a soft card; collapsed it is one line (avatar, sender, snippet, time), open it
 * shows recipients, Reply / Reply all / Forward, details, the image banner, the body and the attachments.
 */
@Composable
internal fun MessageCard(
    message: Message,
    open: Boolean,
    own: Set<String>,
    body: BodyState?,
    allowImages: Boolean,
    dark: Boolean,
    original: Boolean,
    server: HttpUrl?,
    baseHttp: OkHttpClient,
    apiHttp: OkHttpClient,
    onToggle: () -> Unit,
    onRetry: () -> Unit,
    onShowImages: () -> Unit,
    onTrustSender: () -> Unit,
    onToggleDark: () -> Unit,
    onReply: (String) -> Unit,
    onTrustWarnings: () -> Unit = {},
    onEditDraft: () -> Unit = {},
    onDiscardDraft: () -> Unit = {},
    onRsvp: suspend (RsvpResponse) -> Unit = {},
    onToast: (String) -> Unit = {},
) {
    val colors = MaelTheme.colors
    val from = message.headers.from.firstOrNull()
    val shape = RoundedCornerShape(MaelRadius.radiusLg)
    val draft = message.flags.draft
    Column(
        Modifier
            .fillMaxWidth()
            .softCard(colors, shape)
            .padding(horizontal = if (open) MaelSpacing.space3 else 0.dp),
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(MaelRadius.radiusMd))
                .clickable(role = Role.Button, onClickLabel = if (open) "Collapse" else "Expand", onClick = onToggle)
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }
                .heightIn(min = 44.dp)
                .padding(
                    horizontal = if (open) 0.dp else MaelSpacing.space3,
                    vertical = if (open) MaelSpacing.space3 else MaelSpacing.space2,
                ),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        ) {
            Avatar(from, size = if (open) 40.dp else 24.dp)
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                    Text(
                        displayName(from),
                        style = MaelTheme.type.heading.copy(fontWeight = if (!open && !message.flags.seen) FontWeight.Bold else FontWeight.SemiBold),
                        color = colors.ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (draft) LabelChip("Draft", colors.dangerSoft, colors.danger)
                }
                Text(
                    if (open) recipients(message, own) else message.snippet,
                    style = MaelTheme.type.caption,
                    color = colors.inkSubtle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (open) Text(fullTime(message.headers.date), style = MaelTheme.type.caption, color = colors.inkSubtle)
                if (message.code != null && !draft) CodeChip(message.code)
            }
            if (message.hasAttachments && !open) Icon(MaelIcons.Paperclip, size = 14.dp, tint = colors.inkSubtle, label = "Has attachments")
            if (!open) Text(listTime(message.headers.date), style = MaelTheme.type.caption, color = colors.inkSubtle)
            if (open && draft) {
                IconButton(MaelIcons.Pencil, "Edit draft", onClick = onEditDraft)
                IconButton(MaelIcons.Trash, "Discard draft", onClick = onDiscardDraft, tint = colors.danger)
            } else if (open) {
                IconButton(MaelIcons.Reply, "Reply", onClick = { onReply("reply") })
                IconButton(MaelIcons.ReplyAll, "Reply all", onClick = { onReply("reply_all") })
                IconButton(MaelIcons.Forward, "Forward", onClick = { onReply("forward") })
            }
        }
        if (open) {
            OpenContent(message, body, allowImages, dark, original, server, baseHttp, apiHttp, onRetry, onShowImages, onTrustSender, onTrustWarnings, onToggleDark, onRsvp, onToast)
        }
    }
}

/** A reply being written (saved in Mael, not yet sent): the Draft chip, who it goes to, a line of it, Edit and Discard. */
@Composable
internal fun DraftCard(draft: Draft, onEdit: () -> Unit, onDiscard: () -> Unit) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusLg)
    val to = draft.to.firstOrNull()?.let { displayName(it) } ?: "No recipient"
    val line = remember(draft.bodyText) { draft.bodyText.trim().replace(Regex("\\s+"), " ").take(140) }
    Row(
        Modifier
            .fillMaxWidth()
            .softCard(colors, shape)
            .clip(shape)
            .clickable(role = Role.Button, onClickLabel = "Edit draft", onClick = onEdit)
            .heightIn(min = 44.dp)
            .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
    ) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                LabelChip("Draft", colors.dangerSoft, colors.danger)
                Text("to $to", style = MaelTheme.type.heading, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (line.isNotEmpty()) Text(line, style = MaelTheme.type.caption, color = colors.inkSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(MaelIcons.Pencil, "Edit draft", onClick = onEdit)
        IconButton(MaelIcons.Trash, "Discard draft", onClick = onDiscard, tint = colors.danger)
    }
}

@Composable
private fun OpenContent(
    message: Message,
    body: BodyState?,
    allowImages: Boolean,
    dark: Boolean,
    original: Boolean,
    server: HttpUrl?,
    baseHttp: OkHttpClient,
    apiHttp: OkHttpClient,
    onRetry: () -> Unit,
    onShowImages: () -> Unit,
    onTrustSender: () -> Unit,
    onTrustWarnings: () -> Unit,
    onToggleDark: () -> Unit,
    onRsvp: suspend (RsvpResponse) -> Unit,
    onToast: (String) -> Unit,
) {
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    val rise = remember { Animatable(if (reduced) 1f else 0f) }
    LaunchedEffect(Unit) { rise.animateTo(1f, tween(MaelDuration.durFast, easing = MaelEasing.easeOut)) }
    var details by rememberSaveable(message.id) { mutableStateOf(false) }
    Column(
        Modifier.padding(bottom = MaelSpacing.space4).graphicsLayer { alpha = rise.value; translationY = (1f - rise.value) * 6.dp.toPx() },
        verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
            Box(
                Modifier.clip(RoundedCornerShape(MaelRadius.radiusXs))
                    .clickable(role = Role.Button) { details = !details }
                    .semantics { stateDescription = if (details) "Expanded" else "Collapsed" }
                    .defaultMinSize(minWidth = TouchTarget, minHeight = TouchTarget),
                contentAlignment = Alignment.CenterStart,
            ) {
                Text(if (details) "Hide details" else "Details", style = MaelTheme.type.caption, color = colors.inkSubtle)
            }
            if (!message.flags.draft) TrackerChip(message.trackers, message.id)
            val look = (body as? BodyState.Ready)?.body?.let(::darkLook)
            if (colors.isDark && look != null && look != DarkLook.Plain) {
                val isDark = if (look == DarkLook.OwnDark) !original else dark
                Box(Modifier.weight(1f))
                Button(
                    if (isDark) "Original colours" else "Dark version",
                    onClick = onToggleDark,
                    variant = ButtonVariant.Ghost,
                    size = ButtonSize.Sm,
                    icon = if (isDark) MaelIcons.Sun else MaelIcons.Moon,
                )
            }
        }
        if (details) Details(message)
        if (!message.flags.draft) PhishingBanner(message.id, message.warnings, message.headers.from.isNotEmpty(), onTrustWarnings)
        when (body) {
            null, BodyState.Loading -> Skeleton(lines = 3, height = 14)
            is BodyState.Failed -> Banner(body.message, tone = app.mael.ui.components.BannerTone.Danger) {
                Button("Try again", onClick = onRetry, size = ButtonSize.Sm)
            }
            is BodyState.Ready -> ReadyBody(body.body, allowImages, dark, original, server, baseHttp, apiHttp, message, onShowImages, onTrustSender, onRsvp, onToast)
        }
    }
}

/** The full header lines (web `dl`): From, To, Cc, Bcc, Date. */
@Composable
private fun Details(m: Message) {
    val colors = MaelTheme.colors
    fun list(a: List<app.mael.data.proto.Address>) = a.joinToString(", ") { "${displayName(it)} <${it.email}>" }.ifEmpty { "—" }
    val rows = buildList {
        add("From" to list(m.headers.from))
        add("To" to list(m.headers.to))
        if (m.headers.cc.isNotEmpty()) add("Cc" to list(m.headers.cc))
        if (m.headers.bcc.isNotEmpty()) add("Bcc" to list(m.headers.bcc))
        add("Date" to fullTime(m.headers.date))
    }
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        rows.forEach { (k, v) ->
            Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
                Text(k, style = MaelTheme.type.caption, color = colors.inkSubtle, modifier = Modifier.width(40.dp))
                Text(v, style = MaelTheme.type.caption, color = colors.inkMuted)
            }
        }
    }
}

@Composable
private fun ReadyBody(
    body: MessageBody,
    allowImages: Boolean,
    dark: Boolean,
    original: Boolean,
    server: HttpUrl?,
    baseHttp: OkHttpClient,
    apiHttp: OkHttpClient,
    message: Message,
    onShowImages: () -> Unit,
    onTrustSender: () -> Unit,
    onRsvp: suspend (RsvpResponse) -> Unit,
    onToast: (String) -> Unit,
) {
    val colors = MaelTheme.colors
    body.invite?.let { InviteCard(it, onRespond = onRsvp, onToast = onToast) }
    val held = remember(body) { body.html?.let { Regex("data-mael-src=").findAll(it).count() } ?: 0 }
    if (held > 0 && !allowImages) {
        Banner("Images are hidden to protect your privacy.", icon = MaelIcons.Image) {
            Button("Show images", onClick = onShowImages, size = ButtonSize.Sm)
            if (message.headers.from.isNotEmpty()) Button("Always from this sender", onClick = onTrustSender, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
        }
    }
    if (server != null) {
        ReaderFrame(body, allowImages, server, baseHttp, apiHttp, dark = dark, original = original)
    }
    val files = body.attachments.filter { !it.inline }
    if (files.isNotEmpty()) {
        Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
            files.forEach { a -> AttachmentRow(message.id, a, server, apiHttp) }
        }
    }
}

/** "to me, Ada +2" */
private fun recipients(m: Message, own: Set<String>): String {
    val names = (m.headers.to + m.headers.cc).map { if (it.email.lowercase() in own) "me" else displayName(it) }
    if (names.isEmpty()) return ""
    return "to " + names.take(3).joinToString(", ") + if (names.size > 3) " +${names.size - 3}" else ""
}

/**
 * The floating action dock (web `.dock`): a translucent pill over the bottom of the conversation with Reply,
 * Reply all, Forward | Snooze, Done, Pin, More. It slides away while you scroll down.
 */
@Composable
internal fun Dock(
    shown: Boolean,
    pinned: Boolean,
    onReply: () -> Unit,
    onReplyAll: () -> Unit,
    onForward: () -> Unit,
    onSnooze: () -> Unit,
    onDone: () -> Unit,
    onPin: () -> Unit,
    onMore: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    val k by animateFloatAsState(
        if (shown) 1f else 0f,
        tween(if (reduced) 0 else MaelDuration.durBase, easing = MaelEasing.easeOut),
        label = "dock",
    )
    // Fully hidden, it is gone: nothing under the reader's thumb can hit an invisible button.
    if (k == 0f && !shown) return
    val shape = RoundedCornerShape(MaelRadius.radiusPill)
    Row(
        modifier
            .navigationBarsPadding()
            .padding(bottom = MaelSpacing.space4)
            .graphicsLayer {
                translationY = (1f - k) * 96.dp.toPx()
                alpha = k
            }
            .maelShadow(colors.shadowPop, shape)
            .clip(shape)
            .background(colors.bgRaised.copy(alpha = 0.9f), shape)
            .padding(horizontal = MaelSpacing.space1),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        IconButton(MaelIcons.Reply, "Reply", onClick = onReply, tint = colors.accentInk)
        IconButton(MaelIcons.ReplyAll, "Reply all", onClick = onReplyAll)
        IconButton(MaelIcons.Forward, "Forward", onClick = onForward)
        Box(Modifier.width(1.dp).height(20.dp).background(colors.line))
        IconButton(MaelIcons.Clock, "Snooze", onClick = onSnooze)
        IconButton(MaelIcons.Check, "Mark as done", onClick = onDone)
        IconButton(MaelIcons.Pin, if (pinned) "Unpin" else "Pin", onClick = onPin, active = pinned)
        IconButton(MaelIcons.More, "More actions", onClick = onMore)
    }
}
