package app.mael.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.mael.AppContainer
import app.mael.data.proto.AccountHealth
import app.mael.data.proto.AccountStatus
import app.mael.data.proto.AttentionLevel
import app.mael.data.proto.Provider
import app.mael.data.proto.StatusResponse
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The colour of the attention dot: amber for `warn`, red for `error`. */
@Composable
internal fun AttentionDot(level: AttentionLevel, modifier: Modifier = Modifier) {
    if (level == AttentionLevel.Ok) return
    val c = MaelTheme.colors
    Box(modifier.size(8.dp).background(if (level == AttentionLevel.Error) c.danger else c.snooze, CircleShape))
}

/**
 * Server health (web `Health.svelte`): is everything syncing? Accounts, jobs, outbox, push and the
 * server's own numbers, refreshed every 30 seconds while the page is open.
 */
@Composable
internal fun HealthPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var status by remember { mutableStateOf<StatusResponse?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var loading by remember { mutableStateOf(false) }
    var expanded by remember { mutableStateOf(setOf<String>()) }

    suspend fun load() {
        loading = true
        runCatching { container.settingsApi.status() }
            .onSuccess { status = it; error = null; container.attention.value = it.attention.level }
            .onFailure { error = "Could not load the server status." }
        loading = false
    }
    LaunchedEffect(Unit) {
        while (true) {
            load()
            delay(30_000)
        }
    }

    SettingsScaffold(
        "Server health",
        onBack,
        hint = "Is everything syncing? This page refreshes by itself every 30 seconds.",
        action = { IconButton(MaelIcons.Refresh, "Refresh", onClick = { scope.launch { load() } }, enabled = !loading) },
    ) {
        ErrorText(error)
        val s = status
        if (s == null) {
            if (error == null) SettingsCard { SettingsRow("Loading…", first = true) }
            return@SettingsScaffold
        }
        SettingsCard {
            SettingsRow(
                name = when (s.attention.level) {
                    AttentionLevel.Ok -> "Everything is working"
                    AttentionLevel.Warn -> "Something is degraded"
                    AttentionLevel.Error -> "Something needs your attention"
                },
                hint = s.attention.reasons.joinToString("\n") { it.message }.ifEmpty { null },
                first = true,
                lead = {
                    Icon(
                        if (s.attention.level == AttentionLevel.Ok) MaelIcons.CheckCircle else MaelIcons.Alert,
                        size = 18.dp,
                        tint = when (s.attention.level) {
                            AttentionLevel.Ok -> MaelTheme.colors.done
                            AttentionLevel.Warn -> MaelTheme.colors.snooze
                            AttentionLevel.Error -> MaelTheme.colors.danger
                        },
                    )
                },
            )
        }

        SectionLabel("Accounts")
        SettingsCard {
            s.accounts.forEachIndexed { i, a ->
                val open = a.id in expanded
                SettingsRow(
                    name = a.name,
                    hint = listOfNotNull(
                        a.email,
                        "${syncStatusText(a.status)} · last sync ${ago(a.lastSyncedAt)}",
                        backfillText(a.backfill, a.bodiesMissing),
                        if (a.quotaEvents24h > 0) "Throttled ${a.quotaEvents24h} time${if (a.quotaEvents24h == 1L) "" else "s"} in the last 24 h" else null,
                    ).joinToString("\n"),
                    first = i == 0,
                    onClick = { expanded = if (open) expanded - a.id else expanded + a.id },
                    lead = { StatusDot(a.status) },
                ) {
                    if (a.status == AccountStatus.AuthError && a.provider != Provider.Imap) {
                        Button("Reconnect", onClick = {
                            scope.launch {
                                runCatching {
                                    context.openUrl(container.settingsApi.oauthStart(if (a.provider == Provider.Gmail) "google" else "microsoft", a.id))
                                }.onFailure { error = "Could not start the sign-in." }
                            }
                        }, size = ButtonSize.Sm, icon = MaelIcons.Refresh)
                    } else {
                        Icon(if (open) MaelIcons.ChevronUp else MaelIcons.ChevronDown, size = 16.dp, tint = MaelTheme.colors.inkSubtle)
                    }
                }
                if (open) AccountDetails(a)
            }
            if (s.accounts.isEmpty()) SettingsRow("No accounts yet.", first = true)
        }

        SectionLabel("Background jobs")
        SettingsCard {
            val failures = s.jobs.recentFailures
            SettingsRow(
                name = if (s.jobs.byKind.isEmpty()) "Nothing queued" else "Queue",
                hint = (
                    s.jobs.byKind.map { k ->
                        "${k.kind}: ${k.pending} waiting" + (if (k.retrying > 0) ", ${k.retrying} retrying" else "") + (if (k.failed > 0) ", ${k.failed} failed" else "")
                    } + listOfNotNull(if (s.jobs.oldestDueAgeSeconds > 60) "Oldest overdue job has waited ${duration(s.jobs.oldestDueAgeSeconds)}." else null)
                    ).joinToString("\n").ifEmpty { null },
                first = true,
                onClick = if (failures.isEmpty()) null else ({ expanded = if ("jobs" in expanded) expanded - "jobs" else expanded + "jobs" }),
            ) {
                if (failures.isNotEmpty()) Icon(if ("jobs" in expanded) MaelIcons.ChevronUp else MaelIcons.ChevronDown, size = 16.dp, tint = MaelTheme.colors.inkSubtle)
            }
            if ("jobs" in expanded) {
                failures.forEach { f ->
                    SettingsRow(f.kind + ", " + ago(f.at) + (if (f.permanent) ", gave up" else ""), hint = f.error)
                }
            }
        }

        SectionLabel("Outbox")
        SettingsCard {
            SettingsRow(
                "${s.outbox.pending} sending · ${s.outbox.scheduled} scheduled · ${s.outbox.failed} failed",
                first = true,
            )
        }

        SectionLabel("Push notifications")
        SettingsCard {
            SettingsRow(
                if (s.push.fcmConfigured) "Firebase is configured" else "Push is off on this server",
                hint = if (s.push.fcmConfigured) null else "No Firebase key is set.",
                first = true,
            )
            s.push.devices.forEach { d ->
                SettingsRow(
                    d.device,
                    hint = "Last delivered ${ago(d.lastSuccessAt)}" +
                        (d.lastFailureAt?.let { "\nFailed ${ago(it)}: ${d.lastFailureReason ?: ""}" } ?: ""),
                )
            }
            if (s.push.skipped24h.isNotEmpty()) {
                SettingsRow("Not sent in the last 24 h", hint = s.push.skipped24h.joinToString(", ") { "${it.count}× ${it.reason}" })
            }
        }

        SectionLabel("Server")
        SettingsCard {
            SettingsRow(
                "Version ${s.server.version}",
                hint = "Up ${duration(s.server.uptimeSeconds)}" + (if (s.server.uptimeSeconds < 600) " (restarted recently)" else "") +
                    (s.server.publicHost?.let { " · $it" } ?: ""),
                first = true,
            )
            SettingsRow(
                "${s.server.messageCount} messages",
                hint = "Database ${bytesText(s.server.dbBytes)} · bodies and attachments " +
                    (s.server.blobBytes?.let(::bytesText) ?: "…") + " · search index ${bytesText(s.server.searchIndexBytes)}",
            )
        }
    }
}

@Composable
private fun StatusDot(status: AccountStatus) {
    val c = MaelTheme.colors
    Box(
        Modifier.size(8.dp).background(
            when (status) {
                AccountStatus.Ok -> c.done
                AccountStatus.Syncing -> c.accent
                AccountStatus.Offline -> c.snooze
                AccountStatus.AuthError -> c.danger
            },
            CircleShape,
        ),
    )
}

@Composable
private fun AccountDetails(a: AccountHealth) {
    Column(Modifier.fillMaxWidth().padding(start = MaelSpacing.space5, end = MaelSpacing.space5, bottom = MaelSpacing.space3), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        val lines = listOfNotNull(a.statusDetail) +
            a.recentQuotaEvents.map { "${ago(it.at)}: ${it.detail}" } +
            a.mailboxes.map { "${it.name}: ${ago(it.lastSyncedAt)}" }
        lines.forEach { Text(it, style = MaelTheme.type.label, color = MaelTheme.colors.inkSubtle) }
    }
}
