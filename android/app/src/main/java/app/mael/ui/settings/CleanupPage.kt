package app.mael.ui.settings

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.proto.CleanupRequest
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.NewsletterSender
import app.mael.data.proto.NewsletterSort
import app.mael.ui.components.Banner
import app.mael.ui.components.BannerTone
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Dropdown
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.Toggle
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.launch

private val Windows = listOf("30" to "Last 30 days", "90" to "Last 90 days", "365" to "Last year", "all" to "All time")
private val Sorts = listOf(NewsletterSort.Volume to "Most mail", NewsletterSort.OpenRate to "Least opened", NewsletterSort.LastReceived to "Most recent")

/**
 * Web `Cleanup.svelte`: subscription senders by volume and how often they are opened. Long-press (or
 * tap) to select, then unsubscribe and/or move to Trash from the bar. Moving mail only ever goes to
 * Trash; nothing is deleted for good. A confirmation states exact counts and the Trash part can be undone.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun CleanupPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    val mailboxes by container.mail.mailboxes.collectAsStateWithLifecycle(emptyList())
    var window by rememberSaveable { mutableStateOf("90") }
    var sort by rememberSaveable { mutableStateOf(NewsletterSort.Volume) }
    var account by rememberSaveable { mutableStateOf("") }
    var includePeople by rememberSaveable { mutableStateOf(false) }
    var senders by remember { mutableStateOf<List<NewsletterSender>>(emptyList()) }
    var total by remember { mutableStateOf(0) }
    var next by remember { mutableStateOf<String?>(null) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var selected by remember { mutableStateOf(setOf<String>()) }
    var asking by remember { mutableStateOf<Pair<String, CleanupRequest>?>(null) }
    var busy by remember { mutableStateOf(false) }
    var report by remember { mutableStateOf<CleanupSummary?>(null) }
    var trashFuture by remember { mutableStateOf(false) }

    suspend fun load(more: Boolean) {
        loading = true
        runCatching { container.settingsApi.newsletters(window, sort, account.ifEmpty { null }, includePeople, if (more) next else null) }
            .onSuccess { p ->
                senders = if (more) senders + p.senders else p.senders
                total = p.total
                next = p.nextCursor
                if (!more) selected = emptySet()
                error = null
            }
            .onFailure { error = it.say("Could not load senders.") }
        loading = false
    }
    LaunchedEffect(window, sort, account, includePeople) { load(false) }

    val chosen = senders.filter { it.email in selected }
    fun ask(list: List<NewsletterSender>, unsubscribe: Boolean, trash: Boolean) {
        if (list.isEmpty()) return
        val future = trash && trashFuture
        asking = confirmText(list, unsubscribe, trash, future) to CleanupRequest(list.map { it.email }, unsubscribe, trash, future)
    }

    fun confirm() {
        val req = asking?.second ?: return
        if (busy) return
        busy = true
        scope.launch {
            runCatching { container.settingsApi.cleanup(req) }
                .onSuccess { res ->
                    report = summarize(res.results)
                    asking = null
                    error = null
                    load(false)
                }
                .onFailure { error = it.say("The cleanup did not work."); asking = null }
            busy = false
        }
    }

    Box(Modifier.fillMaxSize()) {
        SettingsScaffold(
            title = "Newsletter cleanup",
            onBack = onBack,
            hint = "Senders of mailing lists by volume and how often you open them. Moving mail only ever goes to Trash, where your mail provider keeps it for a while.",
        ) {
            Row(Modifier.fillMaxWidth().padding(bottom = MaelSpacing.space3), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                Dropdown(window, Windows, "Time window", { window = it }, Modifier.weight(1f))
                Dropdown(sort, Sorts, "Sort by", { sort = it }, Modifier.weight(1f))
            }
            if (accounts.size > 1) {
                Dropdown(account, listOf("" to "All accounts") + accounts.map { it.id to it.name }, "Account", { account = it }, Modifier.fillMaxWidth().padding(bottom = MaelSpacing.space3))
            }
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = MaelSpacing.space3)) {
                Toggle(includePeople, { includePeople = it }, "Include people I write to")
                Text("Include people I write to", style = MaelTheme.type.body, color = MaelTheme.colors.inkMuted, modifier = Modifier.padding(start = MaelSpacing.space2))
            }
            error?.let { Banner(it, Modifier.padding(bottom = MaelSpacing.space3), tone = BannerTone.Danger) }
            report?.let { r ->
                Banner(r.text, Modifier.padding(bottom = MaelSpacing.space3), actions = {
                    if (r.trashed.isNotEmpty()) {
                        val trashIds = mailboxes.filter { it.role == MailboxRole.Trash }.map { it.id }.toSet()
                        Button("Undo", onClick = {
                            scope.launch {
                                undoOps(r.trashed, trashIds).forEach { container.mail.perform(it) }
                                report = null
                                load(false)
                            }
                        }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
                    }
                })
                r.pages.forEach { (email, url) ->
                    Row(Modifier.fillMaxWidth().padding(bottom = MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
                        Text("$email only has a web page.", style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted, modifier = Modifier.weight(1f))
                        Button("Open page", onClick = { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }, size = ButtonSize.Sm)
                    }
                }
                r.failed.forEach { (email, why) ->
                    Text("$email: $why", style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted, modifier = Modifier.padding(bottom = MaelSpacing.space1))
                }
            }
            if (!loading && senders.isEmpty() && error == null) {
                Text("No subscription senders in this window. Mail from lists you subscribe to will show here.", style = MaelTheme.type.body, color = MaelTheme.colors.inkMuted)
            } else {
                Text("$total ${if (total == 1) "sender" else "senders"}", style = MaelTheme.type.label, color = MaelTheme.colors.inkSubtle, modifier = Modifier.padding(bottom = MaelSpacing.space2))
                SettingsCard {
                    senders.forEach { s ->
                        val on = s.email in selected
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .background(if (on) MaelTheme.colors.bgSelected else androidx.compose.ui.graphics.Color.Transparent)
                                .combinedClickable(
                                    role = Role.Checkbox,
                                    onClickLabel = if (on) "Deselect" else "Select",
                                    onLongClick = { selected = selected + s.email },
                                    onClick = { selected = if (on) selected - s.email else selected + s.email },
                                )
                                .defaultMinSize(minHeight = 56.dp)
                                .semantics { this.selected = on; contentDescription = "${s.name ?: s.email}. ${senderStats(s)}" }
                                .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space3),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text(s.name ?: s.email, style = MaelTheme.type.body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = MaelTheme.colors.ink, maxLines = 1)
                                Text(s.email, style = MaelTheme.type.label, color = MaelTheme.colors.inkSubtle, maxLines = 1)
                                Text(senderStats(s), style = MaelTheme.type.label, color = MaelTheme.colors.inkSubtle)
                            }
                            if (s.unsubscribedAt != null) {
                                Text("Unsubscribed", style = MaelTheme.type.caption, color = MaelTheme.colors.accentInk, modifier = Modifier.background(MaelTheme.colors.accentSoft, androidx.compose.foundation.shape.RoundedCornerShape(MaelRadius.radiusPill)).padding(horizontal = MaelSpacing.space2, vertical = 2.dp))
                            }
                            Toggle(on, { selected = if (it) selected + s.email else selected - s.email }, "Select ${s.name ?: s.email}")
                        }
                    }
                }
                if (next != null) {
                    Button("Show more", onClick = { scope.launch { load(true) } }, enabled = !loading, variant = ButtonVariant.Default, size = ButtonSize.Sm, modifier = Modifier.padding(top = MaelSpacing.space3))
                }
            }
            // Room under the last row for the action bar.
            Box(Modifier.padding(bottom = if (chosen.isNotEmpty()) 120.dp else 0.dp))
        }
        if (chosen.isNotEmpty()) {
            Column(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(MaelSpacing.space3)
                    .background(MaelTheme.colors.bgRaised, androidx.compose.foundation.shape.RoundedCornerShape(MaelRadius.radiusLg))
                    .padding(MaelSpacing.space3),
                verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
            ) {
                val q = asking
                if (q != null) {
                    Text(q.first, style = MaelTheme.type.body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = MaelTheme.colors.ink)
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                        Button(if (busy) "Working…" else "Yes, do it", onClick = ::confirm, enabled = !busy, variant = ButtonVariant.Primary)
                        Button("Cancel", onClick = { asking = null }, enabled = !busy, variant = ButtonVariant.Ghost)
                    }
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("${chosen.size} selected", style = MaelTheme.type.body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = MaelTheme.colors.ink, modifier = Modifier.weight(1f))
                        Button("Clear", onClick = { selected = emptySet() }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Also trash future mail", style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted, modifier = Modifier.weight(1f))
                        Toggle(trashFuture, { trashFuture = it }, "Also trash future mail")
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                        Button("Unsubscribe", onClick = { ask(chosen, unsubscribe = true, trash = false) })
                        Button("Move to Trash", onClick = { ask(chosen, unsubscribe = false, trash = true) })
                        Button("Both", onClick = { ask(chosen, unsubscribe = true, trash = true) }, variant = ButtonVariant.Primary)
                    }
                }
            }
        }
    }
}
