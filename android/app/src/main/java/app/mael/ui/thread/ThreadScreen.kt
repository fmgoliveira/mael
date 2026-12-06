package app.mael.ui.thread

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.ui.components.Avatar
import app.mael.ui.components.EmptyState
import app.mael.ui.components.GhostButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.TimeSheet
import app.mael.ui.components.UnreadDot
import app.mael.ui.format.displayName
import app.mael.ui.format.formatBytes
import app.mael.ui.format.fullTime
import app.mael.ui.format.listTime
import app.mael.ui.nav.Routes
import app.mael.ui.nav.sharedThread
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import okhttp3.HttpUrl

/** A conversation: collapsed history cards, each open body in a locked-down WebView, and the actions bar. */
@OptIn(ExperimentalMaterial3Api::class)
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
    val colors = MaelTheme.colors
    var snoozing by remember { mutableStateOf(false) }
    val reply: (String, Message?) -> Unit = { mode, m -> m?.let { onCompose(Routes.Composer(mode, threadId = it.threadId, messageId = it.id)) } }

    Scaffold(
        containerColor = colors.bg,
        topBar = {
            TopAppBar(
                title = {},
                navigationIcon = { IconButton(onClick = onBack) { Icon(MaelIcons.ChevronLeft, contentDescription = "Back") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bg),
            )
        },
        bottomBar = {
            if (state.thread != null) {
                ActionsBar(
                    pinned = state.thread?.pinned == true,
                    onDone = { vm.done(onBack) },
                    onSnooze = { snoozing = true },
                    onPin = vm::pin,
                    onReply = { reply("reply", state.last) },
                    onReplyAll = { reply("reply_all", state.last) },
                    onForward = { reply("forward", state.last) },
                    onMarkUnread = { vm.markUnread(onBack) },
                    onDelete = { vm.trash(onBack) },
                )
            }
        },
    ) { padding ->
        val thread = state.thread
        when {
            thread == null && state.loaded -> EmptyState("This conversation is no longer here.", Modifier.padding(padding))
            thread == null -> EmptyState("Loading conversation.", Modifier.padding(padding))
            else -> LazyColumn(
                contentPadding = PaddingValues(
                    top = padding.calculateTopPadding(),
                    bottom = padding.calculateBottomPadding() + MaelSpacing.space4,
                ),
                modifier = Modifier.fillMaxSize(),
            ) {
                item(key = "subject") {
                    Text(
                        thread.subject.ifBlank { "(no subject)" },
                        style = MaelTheme.type.title,
                        color = colors.ink,
                        modifier = Modifier
                            .fillMaxWidth()
                            .sharedThread(thread.id)
                            .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2),
                    )
                }
                itemsIndexed(state.messages, key = { _, m -> m.id }) { i, m ->
                    val open = state.isOpen(m, i)
                    LaunchedEffect(open, m.id) { if (open) vm.loadBody(m.id) }
                    MessageCard(
                        message = m,
                        open = open,
                        own = state.own,
                        body = state.bodies[m.id],
                        allowImages = state.imagesAllowed(m),
                        server = server,
                        container = container,
                        onToggle = { vm.toggle(m, i) },
                        onRetry = { vm.loadBody(m.id) },
                        onShowImages = { vm.showImages(m.id) },
                        onTrustSender = { m.headers.from.firstOrNull()?.let { vm.trustSender(it.email) } },
                        onReply = { mode -> reply(mode, m) },
                        modifier = Modifier.padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space1),
                    )
                }
            }
        }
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

@Composable
private fun MessageCard(
    message: Message,
    open: Boolean,
    own: Set<String>,
    body: BodyState?,
    allowImages: Boolean,
    server: HttpUrl?,
    container: AppContainer,
    onToggle: () -> Unit,
    onRetry: () -> Unit,
    onShowImages: () -> Unit,
    onTrustSender: () -> Unit,
    onReply: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaelTheme.colors
    val from = message.headers.from.firstOrNull()
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Column(
        modifier
            .fillMaxWidth()
            .border(BorderStroke(Dp.Hairline, colors.line), shape)
            .background(colors.bgRaised, shape),
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClickLabel = if (open) "Collapse" else "Expand", onClick = onToggle)
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }
                .padding(MaelSpacing.space3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        ) {
            Avatar(from, size = if (open) MaelSize.sizeControl + MaelSpacing.space2 else MaelSpacing.space6)
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (!message.flags.seen) {
                        UnreadDot()
                        Spacer(Modifier.width(MaelSpacing.space1))
                    }
                    Text(displayName(from), style = MaelTheme.type.heading, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(
                    if (open) recipients(message, own) else message.snippet,
                    style = MaelTheme.type.caption,
                    color = colors.inkMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (message.hasAttachments && !open) Icon(MaelIcons.Paperclip, contentDescription = "Has attachments", tint = colors.inkSubtle)
            Text(
                if (open) fullTime(message.headers.date) else listTime(message.headers.date),
                style = MaelTheme.type.caption,
                color = colors.inkSubtle,
            )
        }
        if (open) {
            Column(Modifier.padding(start = MaelSpacing.space3, end = MaelSpacing.space3, bottom = MaelSpacing.space3)) {
                when (body) {
                    null, BodyState.Loading -> Box(
                        Modifier
                            .fillMaxWidth()
                            .height(MaelSize.sizeRow)
                            .background(colors.bgInset, RoundedCornerShape(MaelRadius.radiusSm)),
                    )
                    is BodyState.Failed -> Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(body.message, style = MaelTheme.type.body, color = colors.danger, modifier = Modifier.weight(1f))
                        GhostButton("Try again", onRetry)
                    }
                    is BodyState.Ready -> ReadyBody(body.body, allowImages, server, container, onShowImages, onTrustSender)
                }
                Row(Modifier.padding(top = MaelSpacing.space2), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                    GhostButton("Reply", { onReply("reply") }) { Icon(MaelIcons.Reply, null); Text("Reply") }
                    GhostButton("Reply all", { onReply("reply_all") }) { Icon(MaelIcons.ReplyAll, null); Text("Reply all") }
                    GhostButton("Forward", { onReply("forward") }) { Icon(MaelIcons.Forward, null); Text("Forward") }
                }
            }
        }
    }
}

