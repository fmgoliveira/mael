package app.mael.ui.composer

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.ui.semantics.heading
import app.mael.ui.components.TouchTarget
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.ui.components.Avatar
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Canvas
import app.mael.ui.components.Dialog
import app.mael.ui.components.Dropdown
import app.mael.ui.components.Hairline
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.MenuItem
import app.mael.ui.components.Popover
import app.mael.ui.components.Sheet
import app.mael.ui.components.TextField
import app.mael.ui.components.TimeSheet
import app.mael.ui.components.ToastHost
import app.mael.ui.components.maelShadow
import app.mael.ui.components.panel
import app.mael.ui.components.popSurface
import app.mael.ui.format.formatBytes
import app.mael.ui.nav.Routes
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * The composer (web `ComposeDock`, full screen as on a narrow window): a header with close, title and the
 * save status; the address fields in one card; the shared editor in a WebView on its own card; and a
 * floating dock over the keyboard with formatting, signature, template and Send with its send-later sheet.
 */
@Composable
fun ComposerScreen(container: AppContainer, route: Routes.Composer, onClose: () -> Unit, onOpenSettings: () -> Unit = {}) {
    val vm: ComposerViewModel = viewModel { ComposerViewModel(container, route) }
    val state by vm.state.collectAsStateWithLifecycle()
    val active by vm.bridge.active.collectAsStateWithLifecycle()
    val colors = MaelTheme.colors
    val context = LocalContext.current
    val toasts = remember { SnackbarHostState() }
    var scheduling by remember { mutableStateOf(false) }
    var linking by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    var availability by remember { mutableStateOf(false) }
    val calendarEnabled by container.calendarEnabled.collectAsStateWithLifecycle()
    val synced by container.mail.settings.collectAsStateWithLifecycle(app.mael.data.settings.SyncedSettings())
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        if (uris.isNotEmpty()) vm.attach(context.contentResolver, uris)
    }

    LaunchedEffect(colors.isDark) { vm.setDark(colors.isDark) }
    LaunchedEffect(vm) { vm.attachShared(context.contentResolver) }
    LaunchedEffect(vm) { vm.notices.collect { toasts.showSnackbar(it) } }
    BackHandler { vm.close(onClose) }

    Canvas(Modifier.fillMaxSize()) {
        Column(
            Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime)),
        ) {
            Header(state, onClose = { vm.close(onClose) }, onAttach = { pick.launch("*/*") }, onMore = { more = true })
            Column(Modifier.weight(1f).padding(horizontal = MaelSpacing.space3), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                Fields(state, vm)
                Column(Modifier.weight(1f).fillMaxWidth().panel(colors)) {
                    if (state.attachments.isNotEmpty() || state.uploading > 0) {
                        Attachments(state, onRemove = vm::removeAttachment, onLink = { vm.linkAttachments(listOf(it)) })
                        Hairline(Modifier.fillMaxWidth().height(1.dp))
                    }
                    LinkOffer(state, vm)
                    if (state.links.isNotEmpty()) LinksList(state.links)
                    AndroidView(
                        factory = { ctx -> editorWebView(ctx, vm.bridge, vm.pictures) },
                        onRelease = { view ->
                            vm.bridge.detach(view.tag as? ScriptRunner)
                            view.destroy()
                        },
                        modifier = Modifier.weight(1f).fillMaxWidth().testTag("editor"),
                    )
                }
            }
            val mentions by vm.mentionResults.collectAsStateWithLifecycle()
            if (mentions.isNotEmpty()) {
                Column(
                    Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3).popSurface(colors).padding(MaelSpacing.space1).semantics { contentDescription = "People to mention" },
                ) {
                    mentions.forEach { c ->
                        MenuItem(
                            text = c.name ?: c.email,
                            onClick = { vm.pickMention(c) },
                            icon = MaelIcons.User,
                            trailing = if (c.name != null) {
                                { Text(c.email, style = MaelTheme.type.caption, color = colors.inkSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 160.dp)) }
                            } else {
                                null
                            },
                        )
                    }
                }
            }
            state.problem?.let {
                Text(
                    it,
                    style = MaelTheme.type.label,
                    color = colors.danger,
                    modifier = Modifier.padding(horizontal = MaelSpacing.space5, vertical = MaelSpacing.space1).semantics { },
                )
            }
            Dock(
                state,
                active,
                sending = state.sending || state.loading,
                onCommand = { cmd, arg -> if (cmd == EditorCommand.Link) linking = true else vm.format(cmd, arg) },
                onSignature = vm::chooseSignature,
                onTemplate = vm::applyTemplate,
                onSend = { vm.send(null, onClose) },
                onLater = { scheduling = true },
            )
        }
        ToastHost(toasts, Modifier.align(Alignment.BottomCenter))
    }

    Sheet(more, onDismiss = { more = false }) {
        MenuItem("Send later", onClick = { more = false; scheduling = true }, icon = MaelIcons.Clock)
        MenuItem("Insert availability", onClick = { more = false; availability = true }, icon = MaelIcons.Calendar)
        MenuItem("Discard draft", onClick = { more = false; vm.discard(onClose) }, icon = MaelIcons.Trash, danger = true)
    }
    if (availability) {
        AvailabilitySheet(
            container = container,
            synced = synced,
            enabled = calendarEnabled,
            onInsert = { lead, items -> vm.insertList(lead, items) },
            onOpenSettings = onOpenSettings,
            onDismiss = { availability = false },
        )
    }
    if (scheduling) {
        TimeSheet(
            title = "Send later",
            snooze = false,
            onPick = { p ->
                scheduling = false
                vm.send(p.at, onClose)
            },
            onDismiss = { scheduling = false },
        ) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
            ) {
                Text("Remind me if nobody answers", style = MaelTheme.type.body, color = colors.ink, modifier = Modifier.weight(1f))
                Dropdown(state.remindDays, REMINDERS, "Remind me if nobody answers", vm::setRemind, up = true)
            }
        }
    }
    state.preSend?.let { p ->
        PreSendDialog(
            p,
            onBack = vm::dismissPreSend,
            onSend = { vm.send(p.at, onClose, confirmed = true) },
            onTrust = { email -> vm.trustRecipient(email) { left -> vm.send(left.at, onClose, confirmed = true) } },
        )
    }
    state.templateFill?.let { f ->
        TemplateFillDialog(f, onInsert = { vm.insertTemplate(f.template, it) }, onDismiss = vm::cancelTemplateFill)
    }
    LinkDialog(
        visible = linking,
        onApply = { href ->
            linking = false
            if (href.isBlank()) vm.format(EditorCommand.Unlink) else vm.format(EditorCommand.Link, href.trim())
        },
        onDismiss = { linking = false },
    )
}

