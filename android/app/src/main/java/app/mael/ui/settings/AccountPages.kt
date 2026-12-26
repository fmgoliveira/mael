package app.mael.ui.settings

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.net.ApiException
import app.mael.data.proto.Account
import app.mael.data.proto.AccountPatch
import app.mael.data.proto.AccountStatus
import app.mael.data.proto.ConnectionSecurity
import app.mael.data.proto.CreateAccountRequest
import app.mael.data.proto.Identity
import app.mael.data.proto.IdentityKind
import app.mael.data.proto.IdentityPatch
import app.mael.data.proto.ImapSettings
import app.mael.data.proto.OAuthProviders
import app.mael.data.proto.Provider
import app.mael.ui.components.AccountDot
import app.mael.ui.components.Banner
import app.mael.ui.components.BannerTone
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Dialog
import app.mael.ui.components.Dropdown
import app.mael.ui.components.IconButton
import app.mael.ui.components.LabelChip
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SecureField
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.Seg
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.components.Sheet
import app.mael.ui.components.TextField
import app.mael.ui.components.Toggle
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.launch

/** What a failed call says to the person: the server's message when it sent one. */
internal fun Throwable.say(fallback: String): String =
    (this as? ApiException)?.error?.message?.takeIf { it.isNotBlank() } ?: fallback

/** Web `statusText`: a plain sentence for each account status. */
internal fun statusText(s: AccountStatus): String = when (s) {
    AccountStatus.Ok -> "Connected"
    AccountStatus.Syncing -> "Connecting and syncing…"
    AccountStatus.AuthError -> "The mail server rejected the username or password. Check them, or use an app password."
    AccountStatus.Offline -> "Cannot reach the mail server. Mael keeps retrying."
}

/** Opens [url] in the browser (OAuth consent finishes there and returns to your server's page). */
internal fun android.content.Context.openUrl(url: String) =
    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

/**
 * Web `Accounts.svelte`: every connected account with its colour, name and status; reorder with the
 * arrows, rename and recolour in a sheet, reconnect a Google or Microsoft account, remove one.
 */
