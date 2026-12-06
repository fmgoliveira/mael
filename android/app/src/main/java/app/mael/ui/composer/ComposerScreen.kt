package app.mael.ui.composer

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.ui.components.GhostButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.MaelTextField
import app.mael.ui.components.TimeSheet
import app.mael.ui.format.formatBytes
import app.mael.ui.nav.Routes
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** The composer: native header fields, the shared editor in a WebView, and a formatting bar above the keyboard. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ComposerScreen(container: AppContainer, route: Routes.Composer, onClose: () -> Unit) {
    val vm: ComposerViewModel = viewModel { ComposerViewModel(container, route) }
    val state by vm.state.collectAsStateWithLifecycle()
    val active by vm.bridge.active.collectAsStateWithLifecycle()
    val colors = MaelTheme.colors
    val context = LocalContext.current
    val snackbar = remember { SnackbarHostState() }
    var scheduling by remember { mutableStateOf(false) }
    var linking by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        if (uris.isNotEmpty()) vm.attach(context.contentResolver, uris)
    }

    LaunchedEffect(colors.isDark) { vm.setDark(colors.isDark) }
    LaunchedEffect(vm) { vm.attachShared(context.contentResolver) }
    LaunchedEffect(vm) { vm.notices.collect { snackbar.showSnackbar(it) } }
    LaunchedEffect(state.problem) { state.problem?.let { snackbar.showSnackbar(it) } }
    BackHandler { vm.close(onClose) }

    Scaffold(
        containerColor = colors.bgRaised,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(state.title, style = MaelTheme.type.heading, color = colors.ink)
                        val status = when (state.status) {
                            SaveStatus.Saving -> "Saving…"
                            SaveStatus.Saved -> "Draft saved"
                            SaveStatus.Idle -> null
                        }
                        status?.let { Text(it, style = MaelTheme.type.caption, color = colors.inkSubtle) }
                    }
                },
                navigationIcon = {
                    IconButton(onClick = { vm.close(onClose) }) { Icon(MaelIcons.Close, contentDescription = "Close and keep draft") }
                },
                actions = {
                    IconButton(onClick = { pick.launch("*/*") }) { Icon(MaelIcons.Attach, contentDescription = "Attach files") }
                    IconButton(onClick = { vm.send(null, onClose) }, enabled = !state.sending && !state.loading) {
                        Icon(MaelIcons.Send, contentDescription = "Send", tint = colors.accentInk)
                    }
                    Box {
                        IconButton(onClick = { more = true }) { Icon(MaelIcons.More, contentDescription = "More") }
                        DropdownMenu(expanded = more, onDismissRequest = { more = false }, containerColor = colors.bgRaised) {
                            DropdownMenuItem(
                                text = { Text("Send later", style = MaelTheme.type.body) },
                                leadingIcon = { Icon(MaelIcons.Snooze, null) },
                                onClick = { more = false; scheduling = true },
                            )
                            DropdownMenuItem(
                                text = { Text("Discard draft", style = MaelTheme.type.body, color = colors.danger) },
                                leadingIcon = { Icon(MaelIcons.Delete, null, tint = colors.danger) },
                                onClick = { more = false; vm.discard(onClose) },
                            )
                        }
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bgRaised),
            )
        },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding).imePadding()) {
            FromRow(state, onPick = vm::chooseIdentity)
            Line()
            AddressRow("To", vm.to, trailing = {
                if (!state.showCc) GhostButton("Cc", vm::toggleCc)
                if (!state.showBcc) GhostButton("Bcc", vm::toggleBcc)
            })
            if (state.showCc) { Line(); AddressRow("Cc", vm.cc) }
            if (state.showBcc) { Line(); AddressRow("Bcc", vm.bcc) }
            Line()
            InlineField("Subject", vm.subject, KeyboardOptions.Default)
            Line()
            if (state.attachments.isNotEmpty() || state.uploading > 0) {
                Attachments(state, onRemove = vm::removeAttachment)
            }
            AndroidView(
                factory = { ctx -> editorWebView(ctx, vm.bridge) },
                onRelease = { view ->
                    vm.bridge.detach()
                    view.destroy()
                },
                modifier = Modifier.weight(1f).fillMaxWidth().testTag("editor"),
            )
            FormatBar(active, onCommand = { cmd -> if (cmd == EditorCommand.Link) linking = true else vm.format(cmd) })
        }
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
        )
    }
    if (linking) {
        LinkDialog(
            onApply = { href ->
                linking = false
                if (href.isBlank()) vm.format(EditorCommand.Unlink) else vm.format(EditorCommand.Link, href.trim())
            },
            onDismiss = { linking = false },
        )
    }
}

@Composable
private fun Line() = HorizontalDivider(color = MaelTheme.colors.line, thickness = Dp.Hairline)

