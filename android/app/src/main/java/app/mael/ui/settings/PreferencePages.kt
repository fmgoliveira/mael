package app.mael.ui.settings

import android.content.Intent
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.push.NotifyAction
import app.mael.data.proto.Bundle
import app.mael.data.proto.Device
import app.mael.data.proto.Platform
import app.mael.data.proto.PushStatus
import app.mael.data.settings.Density
import app.mael.data.settings.DevicePrefs
import app.mael.data.settings.MarkReadMode
import app.mael.data.settings.SyncedSettings
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Dropdown
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.Seg
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.components.Toggle
import app.mael.widget.WidgetUpdater
import app.mael.ui.inbox.SmartInboxMode
import app.mael.ui.inbox.SwipeAction
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import app.mael.ui.theme.ThemeMode
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive

/** Synced settings (`set_setting`), shared by the pages below. */
@Composable
internal fun rememberSynced(container: AppContainer): Pair<SyncedSettings, (String, JsonElement) -> Unit> {
    val synced by container.mail.settings.collectAsStateWithLifecycle(SyncedSettings())
    val scope = rememberCoroutineScope()
    return synced to { key, value -> scope.launch { container.mail.setSetting(key, value) } }
}

/** Web `Appearance.svelte`, with the phone's own choices (theme, density) kept on this phone. */
@Composable
internal fun AppearancePage(container: AppContainer, onBack: () -> Unit) {
    val prefs by container.prefs.prefs.collectAsStateWithLifecycle(DevicePrefs())
    val (synced, set) = rememberSynced(container)
    val scope = rememberCoroutineScope()
    SettingsScaffold(
        "Appearance",
        onBack,
        hint = "Theme and density apply to this phone. Smart Inbox, reading and dark mail follow you to every device.",
    ) {
        SectionLabel("Inbox")
        SettingsCard {
            val densities = listOf(
                Density.Compact to "Compact",
                Density.Cozy to "Cozy",
                Density.Comfortable to "Comfortable",
            )
            val densityHint = when (prefs.density) {
                Density.Compact -> "One thin line per conversation"
                Density.Cozy -> "Two lines"
                Density.Comfortable -> "Three lines with avatar"
            }
            SettingsRow("List density", hint = densityHint, first = true, stacked = true) {
                Seg(densities, prefs.density, { scope.launch { container.prefs.setDensity(it) } }, "List density", Modifier.fillMaxWidth())
            }
            val modeHint = when (synced.smartInbox) {
                SmartInboxMode.Rows -> "One row per category on top of your mail"
                SmartInboxMode.Tabs -> "One category at a time, as tabs"
                SmartInboxMode.Off -> "A single chronological list"
            }
            SettingsRow("Smart Inbox", hint = modeHint, stacked = true) {
                Seg(
                    listOf(SmartInboxMode.Rows to "Rows", SmartInboxMode.Tabs to "Tabs", SmartInboxMode.Off to "Off"),
                    synced.smartInbox,
                    { set("smartInbox", JsonPrimitive(it.name.lowercase())) },
                    "Smart Inbox",
                    Modifier.fillMaxWidth(),
                )
            }
            SettingsRow("Mark conversations as read", stacked = true) {
                Dropdown(
                    value = synced.markRead,
                    options = listOf(
                        MarkReadMode.Immediately to "Immediately when opened",
                        MarkReadMode.Delay to "After one second",
                        MarkReadMode.Manual to "Only when I choose",
                    ),
                    label = "Mark conversations as read",
                    onChange = { set("markRead", JsonPrimitive(it.name.lowercase())) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        SectionLabel("Reading")
        SettingsCard {
            SettingsRow(
                "Dark mode for styled mail",
                hint = "In the dark theme, invert the colours of newsletters that only come in white. Images keep their colours. " +
                    "Off by default: the result can look odd on some designs. Each message also has its own switch.",
                first = true,
            ) {
                Toggle(synced.darkMail, { set("darkMail", JsonPrimitive(it)) }, "Dark mode for styled mail")
            }
        }
        SectionLabel("Before sending")
        SettingsCard {
            SettingsRow("Forgotten attachment", hint = "The text says \u201cattached\u201d or \u201canexo\u201d, but no file is attached.", first = true) {
                Toggle(synced.presendAttachment, { set("presendAttachment", JsonPrimitive(it)) }, "Warn about a forgotten attachment")
            }
            SettingsRow("Wrong account", hint = "Replying from an address the mail was not sent to, or writing from an address the person has not heard from.") {
                Toggle(synced.presendAccount, { set("presendAccount", JsonPrimitive(it)) }, "Warn about the wrong account")
            }
            SettingsRow("Unusual recipient", hint = "A new address that looks like a typo, an outsider added to a reply, or a reply to more than ten people.") {
                Toggle(synced.presendRecipient, { set("presendRecipient", JsonPrimitive(it)) }, "Warn about unusual recipients")
            }
        }
        SectionLabel("Widgets")
        SettingsCard {
            SettingsRow(
                "Hide message content in widgets",
                hint = "Home-screen widgets show only initials and the unread count, never senders or subjects.",
                first = true,
            ) {
                Toggle(prefs.hideWidgetContent, {
                    scope.launch {
                        container.prefs.setHideWidgetContent(it)
                        WidgetUpdater.request(container.appContext)
                    }
                }, "Hide message content in widgets")
            }
        }
        SectionLabel("General")
        SettingsCard {
            SettingsRow("Theme", first = true, stacked = true) {
                Seg(
                    listOf(ThemeMode.System to "System", ThemeMode.Light to "Light", ThemeMode.Dark to "Dark"),
                    prefs.theme,
                    { scope.launch { container.prefs.setTheme(it) } },
                    "Theme",
                    Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

/** The four swipe slots (the phone's own; the web has no swipes). */
@Composable
internal fun SwipesPage(container: AppContainer, onBack: () -> Unit) {
    val prefs by container.prefs.prefs.collectAsStateWithLifecycle(DevicePrefs())
    val scope = rememberCoroutineScope()
    val s = prefs.swipe
    val options = SwipeAction.entries.map { it to it.label }
    SettingsScaffold("Swipe actions", onBack, hint = "A short swipe does the first action; keep going for the second. These apply to this phone.") {
        SectionLabel("Swipe right")
        SettingsCard {
            SettingsRow("Short swipe", first = true) {
                Dropdown(s.rightShort, options, "Short swipe right", { scope.launch { container.prefs.setSwipe(s.copy(rightShort = it)) } })
            }
            SettingsRow("Long swipe") {
                Dropdown(s.rightLong, options, "Long swipe right", { scope.launch { container.prefs.setSwipe(s.copy(rightLong = it)) } })
            }
        }
        SectionLabel("Swipe left")
        SettingsCard {
            SettingsRow("Short swipe", first = true) {
                Dropdown(s.leftShort, options, "Short swipe left", { scope.launch { container.prefs.setSwipe(s.copy(leftShort = it)) } })
            }
            SettingsRow("Long swipe") {
                Dropdown(s.leftLong, options, "Long swipe left", { scope.launch { container.prefs.setSwipe(s.copy(leftLong = it)) } })
            }
        }
    }
}

/** Web `Productivity.svelte`: undo send, the Gatekeeper per account, where blocked mail goes. */
@Composable
internal fun SendingPage(container: AppContainer, onBack: () -> Unit) {
    val (synced, set) = rememberSynced(container)
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    SettingsScaffold(
        "Sending and screening",
        onBack,
        hint = "These are kept on your Mael server, so they apply to every device and to mail that arrives while no app is open.",
    ) {
        SectionLabel("Sending")
        SettingsCard {
            SettingsRow(
                "Undo send",
                hint = "Messages wait this long before they leave, so you can take them back. Scheduled messages wait for their time.",
                first = true,
                stacked = true,
            ) {
                Dropdown(
                    value = synced.undoSeconds,
                    options = listOf(0, 5, 10, 20, 30).map { it to if (it == 0) "Off" else "$it seconds" },
                    label = "Undo send window",
                    onChange = { set(SyncedSettings.UNDO_SECONDS, JsonPrimitive(it)) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        SectionLabel("Gatekeeper")
        Text(
            "With the Gatekeeper on, mail from someone who has never written to you waits in New senders until you allow it. " +
                "People you have written to, your contacts and older mail are never held.",
            style = MaelTheme.type.label,
            color = MaelTheme.colors.inkMuted,
            modifier = Modifier.padding(bottom = MaelSpacing.space2),
        )
        SettingsCard {
            if (accounts.isEmpty()) SettingsRow("Add an account first.", first = true)
            accounts.forEachIndexed { i, a ->
                SettingsRow(a.name, hint = a.email, first = i == 0) {
                    Toggle(a.id in synced.gatekeeper, { set(SyncedSettings.GATEKEEPER + a.id, JsonPrimitive(it)) }, "Gatekeeper for ${a.name}")
                }
            }
        }
        SectionLabel("Bundles")
        Text(
            "Two or more automated conversations of the same kind in the Notifications category collapse into one row. " +
                "Swipe a bundle to mark all of it done; Undo brings it back. Nothing changes at your mail provider.",
            style = MaelTheme.type.label,
            color = MaelTheme.colors.inkMuted,
            modifier = Modifier.padding(bottom = MaelSpacing.space2),
        )
        SettingsCard {
            Bundle.entries.forEachIndexed { i, b ->
                SettingsRow(
                    b.title,
                    hint = when (b) {
                        Bundle.Receipts -> "Receipts, invoices and payment confirmations"
                        Bundle.Deliveries -> "Shipping and delivery updates"
                        Bundle.Dev -> "GitHub, GitLab, CI and package registries"
                    },
                    first = i == 0,
                ) {
                    Toggle(b !in synced.bundlesOff, { set(b.settingKey, JsonPrimitive(it)) }, "Bundle ${b.title}")
                }
            }
        }
        SectionLabel("Blocked senders")
        SettingsCard {
            SettingsRow("Blocked senders go to", hint = "Past and future mail from a blocked sender is moved there.", first = true) {
                Dropdown(
                    value = synced.blockToTrash,
                    options = listOf(false to "Spam", true to "Trash"),
                    label = "Where blocked mail goes",
                    onChange = { set(SyncedSettings.BLOCK_ACTION, JsonPrimitive(if (it) "trash" else "spam")) },
                )
            }
        }
    }
}

/** Which categories may notify (server preference `notify.categories`; the server's default). */
/**
 * Push on this phone: a status line for each link of the chain (permission, Firebase token, the
 * server's registration and its Firebase set-up), the buttons, and the synced rules for what notifies.
 */
@Composable
internal fun NotificationsPage(container: AppContainer, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val registration by container.push.registration.collectAsStateWithLifecycle()
    val (synced, set) = rememberSynced(container)
    var server by remember { mutableStateOf<PushStatus?>(null) }
    var serverError by remember { mutableStateOf<String?>(null) }
    var allowed by remember { mutableStateOf(container.notifier.allowed()) }
    var busy by remember { mutableStateOf(false) }
    var refresh by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        allowed = container.notifier.allowed()
        refresh++
    }
    LaunchedEffect(refresh) {
        runCatching { container.settingsApi.pushStatus() }
            .onSuccess { server = it; serverError = null }
            .onFailure { serverError = "Could not ask your server." }
    }
    SettingsScaffold(
        "Notifications",
        onBack,
        hint = "Your Mael server sends a push when new mail arrives in an inbox. Nothing of the message goes through Google: the app fetches it from your server.",
    ) {
        // The rules first: they are what people open this page for; the push checks follow.
        NotifyPolicySections(container, synced.notify, set)
        SectionLabel("This phone")
        SettingsCard {
            StatusRow(
                "Notifications allowed",
                ok = allowed,
                hint = if (allowed) "Android lets Mael show notifications." else "Turned off for Mael in Android's settings.",
                first = true,
            ) {
                if (!allowed) {
                    Button("Open settings", onClick = {
                        context.startActivity(
                            Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                        )
                    }, size = ButtonSize.Sm)
                }
            }
            StatusRow(
                "Push service",
                ok = container.push.available && registration.token,
                hint = when {
                    !container.push.available -> "This build of the app has no Firebase project, so it cannot receive pushes."
                    registration.token -> "This phone has a push address from Firebase."
                    registration.error != null -> registration.error!!
                    else -> "Not asked yet."
                },
            )
            StatusRow(
                "Registered with your server",
                ok = server?.registered == true,
                hint = when {
                    serverError != null -> serverError!!
                    server == null -> "Checking…"
                    server?.registered == true -> "Your server knows where to reach this phone." +
                        (registration.at?.let { " Last sent ${DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(it))}." } ?: "")
                    else -> "Your server has no push address for your account." + (registration.error?.let { " $it." } ?: "")
                },
            ) {
                Button(
                    if (busy) "Sending…" else "Register again",
                    onClick = {
                        busy = true
                        scope.launch {
                            container.push.registerNow()
                            busy = false
                            refresh++
                        }
                    },
                    size = ButtonSize.Sm,
                    enabled = !busy && container.push.available,
                )
            }
            StatusRow(
                "Push on your server",
                ok = server?.enabled == true,
                hint = when {
                    server == null -> "Checking…"
                    server?.enabled == true -> "Your server can send pushes through Firebase."
                    else -> "Off: the server has no Firebase key (MAEL_FCM_CREDENTIALS, see docs/android-setup.md)."
                },
            )
        }
        SectionLabel("Buttons")
        NotificationButtons(container)
    }
}

/**
 * The buttons on a new-mail notification: three slots, each a dropdown of what is not already chosen.
 * Kept on this phone (other devices may want others). Android shows three at most.
 */
@Composable
private fun NotificationButtons(container: AppContainer) {
    val scope = rememberCoroutineScope()
    val prefs by container.prefs.prefs.collectAsStateWithLifecycle(DevicePrefs())
    val chosen = prefs.notifyActions
    SettingsCard {
        for (slot in 0 until NotifyAction.MAX) {
            val current = chosen.getOrNull(slot)
            val others = chosen.filterIndexed { i, _ -> i != slot }
            val options = listOf<Pair<NotifyAction?, String>>(null to "None") +
                NotifyAction.choosable.filter { it !in others }.map { it to it.label }
            SettingsRow(
                "Button ${slot + 1}",
                first = slot == 0,
                hint = if (slot == 0) "In this order, left to right. Reply only shows when the message is on this phone; Snooze waits until tomorrow morning." else null,
            ) {
                Dropdown(current, options, "Notification button ${slot + 1}", { pick ->
                    val next = chosen.toMutableList<NotifyAction?>().apply {
                        while (size <= slot) add(null)
                        this[slot] = pick
                    }.filterNotNull()
                    scope.launch { container.prefs.setNotifyActions(next) }
                })
            }
        }
        if (chosen != NotifyAction.DEFAULT) {
            SettingsRow("Back to Done, Mark read and Reply") {
                Button("Reset", onClick = { scope.launch { container.prefs.setNotifyActions(NotifyAction.DEFAULT) } }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
            }
        }
    }
}

/** A status line: a green check or a warning, the name and what it means. */
@Composable
private fun StatusRow(name: String, ok: Boolean, hint: String, first: Boolean = false, action: (@Composable () -> Unit)? = null) {
    val colors = MaelTheme.colors
    SettingsRow(
        name,
        hint = hint,
        first = first,
        lead = {
            Icon(
                if (ok) MaelIcons.CheckCircle else MaelIcons.Alert,
                size = 18.dp,
                tint = if (ok) colors.done else colors.snooze,
                label = if (ok) "Working" else "Needs attention",
            )
        },
    ) { action?.invoke() }
}

/** Web `Devices.svelte`: where you are signed in, with Sign out for each. */
@Composable
internal fun DevicesPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var devices by remember { mutableStateOf<List<Device>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var revoking by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        runCatching { container.settingsApi.devices() }
            .onSuccess { devices = it }
            .onFailure { error = "Could not load devices." }
    }
    SettingsScaffold("Devices", onBack, hint = "Every browser, app and phone signed in to your account. Signing one out ends its session at once.") {
        ErrorText(error)
        val duplicated = devices.orEmpty().filter { it.platform != Platform.Web }
            .let { apps -> apps.map { it.platform to it.name }.toSet().size < apps.size }
        if (duplicated) {
            SettingsCard {
                SettingsRow(
                    "Duplicate devices",
                    hint = "Some apps are listed more than once, usually after being signed out. Keeps the newest of each.",
                    first = true,
                ) {
                    Button(
                        if (revoking == "prune") "Removing…" else "Remove",
                        onClick = {
                            revoking = "prune"
                            scope.launch {
                                runCatching { container.settingsApi.pruneDevices() }
                                    .onSuccess { devices = it }
                                    .onFailure { error = "Could not remove duplicates." }
                                revoking = null
                            }
                        },
                        size = ButtonSize.Sm,
                        enabled = revoking == null,
                    )
                }
            }
        }
        SettingsCard {
            val list = devices
            if (list == null) SettingsRow("Loading…", first = true)
            list?.forEachIndexed { i, d ->
                SettingsRow(
                    d.name + if (d.current) " (this phone)" else "",
                    hint = seen(d.lastSeenAt),
                    first = i == 0,
                    lead = {
                        Icon(
                            when (d.platform) {
                                Platform.Android -> MaelIcons.Smartphone
                                Platform.Windows -> MaelIcons.Monitor
                                Platform.Web -> MaelIcons.Globe
                            },
                            size = 18.dp,
                            tint = MaelTheme.colors.inkMuted,
                        )
                    },
                ) {
                    Button(
                        if (revoking == d.id) "Signing out…" else "Sign out",
                        onClick = {
                            revoking = d.id
                            scope.launch {
                                runCatching { container.settingsApi.revokeDevice(d.id) }
                                    .onSuccess {
                                        // The server ended this phone's session: leave now instead of at the next 401.
                                        if (d.current) container.auth.logout() else devices = devices?.filter { it.id != d.id }
                                    }
                                    .onFailure { error = "Could not sign the device out." }
                                revoking = null
                            }
                        },
                        variant = ButtonVariant.Danger,
                        size = ButtonSize.Sm,
                        enabled = revoking == null,
                    )
                }
            }
        }
    }
}

private fun seen(ts: Long?): String {
    if (ts == null) return "Never used"
    if (System.currentTimeMillis() - ts < 90_000) return "Active now"
    return "Last active " + DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(ts))
}

/** Web `SharedFiles.svelte`: when to offer a download link, its default expiry, and the links made so far. */
@Composable
internal fun SharedFilesPage(container: AppContainer, onBack: () -> Unit) {
    val (synced, set) = rememberSynced(container)
    val scope = rememberCoroutineScope()
    var list by remember { mutableStateOf<app.mael.data.proto.ShareList?>(null) }
    var failed by remember { mutableStateOf(false) }
    var tick by remember { mutableIntStateOf(0) }
    LaunchedEffect(tick) {
        runCatching { container.api.get("shares", app.mael.data.proto.ShareList.serializer()) }
            .onSuccess { list = it; failed = false }
            .onFailure { failed = true }
    }
    val fmt = remember { DateFormat.getDateInstance(DateFormat.MEDIUM) }
    SettingsScaffold(
        "Shared files",
        onBack,
        hint = "Files over your size limit can be sent as a link to your Mael server instead of an attachment. Anyone with a link can download the file until it expires.",
    ) {
        SectionLabel("Links")
        SettingsCard {
            SettingsRow("Offer a link above", hint = "Total size of a message's attachments.", first = true, stacked = true) {
                Dropdown(
                    value = synced.shareThresholdMb,
                    options = app.mael.ui.composer.THRESHOLD_CHOICES_MB.map { it to "$it MB" },
                    label = "Offer a link above",
                    onChange = { set("shareThresholdMb", JsonPrimitive(it)) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            SettingsRow("Expire after", stacked = true) {
                Dropdown(
                    value = synced.shareExpiryDays,
                    options = app.mael.ui.composer.EXPIRY_DAYS.map { it to app.mael.ui.composer.expiryLabel(it) },
                    label = "Link expiry",
                    onChange = { set("shareExpiryDays", JsonPrimitive(it)) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        SectionLabel("On your server")
        val l = list
        when {
            failed -> Text("Couldn't load the list.", style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
            l == null -> Text("Loading…", style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
            !l.available -> Text(
                "Links need a public address. Set MAEL_PUBLIC_URL on the server to turn them on.",
                style = MaelTheme.type.label,
                color = MaelTheme.colors.inkMuted,
            )
            else -> {
                Text(
                    "${app.mael.ui.composer.bytesText(l.used)} of ${app.mael.ui.composer.bytesText(l.cap)} used. Largest file ${app.mael.ui.composer.bytesText(l.maxFile)}.",
                    style = MaelTheme.type.label,
                    color = MaelTheme.colors.inkMuted,
                    modifier = Modifier.padding(bottom = MaelSpacing.space2),
                )
                SettingsCard {
                    if (l.shares.isEmpty()) SettingsRow("No files shared yet.", first = true)
                    l.shares.forEachIndexed { i, sh ->
                        val state = when {
                            sh.revoked -> "Revoked"
                            sh.expiresAt <= System.currentTimeMillis() -> "Expired"
                            else -> "Until ${fmt.format(Date(sh.expiresAt))}"
                        }
                        SettingsRow(sh.filename, hint = "${app.mael.ui.composer.bytesText(sh.size)} · $state · ${sh.downloads} downloads", first = i == 0) {
                            if (!sh.revoked && sh.expiresAt > System.currentTimeMillis()) {
                                Button("Revoke", onClick = {
                                    scope.launch { runCatching { container.api.delete("shares/${sh.id}") }; tick++ }
                                }, size = ButtonSize.Sm)
                            }
                        }
                    }
                }
            }
        }
    }
}