@Composable
internal fun AccountsPage(container: AppContainer, onBack: () -> Unit) {
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var error by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<Account?>(null) }
    var removing by remember { mutableStateOf<Account?>(null) }
    var adding by remember { mutableStateOf(false) }
    // Back from the browser after a sign-in: fetch the new account now.
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { scope.launch { runCatching { container.engine.syncNow() } } }

    if (adding) {
        AddAccountPage(container, onDone = { adding = false })
        return
    }

    fun run(fallback: String, block: suspend () -> Unit) = scope.launch {
        runCatching { block() }.onSuccess { error = null }.onFailure { error = it.say(fallback) }
    }
    fun move(a: Account, by: Int) {
        val ids = accounts.map { it.id }.toMutableList()
        val i = ids.indexOf(a.id)
        val j = i + by
        if (j !in ids.indices) return
        ids[i] = ids[j].also { ids[j] = ids[i] }
        run("Could not save the order.") { container.settingsApi.orderAccounts(ids) }
    }

    SettingsScaffold(
        "Accounts",
        onBack,
        hint = "Mailboxes connected to your Mael server. They are the same on every device.",
        action = { Button("Add", onClick = { adding = true }, variant = ButtonVariant.Primary, size = ButtonSize.Sm, icon = MaelIcons.Plus) },
    ) {
        ErrorText(error)
        SettingsCard {
            if (accounts.isEmpty()) SettingsRow("No accounts yet.", hint = "Add one to start receiving mail.", first = true)
            accounts.forEachIndexed { i, a ->
                SettingsRow(
                    a.name,
                    hint = a.email + if (a.status != AccountStatus.Ok) "\n" + statusText(a.status) else "",
                    first = i == 0,
                    onClick = { editing = a },
                    lead = { AccountDot(MaelTheme.colors.account(a.color - 1)) },
                ) {
                    IconButton(MaelIcons.ChevronUp, "Move ${a.name} up", onClick = { move(a, -1) }, enabled = i > 0)
                    IconButton(MaelIcons.ChevronDown, "Move ${a.name} down", onClick = { move(a, 1) }, enabled = i < accounts.lastIndex)
                }
            }
        }
        Text(
            "Tap an account to rename it, change its colour, reconnect or remove it.",
            style = MaelTheme.type.label,
            color = MaelTheme.colors.inkSubtle,
            modifier = Modifier.padding(top = MaelSpacing.space2, start = MaelSpacing.space1),
        )
    }

    val a = editing?.let { e -> accounts.firstOrNull { it.id == e.id } }
    Sheet(visible = a != null, onDismiss = { editing = null }, title = a?.email) {
        if (a != null) {
            AccountEditor(
                account = a,
                onRename = { name -> run("Could not save the change.") { container.settingsApi.patchAccount(a.id, AccountPatch(name = name)) } },
                onColour = { c -> run("Could not save the change.") { container.settingsApi.patchAccount(a.id, AccountPatch(color = c)) } },
                onReconnect = {
                    run("Could not start the sign-in.") {
                        context.openUrl(container.settingsApi.oauthStart(if (a.provider == Provider.Gmail) "google" else "microsoft", a.id))
                    }
                },
                onRemove = { editing = null; removing = a },
            )
        }
    }
    val r = removing
    Dialog(
        visible = r != null,
        onDismiss = { removing = null },
        title = "Remove ${r?.email ?: ""}?",
        actions = {
            Button("Cancel", onClick = { removing = null }, variant = ButtonVariant.Ghost)
            Button("Remove", onClick = {
                val gone = r ?: return@Button
                removing = null
                run("Could not remove the account.") { container.settingsApi.deleteAccount(gone.id) }
            }, variant = ButtonVariant.Danger)
        },
    ) {
        Text(
            "Mael forgets this account and its copy of the mail on every device. The mail stays with your provider.",
            style = MaelTheme.type.body,
            color = MaelTheme.colors.inkMuted,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AccountEditor(
    account: Account,
    onRename: (String) -> Unit,
    onColour: (Int) -> Unit,
    onReconnect: () -> Unit,
    onRemove: () -> Unit,
) {
    val colors = MaelTheme.colors
    val name = rememberTextFieldState(account.name)
    Column(Modifier.padding(horizontal = MaelSpacing.space4), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
        Text(statusText(account.status), style = MaelTheme.type.label, color = if (account.status == AccountStatus.Ok) colors.inkMuted else colors.danger)
        TextField(name, label = "Name", placeholder = account.email, trailing = {
            Button("Save", onClick = { name.text.toString().trim().takeIf { it.isNotEmpty() && it != account.name }?.let(onRename) }, size = ButtonSize.Sm)
        })
        Text("Colour", style = MaelTheme.type.label, color = colors.inkMuted)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
            for (c in 1..colors.accounts.size) {
                val on = c == account.color
                Box(
                    Modifier
                        .size(44.dp)
                        .semantics { selected = on; contentDescription = "Colour $c" }
                        .clickable(role = Role.RadioButton) { onColour(c) },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier
                            .size(28.dp)
                            .then(if (on) Modifier.border(2.dp, colors.ink, CircleShape) else Modifier)
                            .padding(if (on) 4.dp else 0.dp)
                            .background(colors.account(c - 1), CircleShape),
                    )
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(bottom = MaelSpacing.space4), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
            if (account.provider != Provider.Imap) Button("Reconnect", onClick = onReconnect, icon = MaelIcons.Refresh)
            Box(Modifier.weight(1f))
            Button("Remove", onClick = onRemove, variant = ButtonVariant.Danger, icon = MaelIcons.Trash)
        }
    }
}

/** Well-known IMAP providers (web `accounts/presets.ts`). */
private data class Preset(
    val id: String,
    val label: String,
    val imapHost: String,
    val imapPort: Int,
    val imapSecurity: ConnectionSecurity,
    val smtpHost: String,
    val smtpPort: Int,
    val smtpSecurity: ConnectionSecurity,
    val note: String,
)

private val Presets = listOf(
    Preset("icloud", "iCloud", "imap.mail.me.com", 993, ConnectionSecurity.Tls, "smtp.mail.me.com", 587, ConnectionSecurity.StartTls,
        "Use an app-specific password from appleid.apple.com. Your Apple ID password will not work."),
    Preset("fastmail", "Fastmail", "imap.fastmail.com", 993, ConnectionSecurity.Tls, "smtp.fastmail.com", 465, ConnectionSecurity.Tls,
        "Create an app password in Fastmail under Settings, Privacy & Security, Integrations."),
    Preset("yahoo", "Yahoo", "imap.mail.yahoo.com", 993, ConnectionSecurity.Tls, "smtp.mail.yahoo.com", 465, ConnectionSecurity.Tls,
        "Generate an app password in your Yahoo account security settings."),
    Preset("custom", "Other", "", 993, ConnectionSecurity.Tls, "", 587, ConnectionSecurity.StartTls,
        "Use the password your provider gives you for mail apps."),
)

private fun presetFor(email: String): Preset? {
    val d = email.substringAfter('@', "").lowercase()
    return when {
        d == "icloud.com" || d == "me.com" || d == "mac.com" -> Presets[0]
        d == "fastmail.com" || d == "fastmail.fm" -> Presets[1]
        d.startsWith("yahoo.") || d == "ymail.com" -> Presets[2]
        else -> null
    }
}

private fun defaultPort(smtp: Boolean, sec: ConnectionSecurity) = when {
    !smtp -> if (sec == ConnectionSecurity.Tls) 993 else 143
    sec == ConnectionSecurity.Tls -> 465
    sec == ConnectionSecurity.StartTls -> 587
    else -> 25
}

/**
 * Web `AddAccount.svelte`: Google or Microsoft sign-in (in the browser) when the server has them, or an
 * IMAP account with presets that fill in the servers. Once the server accepts it, its live status is the
 * connection test.
 */
@Composable
private fun AddAccountPage(container: AppContainer, onDone: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    var oauth by remember { mutableStateOf(OAuthProviders()) }
    LaunchedEffect(Unit) { runCatching { container.settingsApi.oauthProviders() }.onSuccess { oauth = it } }
    var preset by remember { mutableStateOf(Presets.last()) }
    var picked by remember { mutableStateOf(false) }
    val email = rememberTextFieldState()
    val name = rememberTextFieldState()
    val label = rememberTextFieldState()
    val password = rememberTextFieldState()
    val username = rememberTextFieldState()
    val imapHost = rememberTextFieldState()
    val imapPort = rememberTextFieldState("993")
    val smtpHost = rememberTextFieldState()
    val smtpPort = rememberTextFieldState("587")
    var imapSec by remember { mutableStateOf(ConnectionSecurity.Tls) }
    var smtpSec by remember { mutableStateOf(ConnectionSecurity.StartTls) }
    var showServers by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var created by remember { mutableStateOf<Account?>(null) }

    fun choose(p: Preset, manual: Boolean) {
        preset = p
        if (manual) picked = true
        imapHost.setTextAndPlaceCursorAtEnd(p.imapHost)
        imapPort.setTextAndPlaceCursorAtEnd(p.imapPort.toString())
        imapSec = p.imapSecurity
        smtpHost.setTextAndPlaceCursorAtEnd(p.smtpHost)
        smtpPort.setTextAndPlaceCursorAtEnd(p.smtpPort.toString())
        smtpSec = p.smtpSecurity
        showServers = p.id == "custom"
    }
    // Typing an iCloud address picks iCloud, unless a provider was chosen by hand; the name follows the address.
    LaunchedEffect(Unit) {
        var previous = ""
        snapshotFlow { email.text.toString() }.collect { e ->
            val guess = e.substringBefore('@').replaceFirstChar(Char::uppercase)
            val old = previous.substringBefore('@').replaceFirstChar(Char::uppercase)
            if (name.text.isEmpty() || name.text.toString() == old) name.setTextAndPlaceCursorAtEnd(guess)
            previous = e
            presetFor(e)?.let { if (!picked && it.id != preset.id) choose(it, false) }
        }
    }
    val valid = Regex("^\\S+@\\S+\\.\\S+$").matches(email.text) && name.text.isNotBlank() && password.text.isNotEmpty() &&
        imapHost.text.isNotBlank() && smtpHost.text.isNotBlank()

    fun submit() {
        if (!valid || busy) return
        busy = true
        error = null
        val req = CreateAccountRequest(
            provider = Provider.Imap,
            name = label.text.toString().trim().ifEmpty { email.text.toString().trim() },
            senderName = name.text.toString().trim(),
            email = email.text.toString().trim(),
            imap = ImapSettings(
                imapHost = imapHost.text.toString().trim(),
                imapPort = imapPort.text.toString().toIntOrNull() ?: defaultPort(false, imapSec),
                imapSecurity = imapSec,
                smtpHost = smtpHost.text.toString().trim(),
                smtpPort = smtpPort.text.toString().toIntOrNull() ?: defaultPort(true, smtpSec),
                smtpSecurity = smtpSec,
                username = username.text.toString().trim().ifEmpty { email.text.toString().trim() },
                password = password.text.toString(),
            ),
        )
        scope.launch {
            runCatching { container.settingsApi.createAccount(req) }
                .onSuccess { created = it }
                .onFailure {
                    error = it.say("Could not reach your Mael server.")
                    if (Regex("host|port|imap|smtp|localhost", RegexOption.IGNORE_CASE).containsMatchIn(error.orEmpty())) showServers = true
                }
            busy = false
        }
    }

    SettingsScaffold("Add an account", onDone, hint = "Mael connects to your mailbox from your server; this phone never talks to it directly.", back = "Back to accounts") {
        val live = created?.let { c -> accounts.firstOrNull { it.id == c.id } ?: c }
        if (live != null) {
            val bad = live.status == AccountStatus.AuthError || live.status == AccountStatus.Offline
            Banner(statusText(live.status), tone = if (bad) BannerTone.Danger else BannerTone.Accent) {
                if (bad) {
                    Button("Try again", onClick = {
                        scope.launch {
                            runCatching { container.settingsApi.deleteAccount(live.id) }
                            created = null
                            password.setTextAndPlaceCursorAtEnd("")
                        }
                    }, size = ButtonSize.Sm)
                } else {
                    Button("Done", onClick = onDone, size = ButtonSize.Sm, variant = ButtonVariant.Primary)
                }
            }
            return@SettingsScaffold
        }
        if (oauth.google || oauth.microsoft) {
            SectionLabel("Sign in")
            SettingsCard {
                if (oauth.google) {
                    SettingsRow("Google", hint = "Gmail and Google Workspace. Finishes in your browser.", first = true) {
                        Button("Connect", onClick = {
                            scope.launch { runCatching { context.openUrl(container.settingsApi.oauthStart("google", null)) }.onFailure { error = it.say("Could not start the sign-in.") } }
                        }, size = ButtonSize.Sm)
                    }
                }
                if (oauth.microsoft) {
                    SettingsRow("Microsoft", hint = "Outlook, Hotmail and Microsoft 365. Finishes in your browser.", first = !oauth.google) {
                        Button("Connect", onClick = {
                            scope.launch { runCatching { context.openUrl(container.settingsApi.oauthStart("microsoft", null)) }.onFailure { error = it.say("Could not start the sign-in.") } }
                        }, size = ButtonSize.Sm)
                    }
                }
            }
        }
        SectionLabel("Other mail (IMAP)")
        Seg(Presets.map { it to it.label }, preset, { choose(it, true) }, "Provider", Modifier.fillMaxWidth())
        Column(Modifier.padding(top = MaelSpacing.space3), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
            TextField(email, "Email address", placeholder = "you@example.com", keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, autoCorrectEnabled = false))
            TextField(name, "Your name", placeholder = "What recipients see in From")
            TextField(label, "Label (optional)", placeholder = "Only you see this")
            SecureField(password, "Password")
            Text(preset.note, style = MaelTheme.type.label, color = MaelTheme.colors.inkSubtle)
            Toggle(showServers, { showServers = it }, "Show server settings")
            if (showServers) {
                ServerFields("Incoming (IMAP)", imapHost, imapPort, imapSec) { imapSec = it; imapPort.setTextAndPlaceCursorAtEnd(defaultPort(false, it).toString()) }
                ServerFields("Outgoing (SMTP)", smtpHost, smtpPort, smtpSec) { smtpSec = it; smtpPort.setTextAndPlaceCursorAtEnd(defaultPort(true, it).toString()) }
                TextField(username, "Username", placeholder = "Your email address", keyboardOptions = KeyboardOptions(autoCorrectEnabled = false))
            }
        }
        ErrorText(error)
        Actions {
            Button("Cancel", onClick = onDone, variant = ButtonVariant.Ghost)
            Button(if (busy) "Connecting…" else "Add account", onClick = ::submit, variant = ButtonVariant.Primary, enabled = valid && !busy, loading = busy)
        }
    }
}

@Composable
private fun ServerFields(title: String, host: TextFieldState, port: TextFieldState, sec: ConnectionSecurity, onSecurity: (ConnectionSecurity) -> Unit) {
    Text(title, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        TextField(host, "Server", modifier = Modifier.weight(1f), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false))
        TextField(port, "Port", modifier = Modifier.size(width = 84.dp, height = 76.dp), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number))
    }
    Dropdown(
        sec,
        listOf(ConnectionSecurity.Tls to "SSL/TLS", ConnectionSecurity.StartTls to "STARTTLS", ConnectionSecurity.Plain to "None (unsafe)"),
        "$title security",
        onSecurity,
        Modifier.fillMaxWidth(),
    )
}