@Composable
private fun FromRow(state: ComposerState, onPick: (String) -> Unit) {
    val colors = MaelTheme.colors
    var open by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("From", style = MaelTheme.type.label, color = colors.inkMuted, modifier = Modifier.width(MaelSpacing.space12))
        Box(Modifier.weight(1f)) {
            val id = state.identity
            val label = id?.let { "${it.name} <${it.email}>" } ?: "Choose an address"
            if (state.identities.size > 1) {
                TextButton(onClick = { open = true }) {
                    Text(label, style = MaelTheme.type.body, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = colors.bgRaised) {
                    state.identities.forEach { i ->
                        DropdownMenuItem(
                            text = { Text("${i.name} <${i.email}>", style = MaelTheme.type.body) },
                            onClick = { open = false; onPick(i.id) },
                        )
                    }
                }
            } else {
                Text(
                    label,
                    style = MaelTheme.type.body,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(vertical = MaelSpacing.space3),
                )
            }
        }
    }
}

@Composable
private fun AddressRow(label: String, state: TextFieldState, trailing: @Composable () -> Unit = {}) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            InlineField(label, state, KeyboardOptions(keyboardType = KeyboardType.Email))
        }
        Row(Modifier.padding(end = MaelSpacing.space2)) { trailing() }
    }
}

/** A borderless one-line field with its label in front, as in the design system's Composer. */
@Composable
private fun InlineField(label: String, state: TextFieldState, keyboard: KeyboardOptions) {
    val colors = MaelTheme.colors
    Row(
        Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = MaelTheme.type.label, color = colors.inkMuted, modifier = Modifier.width(MaelSpacing.space12))
        BasicTextField(
            state = state,
            textStyle = MaelTheme.type.body.copy(color = colors.ink),
            cursorBrush = SolidColor(colors.accent),
            lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = keyboard,
            modifier = Modifier.weight(1f).semantics { contentDescription = label },
        )
    }
}

@Composable
private fun Attachments(state: ComposerState, onRemove: (String) -> Unit) {
    val colors = MaelTheme.colors
    Row(
        Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        state.attachments.forEach { a ->
            Row(
                Modifier
                    .background(colors.bgInset, RoundedCornerShape(MaelRadius.radiusSm))
                    .padding(start = MaelSpacing.space2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MaelIcons.Attach, null, tint = colors.inkMuted, modifier = Modifier.size(MaelSpacing.space4))
                Text(
                    "${a.filename} · ${formatBytes(a.size)}",
                    style = MaelTheme.type.caption,
                    color = colors.ink,
                    maxLines = 1,
                    modifier = Modifier.padding(horizontal = MaelSpacing.space1),
                )
                IconButton(onClick = { onRemove(a.id) }) {
                    Icon(MaelIcons.Close, contentDescription = "Remove ${a.filename}", tint = colors.inkSubtle)
                }
            }
        }
        if (state.uploading > 0) {
            Text("Uploading ${state.uploading}…", style = MaelTheme.type.caption, color = colors.inkSubtle)
        }
    }
}

private data class Tool(val icon: ImageVector, val label: String, val command: EditorCommand, val activeKey: String?)

private val TOOLS = listOf(
    Tool(MaelIcons.Bold, "Bold", EditorCommand.Bold, "bold"),
    Tool(MaelIcons.Italic, "Italic", EditorCommand.Italic, "italic"),
    Tool(MaelIcons.Underline, "Underline", EditorCommand.Underline, "underline"),
    Tool(MaelIcons.ListBullet, "Bulleted list", EditorCommand.BulletList, "bulletList"),
    Tool(MaelIcons.ListNumber, "Numbered list", EditorCommand.OrderedList, "orderedList"),
    Tool(MaelIcons.Quote, "Quote", EditorCommand.Blockquote, "blockquote"),
    Tool(MaelIcons.Link, "Link", EditorCommand.Link, "link"),
)

/** The native formatting bar; it sits on top of the keyboard. */
@Composable
private fun FormatBar(active: Set<String>, onCommand: (EditorCommand) -> Unit) {
    val colors = MaelTheme.colors
    Column(Modifier.background(colors.bgRaised).navigationBarsPadding()) {
        Line()
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = MaelSpacing.space1),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TOOLS.forEach { t ->
                val on = t.activeKey != null && t.activeKey in active
                IconButton(
                    onClick = { onCommand(t.command) },
                    modifier = Modifier
                        .size(MaelSize.sizeControl + MaelSpacing.space4)
                        .semantics { contentDescription = if (on) "${t.label}, on" else t.label },
                ) {
                    Icon(t.icon, contentDescription = null, tint = if (on) colors.accentInk else colors.inkMuted)
                }
            }
        }
    }
}

@Composable
private fun LinkDialog(onApply: (String) -> Unit, onDismiss: () -> Unit) {
    val field = rememberTextFieldState("https://")
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = MaelTheme.colors.bgRaised,
        title = { Text("Link", style = MaelTheme.type.heading) },
        text = {
            MaelTextField(field, label = "Address", keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
        },
        confirmButton = {
            TextButton(onClick = { onApply(field.text.toString().let { if (it == "https://") "" else it }) }) { Text("Apply") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}