/** Web SendMenu's reminder choices. */
private val REMINDERS: List<Pair<Int?, String>> =
    listOf<Pair<Int?, String>>(null to "No reminder") + listOf(1, 2, 3, 5, 7, 14).map { d -> d to "In $d ${if (d == 1) "day" else "days"}" }

@Composable
private fun Header(state: ComposerState, onClose: () -> Unit, onAttach: () -> Unit, onMore: () -> Unit) {
    val colors = MaelTheme.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = MaelSpacing.space1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(MaelIcons.X, "Close and keep the draft", onClick = onClose)
        Column(Modifier.weight(1f).padding(horizontal = MaelSpacing.space1)) {
            Text(state.title, style = MaelTheme.type.heading, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
            val status = when {
                state.sending -> "Sending…"
                state.status == SaveStatus.Saving -> "Saving…"
                state.status == SaveStatus.Saved -> "Draft saved"
                else -> null
            }
            if (status != null) Text(status, style = MaelTheme.type.caption, color = colors.inkSubtle)
        }
        IconButton(MaelIcons.Paperclip, "Attach files", onClick = onAttach)
        IconButton(MaelIcons.More, "More", onClick = onMore)
    }
}

/** From, To (with Cc and Bcc), Subject: rows on one card, separated by hairlines (web `.fields`). */
@Composable
private fun Fields(state: ComposerState, vm: ComposerViewModel) {
    val colors = MaelTheme.colors
    val contacts by vm.contacts.collectAsStateWithLifecycle()
    var focused by remember { mutableStateOf<TextFieldState?>(null) }
    val focus: (TextFieldState, Boolean) -> Unit = { f, on -> if (on) focused = f else if (focused == f) focused = null }
    Column(Modifier.fillMaxWidth().panel(colors)) {
        if (state.identities.size > 1) {
            FieldRow("From") {
                Dropdown(
                    state.identityId,
                    state.identities.map { it.id to if (it.name.isNotBlank()) "${it.name} <${it.email}>" else it.email },
                    "From",
                    vm::chooseIdentity,
                    Modifier.weight(1f),
                    placeholder = "Choose an address",
                    flat = true,
                )
            }
            Hairline(Modifier.fillMaxWidth().height(1.dp))
        }
        FieldRow("To") {
            RecipientField("To", vm.to, Modifier.weight(1f), onFocus = { focus(vm.to, it) })
            if (!state.showCc) Button("Cc", onClick = vm::toggleCc, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
            if (!state.showBcc) Button("Bcc", onClick = vm::toggleBcc, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
        }
        Suggestions(vm.to, contacts, focused == vm.to)
        if (state.showCc) {
            Hairline(Modifier.fillMaxWidth().height(1.dp))
            FieldRow("Cc") { RecipientField("Cc", vm.cc, Modifier.weight(1f), onFocus = { focus(vm.cc, it) }) }
            Suggestions(vm.cc, contacts, focused == vm.cc)
        }
        if (state.showBcc) {
            Hairline(Modifier.fillMaxWidth().height(1.dp))
            FieldRow("Bcc") { RecipientField("Bcc", vm.bcc, Modifier.weight(1f), onFocus = { focus(vm.bcc, it) }) }
            Suggestions(vm.bcc, contacts, focused == vm.bcc)
        }
        Hairline(Modifier.fillMaxWidth().height(1.dp))
        FieldRow(null) {
            InlineField("Subject", vm.subject, KeyboardOptions.Default, Modifier.weight(1f), placeholder = "Subject", strong = true)
        }
    }
}

@Composable
private fun FieldRow(label: String?, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(start = MaelSpacing.space4, end = MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
    ) {
        if (label != null) Text(label, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted, modifier = Modifier.width(44.dp))
        content()
    }
}

/** A borderless one-line field, as in the design system's Composer. */
@Composable
private fun InlineField(
    label: String,
    state: TextFieldState,
    keyboard: KeyboardOptions,
    modifier: Modifier,
    placeholder: String? = null,
    strong: Boolean = false,
    onFocus: (Boolean) -> Unit = {},
) {
    val colors = MaelTheme.colors
    val style = (if (strong) MaelTheme.type.bodyStrong else MaelTheme.type.body).copy(color = colors.ink)
    BasicTextField(
        state = state,
        textStyle = style,
        cursorBrush = SolidColor(colors.accent),
        lineLimits = TextFieldLineLimits.SingleLine,
        keyboardOptions = keyboard,
        // The whole 44dp row height takes the tap, not only the line of text.
        modifier = modifier.defaultMinSize(minHeight = TouchTarget).onFocusChanged { onFocus(it.isFocused) }.semantics { contentDescription = label },
        decorator = { inner ->
            Box(Modifier.defaultMinSize(minHeight = TouchTarget), contentAlignment = Alignment.CenterStart) {
                if (placeholder != null && state.text.isEmpty()) Text(placeholder, style = style.copy(color = colors.inkSubtle))
                inner()
            }
        },
    )
}

/** People matching what is being typed in a recipient field (web `RecipientField` suggestions). */
@Composable
private fun Suggestions(field: TextFieldState, contacts: List<Contact>, shown: Boolean) {
    if (!shown) return
    val text = field.text.toString()
    val matches = remember(text, contacts) {
        suggest(contacts, typedToken(text), parseAddresses(text).first.map { it.email.lowercase() }.toSet(), limit = 4)
    }
    if (matches.isEmpty()) return
    val colors = MaelTheme.colors
    Column(Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space1).padding(bottom = MaelSpacing.space1).semantics { contentDescription = "Suggestions" }) {
        matches.forEach { c ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 44.dp)
                    .clip(RoundedCornerShape(MaelRadius.radiusMd))
                    .clickable(role = Role.Button) { field.setTextAndPlaceCursorAtEnd(completeToken(text, c.address)) }
                    .padding(horizontal = MaelSpacing.space3),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
            ) {
                Avatar(c.address, size = 28.dp)
                Column(Modifier.weight(1f)) {
                    Text(c.name ?: c.email, style = MaelTheme.type.body, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (c.name != null) Text(c.email, style = MaelTheme.type.caption, color = colors.inkMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@Composable
private fun Attachments(state: ComposerState, onRemove: (String) -> Unit, onLink: (String) -> Unit) {
    val colors = MaelTheme.colors
    Row(
        Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        state.attachments.forEach { a ->
            Row(
                Modifier
                    .clip(RoundedCornerShape(MaelRadius.radiusSm))
                    .background(colors.bgInset)
                    .padding(start = MaelSpacing.space2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MaelIcons.Paperclip, size = 14.dp, tint = colors.inkMuted)
                Text(
                    "${a.filename} · ${formatBytes(a.size)}",
                    style = MaelTheme.type.caption,
                    color = colors.ink,
                    maxLines = 1,
                    modifier = Modifier.padding(horizontal = MaelSpacing.space1),
                )
                if (a.contentId == null) IconButton(MaelIcons.Link, "Send ${a.filename} as a link", onClick = { onLink(a.id) }, iconSize = 14.dp)
                IconButton(MaelIcons.X, "Remove ${a.filename}", onClick = { onRemove(a.id) }, iconSize = 14.dp)
            }
        }
        if (state.uploading > 0) {
            Text("Uploading ${state.uploading}…", style = MaelTheme.type.caption, color = colors.inkSubtle)
        }
    }
}

/** Suggests a download link when the attachments add up to more than the person's threshold (#120). */
@Composable
private fun LinkOffer(state: ComposerState, vm: ComposerViewModel) {
    val total = attachedBytes(state.attachments)
    if (state.linkDeclined || state.attachments.isEmpty() || total <= state.shareThresholdMb * 1024L * 1024) return
    val colors = MaelTheme.colors
    Column(Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        Text(
            "Send these files (${bytesText(total)}) as a link? Big attachments often bounce.",
            style = MaelTheme.type.label,
            color = colors.ink,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
            Text("It expires in", style = MaelTheme.type.caption, color = colors.inkMuted)
            Dropdown(
                value = state.linkDays,
                options = EXPIRY_DAYS.map { it to expiryLabel(it) },
                label = "Link expiry",
                onChange = vm::setLinkDays,
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
            Button("Send as link", onClick = { vm.linkAttachments() }, variant = ButtonVariant.Primary, size = ButtonSize.Sm)
            Button("Keep as attachments", onClick = vm::declineLink, size = ButtonSize.Sm)
        }
        Text(
            "Anyone with the link can download it. It only works while your Mael server is running.",
            style = MaelTheme.type.caption,
            color = colors.inkSubtle,
        )
    }
    Hairline(Modifier.fillMaxWidth().height(1.dp))
}

/** Files already turned into links, with when each stops working. */
@Composable
private fun LinksList(links: List<LinkedFile>) {
    val colors = MaelTheme.colors
    val fmt = remember { java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM) }
    Column(Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2)) {
        Text("Download links", style = MaelTheme.type.caption, color = colors.inkSubtle)
        links.forEach { f ->
            Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
                Icon(MaelIcons.Link, size = 14.dp, tint = colors.inkMuted)
                Text(
                    "${f.filename} · ${bytesText(f.size)} · until ${fmt.format(java.util.Date(f.expiresAt))}",
                    style = MaelTheme.type.caption,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
    Hairline(Modifier.fillMaxWidth().height(1.dp))
}

private data class Tool(val icon: ImageVector, val label: String, val command: EditorCommand, val activeKey: String?)

private val TOOLS = listOf(
    Tool(MaelIcons.Bold, "Bold", EditorCommand.Bold, "bold"),
    Tool(MaelIcons.Italic, "Italic", EditorCommand.Italic, "italic"),
    Tool(MaelIcons.Underline, "Underline", EditorCommand.Underline, "underline"),
    Tool(MaelIcons.Strike, "Strikethrough", EditorCommand.Strike, "strike"),
    Tool(MaelIcons.List, "Bulleted list", EditorCommand.BulletList, "bulletList"),
    Tool(MaelIcons.ListOrdered, "Numbered list", EditorCommand.OrderedList, "orderedList"),
    Tool(MaelIcons.Quote, "Quote", EditorCommand.Blockquote, "blockquote"),
    Tool(MaelIcons.Code, "Code", EditorCommand.Code, "code"),
    Tool(MaelIcons.Link, "Link", EditorCommand.Link, "link"),
)

/** Web `EditorPane` text sizes. */
private val SIZES = listOf("small" to "Small", "normal" to "Normal", "large" to "Large", "huge" to "Huge")

/** Web `TEXT_COLORS` tokens after Default (`ink`), in the order of [app.mael.ui.theme.MaelColors.labelInk]. */
private val COLOR_TOKENS = listOf("gray", "brown", "orange", "yellow", "green", "blue", "purple", "pink", "red")

/**
 * The floating dock over the keyboard: formatting first, then signature, template and Send with the
 * send-later arrow (web footer and `SendMenu`).
 */
@Composable
private fun Dock(
    state: ComposerState,
    active: Set<String>,
    sending: Boolean,
    onCommand: (EditorCommand, String?) -> Unit,
    onSignature: (String?) -> Unit,
    onTemplate: (String) -> Unit,
    onSend: () -> Unit,
    onLater: () -> Unit,
) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusLg)
    Column(
        Modifier
            .padding(MaelSpacing.space3)
            .fillMaxWidth()
            .maelShadow(colors.shadowPop, shape)
            .clip(shape)
            .background(colors.bgRaised.copy(alpha = 0.94f), shape),
    ) {
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = MaelSpacing.space1),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(MaelIcons.Undo, "Undo", onClick = { onCommand(EditorCommand.Undo, null) })
            IconButton(MaelIcons.Redo, "Redo", onClick = { onCommand(EditorCommand.Redo, null) })
            Divider()
            TOOLS.forEach { t ->
                val on = t.activeKey != null && t.activeKey in active
                IconButton(t.icon, t.label, onClick = { onCommand(t.command, null) }, active = on)
            }
            Divider()
            SizeMenu { onCommand(EditorCommand.Size, it) }
            ColorMenu { onCommand(EditorCommand.Color, it) }
            IconButton(MaelIcons.Minus, "Clear formatting", onClick = { onCommand(EditorCommand.Clear, null) })
        }
        Hairline(Modifier.fillMaxWidth().height(1.dp))
        Row(
            Modifier.fillMaxWidth().padding(MaelSpacing.space2),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        ) {
            // Bounded (no scroll): the dropdowns ellipsize their choice instead of collapsing.
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3), verticalAlignment = Alignment.CenterVertically) {
                if (state.signatures.isNotEmpty()) {
                    Dropdown(
                        state.signatureId,
                        listOf<Pair<String?, String>>(null to "No signature") + state.signatures.map { it.id to it.name },
                        "Signature",
                        onSignature,
                        Modifier.weight(1f, fill = false),
                        up = true,
                        flat = true,
                    )
                }
                if (state.templates.isNotEmpty()) {
                    Dropdown<String?>(
                        null,
                        state.templates.map { it.id to it.name },
                        "Insert template",
                        { id -> id?.let(onTemplate) },
                        Modifier.weight(1f, fill = false),
                        placeholder = "Template…",
                        up = true,
                        flat = true,
                    )
                }
            }
            SendButton(enabled = !sending, remind = state.remindDays != null, onSend = onSend, onLater = onLater)
        }
    }
}

@Composable
private fun Divider() {
    Box(Modifier.padding(horizontal = MaelSpacing.space1).width(1.dp).height(20.dp).background(MaelTheme.colors.line))
}

/** Send, and the arrow that opens Send later (with a dot when a reminder is set), as one pill. */
@Composable
private fun SendButton(enabled: Boolean, remind: Boolean, onSend: () -> Unit, onLater: () -> Unit) {
    val colors = MaelTheme.colors
    Row(verticalAlignment = Alignment.CenterVertically) {
        Button(
            onClick = onSend,
            variant = ButtonVariant.Primary,
            enabled = enabled,
            shape = RoundedCornerShape(topStart = MaelRadius.radiusMd, bottomStart = MaelRadius.radiusMd),
        ) {
            Icon(MaelIcons.Send, size = 16.dp, tint = colors.onAccent)
            Spacer(Modifier.width(MaelSpacing.space2))
            Text("Send", style = MaelTheme.type.bodyStrong, color = colors.onAccent)
        }
        Spacer(Modifier.width(1.dp))
        Box {
            Button(
                onClick = onLater,
                variant = ButtonVariant.Primary,
                enabled = enabled,
                shape = RoundedCornerShape(topEnd = MaelRadius.radiusMd, bottomEnd = MaelRadius.radiusMd),
                modifier = Modifier.semantics { contentDescription = "Send later or add a reminder" },
            ) {
                Icon(MaelIcons.ChevronUp, size = 16.dp, tint = colors.onAccent)
            }
            if (remind) {
                Box(
                    Modifier.align(Alignment.TopEnd).padding(MaelSpacing.space1).size(8.dp)
                        .background(colors.onAccent, CircleShape),
                )
            }
        }
    }
}

@Composable
private fun SizeMenu(onPick: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(MaelIcons.Rows, "Text size", onClick = { open = true })
        Popover(open, onDismiss = { open = false }, up = true) {
            SIZES.forEach { (value, label) -> MenuItem(label, onClick = { open = false; onPick(value) }) }
        }
    }
}

@Composable
private fun ColorMenu(onPick: (String) -> Unit) {
    val colors = MaelTheme.colors
    var open by remember { mutableStateOf(false) }
    Box {
        Box(
            Modifier
                .size(44.dp)
                .clip(RoundedCornerShape(MaelRadius.radiusMd))
                .clickable(role = Role.Button) { open = true }
                .semantics { contentDescription = "Text colour" },
            contentAlignment = Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text("A", style = MaelTheme.type.bodyStrong, color = colors.ink)
                Box(Modifier.size(width = 14.dp, height = 3.dp).background(colors.ink, RoundedCornerShape(2.dp)))
            }
        }
        Popover(open, onDismiss = { open = false }, up = true) {
            val all = listOf("ink" to colors.ink) + COLOR_TOKENS.mapIndexed { i, t -> "label-$t-ink" to colors.labelInk[i] }
            all.chunked(5).forEach { row ->
                Row(Modifier.padding(MaelSpacing.space1), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                    row.forEach { (token, c) ->
                        Box(
                            Modifier
                                .size(32.dp)
                                .clip(CircleShape)
                                .background(c)
                                .border(1.dp, colors.line, CircleShape)
                                .clickable(role = Role.Button) { open = false; onPick(token) }
                                .semantics { contentDescription = if (token == "ink") "Default colour" else token.removePrefix("label-").removeSuffix("-ink").replaceFirstChar { it.uppercase() } },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun LinkDialog(visible: Boolean, onApply: (String) -> Unit, onDismiss: () -> Unit) {
    val field = rememberTextFieldState("https://")
    Dialog(
        visible = visible,
        onDismiss = onDismiss,
        title = "Link",
        actions = {
            Button("Cancel", onClick = onDismiss, variant = ButtonVariant.Ghost)
            Button("Apply", onClick = { onApply(field.text.toString().let { if (it == "https://") "" else it }) }, variant = ButtonVariant.Primary)
        },
    ) {
        TextField(field, "Address", modifier = Modifier.widthIn(min = 240.dp), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
        Text("Leave it empty to remove the link.", style = MaelTheme.type.label, color = MaelTheme.colors.inkSubtle)
    }
}

/** Asks for the blanks of a template before it is inserted: one field each, in order of appearance. */
@Composable
private fun TemplateFillDialog(fill: TemplateFill, onInsert: (Map<String, String>) -> Unit, onDismiss: () -> Unit) {
    val fields = remember(fill) { fill.blanks.map { TextFieldState(it.default) } }
    val first = remember { FocusRequester() }
    fun submit() = onInsert(fill.blanks.indices.associate { fill.blanks[it].key to fields[it].text.toString() })
    Dialog(
        visible = true,
        onDismiss = onDismiss,
        title = "Fill in \u201c${fill.template.name}\u201d",
        actions = {
            Button("Cancel", onClick = onDismiss, variant = ButtonVariant.Ghost)
            Button("Insert", onClick = ::submit, variant = ButtonVariant.Primary)
        },
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
            fill.blanks.forEachIndexed { i, b ->
                TextField(
                    fields[i],
                    b.label,
                    modifier = Modifier.then(if (i == 0) Modifier.focusRequester(first) else Modifier),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    onKeyboardAction = { submit() },
                )
            }
        }
    }
    LaunchedEffect(fill) { runCatching { first.requestFocus() } }
}

/** Lists what the pre-send checks found; nothing here blocks, "Send anyway" always goes. */
@Composable
private fun PreSendDialog(pending: PendingSend, onBack: () -> Unit, onSend: () -> Unit, onTrust: (String) -> Unit) {
    val colors = MaelTheme.colors
    Dialog(
        visible = true,
        onDismiss = onBack,
        title = "Before you send",
        actions = {
            Button("Send anyway", onClick = onSend, variant = ButtonVariant.Ghost)
            Button("Go back", onClick = onBack, variant = ButtonVariant.Primary)
        },
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
            for (f in pending.findings) {
                Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                    Text(f.text, style = MaelTheme.type.body, color = colors.ink)
                    Text(f.why, style = MaelTheme.type.label, color = colors.inkMuted)
                    f.trust?.let { email ->
                        Button("Don\u2019t warn about this recipient again", onClick = { onTrust(email) }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
                    }
                }
            }
        }
    }
}