/**
 * Web `Identities.svelte`: the addresses each account sends from. The default is used for new mail;
 * hidden ones stay out of the From list; extra addresses (aliases) can be added and removed.
 */
@Composable
internal fun AddressesPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    var list by remember { mutableStateOf<List<Identity>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var addingTo by remember { mutableStateOf<String?>(null) }
    var reload by remember { mutableStateOf(0) }
    LaunchedEffect(reload) {
        runCatching { container.settingsApi.identities() }.onSuccess { list = it }.onFailure { error = "Could not load addresses." }
    }
    fun run(fallback: String, block: suspend () -> Unit) = scope.launch {
        runCatching { block() }.onSuccess { error = null; reload++ }.onFailure { error = it.say(fallback) }
    }
    SettingsScaffold("Addresses", onBack, hint = "The addresses you can send from. Pick their signatures under Signatures.") {
        ErrorText(error)
        val all = list
        if (all == null) {
            SettingsCard { SettingsRow("Loading…", first = true) }
            return@SettingsScaffold
        }
        accounts.forEach { a ->
            SectionLabel(a.name)
            SettingsCard {
                val mine = all.filter { it.accountId == a.id }
                mine.forEachIndexed { i, id ->
                    SettingsRow(
                        id.name.ifBlank { id.email },
                        hint = id.email + when (id.kind) {
                            IdentityKind.Primary -> ""
                            IdentityKind.Imported -> " · from the provider"
                            IdentityKind.Manual -> " · added by you"
                        },
                        first = i == 0,
                        stacked = true,
                    ) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
                            if (id.isDefault) {
                                LabelChip("Default", MaelTheme.colors.accentSoft, MaelTheme.colors.accentInk)
                            } else {
                                Button("Make default", onClick = { run("Could not save.") { container.settingsApi.patchIdentity(id.id, IdentityPatch(isDefault = true)) } }, size = ButtonSize.Sm)
                            }
                            Box(Modifier.weight(1f))
                            if (!id.isDefault) {
                                Toggle(!id.hidden, { show -> run("Could not save.") { container.settingsApi.patchIdentity(id.id, IdentityPatch(hidden = !show)) } }, "Show ${id.email} in From")
                            }
                            if (id.kind == IdentityKind.Manual) {
                                IconButton(MaelIcons.Trash, "Remove ${id.email}", onClick = { run("Could not remove the address.") { container.settingsApi.deleteIdentity(id.id) } })
                            }
                        }
                    }
                }
                SettingsRow("Add an address", hint = "An alias your provider lets this account send as.", first = mine.isEmpty(), onClick = { addingTo = a.id }) {
                    IconButton(MaelIcons.Plus, "Add an address to ${a.name}", onClick = { addingTo = a.id })
                }
            }
        }
    }
    val target = addingTo
    val newName = rememberTextFieldState()
    val newEmail = rememberTextFieldState()
    Dialog(
        visible = target != null,
        onDismiss = { addingTo = null },
        title = "Add an address",
        actions = {
            Button("Cancel", onClick = { addingTo = null }, variant = ButtonVariant.Ghost)
            Button("Add", onClick = {
                val acc = target ?: return@Button
                addingTo = null
                run("Could not add the address.") {
                    container.settingsApi.addIdentity(acc, newName.text.toString().trim(), newEmail.text.toString().trim())
                    newName.setTextAndPlaceCursorAtEnd("")
                    newEmail.setTextAndPlaceCursorAtEnd("")
                }
            }, variant = ButtonVariant.Primary, enabled = '@' in newEmail.text)
        },
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
            TextField(newName, "Name", placeholder = "Shown in From")
            TextField(newEmail, "Address", placeholder = "alias@example.com", keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, autoCorrectEnabled = false))
        }
    }
}