@Composable
private fun ReadyBody(
    body: MessageBody,
    allowImages: Boolean,
    server: HttpUrl?,
    container: AppContainer,
    onShowImages: () -> Unit,
    onTrustSender: () -> Unit,
) {
    val colors = MaelTheme.colors
    val held = remember(body) { body.html?.let { Regex("data-mael-src=").findAll(it).count() } ?: 0 }
    if (held > 0 && !allowImages) {
        Row(
            Modifier
                .fillMaxWidth()
                .padding(bottom = MaelSpacing.space2)
                .background(colors.bgInset, RoundedCornerShape(MaelRadius.radiusSm))
                .padding(start = MaelSpacing.space3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(MaelIcons.Image, contentDescription = null, tint = colors.inkMuted)
            Text(
                "Images are hidden to protect your privacy.",
                style = MaelTheme.type.caption,
                color = colors.inkMuted,
                modifier = Modifier.weight(1f).padding(horizontal = MaelSpacing.space2),
            )
            GhostButton("Show", onShowImages)
            GhostButton("Always", onTrustSender)
        }
    }
    if (server != null) {
        ReaderFrame(body, allowImages, server, container.baseHttp, container.apiHttp)
    }
    val files = body.attachments.filter { !it.inline }
    if (files.isNotEmpty()) {
        Column(Modifier.padding(top = MaelSpacing.space2), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
            files.forEach { a ->
                Row(
                    Modifier
                        .fillMaxWidth()
                        .background(colors.bgInset, RoundedCornerShape(MaelRadius.radiusSm))
                        .padding(MaelSpacing.space2),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(MaelIcons.Paperclip, contentDescription = null, tint = colors.inkMuted, modifier = Modifier.size(MaelSpacing.space4))
                    Text(
                        a.filename ?: "Attachment",
                        style = MaelTheme.type.label,
                        color = colors.ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f).padding(horizontal = MaelSpacing.space2),
                    )
                    Text(formatBytes(a.size), style = MaelTheme.type.caption, color = colors.inkSubtle)
                }
            }
        }
    }
}

/** "to me, Ada +2" */
private fun recipients(m: Message, own: Set<String>): String {
    val names = (m.headers.to + m.headers.cc).map { if (it.email.lowercase() in own) "me" else displayName(it) }
    if (names.isEmpty()) return ""
    return "to " + names.take(3).joinToString(", ") + if (names.size > 3) " +${names.size - 3}" else ""
}

@Composable
private fun ActionsBar(
    pinned: Boolean,
    onDone: () -> Unit,
    onSnooze: () -> Unit,
    onPin: () -> Unit,
    onReply: () -> Unit,
    onReplyAll: () -> Unit,
    onForward: () -> Unit,
    onMarkUnread: () -> Unit,
    onDelete: () -> Unit,
) {
    val colors = MaelTheme.colors
    var more by remember { mutableStateOf(false) }
    Column(Modifier.background(colors.bgRaised).navigationBarsPadding()) {
        HorizontalDivider(color = colors.line, thickness = Dp.Hairline)
        Row(
            Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space1),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BarAction(MaelIcons.Check, "Done", onDone)
            BarAction(MaelIcons.Clock, "Snooze", onSnooze)
            BarAction(MaelIcons.Pin, if (pinned) "Unpin" else "Pin", onPin, active = pinned)
            BarAction(MaelIcons.Reply, "Reply", onReply)
            BarAction(MaelIcons.ReplyAll, "Reply all", onReplyAll)
            BarAction(MaelIcons.Forward, "Forward", onForward)
            Box {
                BarAction(MaelIcons.More, "More actions", { more = true })
                DropdownMenu(expanded = more, onDismissRequest = { more = false }, containerColor = colors.bgRaised) {
                    DropdownMenuItem(
                        text = { Text("Mark as unread", style = MaelTheme.type.body) },
                        leadingIcon = { Icon(MaelIcons.Mail, null) },
                        onClick = { more = false; onMarkUnread() },
                    )
                    DropdownMenuItem(
                        text = { Text("Delete", style = MaelTheme.type.body, color = colors.danger) },
                        leadingIcon = { Icon(MaelIcons.Trash, null, tint = colors.danger) },
                        onClick = { more = false; onDelete() },
                    )
                }
            }
        }
    }
}

@Composable
private fun BarAction(icon: ImageVector, label: String, onClick: () -> Unit, active: Boolean = false) {
    val colors = MaelTheme.colors
    IconButton(onClick = onClick) {
        Icon(icon, contentDescription = label, tint = if (active) colors.accentInk else colors.ink)
    }
}
