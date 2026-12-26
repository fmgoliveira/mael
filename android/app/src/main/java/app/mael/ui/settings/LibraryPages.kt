package app.mael.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.net.normalizeServerUrl
import app.mael.data.proto.Identity
import app.mael.data.proto.IdentityPatch
import app.mael.data.proto.MessageBody
import app.mael.data.proto.Signature
import app.mael.data.proto.Template
import app.mael.ui.composer.BUILTINS
import app.mael.ui.composer.VarKind
import app.mael.ui.composer.blanksFor
import app.mael.ui.composer.detectVariables
import app.mael.ui.composer.resolveTemplate
import app.mael.ui.composer.sampleContext
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.components.TextField
import app.mael.ui.components.Toggle
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import app.mael.ui.thread.ReaderFrame
import java.util.UUID
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.HttpUrl

/** A new library id (web `newId`: a UUID without dashes). */
internal fun newId(): String = UUID.randomUUID().toString().replace("-", "")

/**
 * Web `Signatures.svelte`: signatures are shared by all devices; each can be the default of an address
 * for new mail or for replies. Edited as HTML with a preview drawn like a message (sandboxed, no scripts).
 */
@Composable
internal fun SignaturesPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val signatures by container.mail.signatures.collectAsStateWithLifecycle(emptyList())
    val (synced, set) = rememberSynced(container)
    var identities by remember { mutableStateOf<List<Identity>>(emptyList()) }
    var reload by remember { mutableIntStateOf(0) }
    var error by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<Signature?>(null) }
    var defaultsOf by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(reload) { runCatching { container.settingsApi.identities() }.onSuccess { identities = it } }
    fun run(fallback: String, block: suspend () -> Unit) = scope.launch {
        runCatching { block() }.onSuccess { error = null }.onFailure { error = it.say(fallback) }
    }

    val e = editing
    if (e != null) {
        SignatureEditor(container, e, onCancel = { editing = null }, onSave = { s ->
            if (s.name.isBlank()) {
                error = "Give the signature a name."
            } else {
                run("Could not save the signature.") {
                    container.settingsApi.saveSignature(s.copy(name = s.name.trim()))
                    editing = null
                }
            }
        }, error = error)
        return
    }
    SettingsScaffold(
        "Signatures",
        onBack,
        hint = "Signatures are shared by all your devices. Choose where each one is used with Default for.",
        action = { Button("New", onClick = { error = null; editing = Signature(newId(), "", "") }, variant = ButtonVariant.Primary, size = ButtonSize.Sm) },
    ) {
        ErrorText(error)
        SettingsCard {
            if (signatures.isEmpty()) SettingsRow("No signatures yet.", first = true)
            signatures.forEachIndexed { i, s ->
                val used = identities.count { it.signatureNew == s.id || it.signatureReply == s.id }
                SettingsRow(s.name, first = i == 0, stacked = true, hint = if (used > 0) "Default for $used ${if (used == 1) "address" else "addresses"}" else null) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                        Button("Default for", onClick = { defaultsOf = if (defaultsOf == s.id) null else s.id }, size = ButtonSize.Sm, variant = if (defaultsOf == s.id) ButtonVariant.Default else ButtonVariant.Ghost)
                        Button("Edit", onClick = { error = null; editing = s }, size = ButtonSize.Sm, variant = ButtonVariant.Ghost)
                        Button("Delete", onClick = { run("Could not delete the signature.") { container.settingsApi.deleteSignature(s.id) } }, size = ButtonSize.Sm, variant = ButtonVariant.Danger)
                    }
                }
                if (defaultsOf == s.id) {
                    identities.forEach { id ->
                        SettingsRow(id.name.ifBlank { id.email }, hint = id.email, stacked = true) {
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space4), verticalAlignment = Alignment.CenterVertically) {
                                DefaultToggle("New mail", id.signatureNew == s.id, "${s.name} for new mail from ${id.email}") { on ->
                                    run("Could not save the default.") {
                                        container.settingsApi.patchIdentity(id.id, IdentityPatch(signatureNew = if (on) s.id else ""))
                                        reload++
                                    }
                                }
                                DefaultToggle("Replies", id.signatureReply == s.id, "${s.name} for replies from ${id.email}") { on ->
                                    run("Could not save the default.") {
                                        container.settingsApi.patchIdentity(id.id, IdentityPatch(signatureReply = if (on) s.id else ""))
                                        reload++
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        SectionLabel("Placement")
        SettingsCard {
            SettingsRow("Above the quoted text in replies", first = true) {
                Toggle(synced.signatureAbove, { set("signatureAbove", JsonPrimitive(it)) }, "Signature above the quoted text")
            }
            SettingsRow("Put \"-- \" before it in the plain-text version") {
                Toggle(synced.signatureDelimiter, { set("signatureDelimiter", JsonPrimitive(it)) }, "Signature delimiter")
            }
        }
    }
}

@Composable
private fun DefaultToggle(text: String, on: Boolean, label: String, onChange: (Boolean) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        Toggle(on, onChange, label)
        Text(text, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
    }
}

@Composable
private fun SignatureEditor(container: AppContainer, start: Signature, onCancel: () -> Unit, onSave: (Signature) -> Unit, error: String?) {
    val name = rememberTextFieldState(start.name)
    val html = rememberTextFieldState(start.html)
    val server by produceState<HttpUrl?>(null) { value = container.auth.session.first()?.serverUrl?.let(::normalizeServerUrl) }
    SettingsScaffold(if (start.name.isBlank()) "New signature" else "Edit signature", onCancel, back = "Back to signatures") {
        Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
            TextField(name, "Name", placeholder = "Work")
            TextField(
                html,
                "HTML",
                placeholder = "Paste or write the signature as HTML. Inline styles and tables work in every mail app.",
                singleLine = false,
                minHeight = 180.dp,
                textStyle = MaelTheme.type.label.copy(fontFamily = FontFamily.Monospace),
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false),
            )
            val srv = server
            if (html.text.isNotBlank() && srv != null) {
                Text("Preview", style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
                // Untrusted markup like any mail: the locked-down reader, no scripts, no remote images.
                ReaderFrame(MessageBody(messageId = "signature", html = html.text.toString(), attachments = emptyList()), false, srv, container.baseHttp, container.apiHttp, signature = true)
            }
        }
        ErrorText(error)
        Actions {
            Button("Cancel", onClick = onCancel, variant = ButtonVariant.Ghost)
            Button("Save", onClick = { onSave(start.copy(name = name.text.toString(), html = html.text.toString())) }, variant = ButtonVariant.Primary)
        }
    }
}

/** Web `Templates.svelte`: ready-made messages with an optional subject; edited as plain paragraphs. */
@Composable
internal fun TemplatesPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var templates by remember { mutableStateOf<List<Template>?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    var error by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<Template?>(null) }
    LaunchedEffect(reload) {
        runCatching { container.settingsApi.templates() }.onSuccess { templates = it }.onFailure { error = "Could not load templates." }
    }
    fun run(fallback: String, block: suspend () -> Unit) = scope.launch {
        runCatching { block() }.onSuccess { error = null; reload++ }.onFailure { error = it.say(fallback) }
    }
    val e = editing
    if (e != null) {
        val name = rememberTextFieldState(e.name)
        val subject = rememberTextFieldState(e.subject.orEmpty())
        val text = rememberTextFieldState(templateText(e.html))
        SettingsScaffold(if (e.name.isBlank()) "New template" else "Edit template", { editing = null }, back = "Back to templates") {
            Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
                TextField(name, "Name", placeholder = "Thanks, received")
                TextField(subject, "Subject (optional)", placeholder = "Leave empty to keep the conversation's subject")
                TextField(text, "Message", singleLine = false, minHeight = 200.dp, placeholder = "Hi {{first_name}},\n\nThanks for your message…")
                val found = detectVariables(subject.text.toString() + "\n" + text.text.toString())
                if (found.isNotEmpty()) {
                    Text(
                        found.joinToString("  ") { v -> "{{" + v.token + "}}" + if (v.kind == VarKind.Unknown) " (unknown, left as typed)" else "" },
                        style = MaelTheme.type.label,
                        color = if (found.any { it.kind == VarKind.Unknown }) MaelTheme.colors.danger else MaelTheme.colors.accent,
                    )
                }
                Text(
                    "A blank line starts a new paragraph. Variables are filled in when the template is inserted: " +
                        BUILTINS.joinToString(", ") { "{{$it}}" } +
                        ". {{?label}} or {{?label|default}} asks for a value. \\{{ keeps the braces.",
                    style = MaelTheme.type.label,
                    color = MaelTheme.colors.inkSubtle,
                )
                var preview by remember { mutableStateOf(false) }
                Button(if (preview) "Hide preview" else "Preview with sample values", onClick = { preview = !preview }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
                if (preview) {
                    val ctx = sampleContext()
                    val values = blanksFor(listOf(subject.text.toString(), text.text.toString()), ctx).associate { it.key to it.default.ifEmpty { "[${it.label}]" } }
                    Text(
                        resolveTemplate(subject.text.toString(), ctx, values, false).let { if (it.isBlank()) "" else it + "\n\n" } +
                            resolveTemplate(text.text.toString(), ctx, values, false),
                        style = MaelTheme.type.body,
                        color = MaelTheme.colors.ink,
                    )
                }
            }
            ErrorText(error)
            Actions {
                Button("Cancel", onClick = { editing = null }, variant = ButtonVariant.Ghost)
                Button("Save", onClick = {
                    if (name.text.isBlank()) {
                        error = "Give the template a name."
                    } else {
                        run("Could not save the template.") {
                            container.settingsApi.saveTemplate(
                                Template(e.id, name.text.toString().trim(), subject.text.toString().trim().ifEmpty { null }, templateHtml(text.text.toString())),
                            )
                            editing = null
                        }
                    }
                }, variant = ButtonVariant.Primary)
            }
        }
        return
    }
    SettingsScaffold(
        "Templates",
        onBack,
        hint = "Insert one from the composer. Templates are shared by all your devices.",
        action = { Button("New", onClick = { error = null; editing = Template(newId(), "", null, "") }, variant = ButtonVariant.Primary, size = ButtonSize.Sm) },
    ) {
        ErrorText(error)
        SettingsCard {
            val list = templates
            when {
                list == null -> SettingsRow("Loading…", first = true)
                list.isEmpty() -> SettingsRow("No templates yet.", first = true)
                else -> list.forEachIndexed { i, t ->
                    SettingsRow(t.name, hint = t.subject ?: templateText(t.html).take(80), first = i == 0, onClick = { error = null; editing = t }) {
                        Button("Delete", onClick = { run("Could not delete the template.") { container.settingsApi.deleteTemplate(t.id) } }, variant = ButtonVariant.Danger, size = ButtonSize.Sm)
                    }
                }
            }
        }
    }
}
