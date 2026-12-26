package app.mael.ui.composer

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.mael.AppContainer
import app.mael.data.proto.FreeSlots
import app.mael.data.settings.SyncedSettings
import app.mael.ui.agenda.availabilityLead
import app.mael.ui.agenda.preselect
import app.mael.ui.agenda.slotText
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Dropdown
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.Sheet
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.time.ZoneId
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonPrimitive

private val RANGES = listOf(3, 5, 7).map { it to "$it working days" }
private val LENGTHS = (1..48).map { it * 5 }.map { m ->
    m to if (m >= 60) "${m / 60} h${if (m % 60 != 0) " ${m % 60} min" else ""}" else "$m min"
}

/**
 * "Insert availability" (web `AvailabilityPopover.svelte`): free times from the person's calendars,
 * up to eight, five ticked and spread over the days. Insert puts the chosen ones into the message as a
 * line naming the time zone and a bullet list. Read-only: nothing is booked or sent.
 */
@Composable
internal fun AvailabilitySheet(
    container: AppContainer,
    synced: SyncedSettings,
    enabled: Boolean,
    onInsert: (lead: String, items: List<String>) -> Unit,
    onOpenSettings: () -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = MaelTheme.colors
    var days by remember { mutableStateOf(5) }
    var duration by remember { mutableStateOf(30) }
    var data by remember { mutableStateOf<FreeSlots?>(null) }
    var ticked by remember { mutableStateOf(setOf<Int>()) }
    var loading by remember { mutableStateOf(enabled) }
    var failed by remember { mutableStateOf(false) }
    val zoneName = synced.calendarZone ?: ZoneId.systemDefault().id

    // The hours are in this zone; the first use saves this phone's zone so every device agrees.
    LaunchedEffect(Unit) {
        if (synced.calendarZone == null) runCatching { container.mail.setSetting(SyncedSettings.CALENDAR_ZONE, JsonPrimitive(zoneName)) }
    }
    LaunchedEffect(days, duration, enabled) {
        if (!enabled) return@LaunchedEffect
        loading = true
        failed = false
        runCatching { container.settingsApi.freeSlots(days, duration, zoneName) }
            .onSuccess {
                data = it
                val zone = runCatching { ZoneId.of(it.timeZone) }.getOrDefault(ZoneId.systemDefault())
                ticked = preselect(it.slots, zone)
                // Older than 15 minutes: the server reads the calendar again, so look once more.
                val stale = it.syncedAt == null || System.currentTimeMillis() - it.syncedAt > 15 * 60_000
                if (stale) {
                    delay(4_000)
                    runCatching { container.settingsApi.freeSlots(days, duration, zoneName) }.onSuccess { again ->
                        data = again
                        ticked = preselect(again.slots, zone)
                    }
                }
            }
            .onFailure { failed = true }
        loading = false
    }

    Sheet(visible = true, onDismiss = onDismiss, title = "Insert availability") {
        if (!enabled) {
            Text(
                "Your calendar is not connected yet. Mael reads Google and Microsoft calendars (it never writes). Reconnect an account to share it.",
                style = MaelTheme.type.label,
                color = colors.inkMuted,
                modifier = Modifier.padding(MaelSpacing.space3),
            )
            Box(Modifier.padding(MaelSpacing.space3)) {
                Button("Open Settings → Accounts", onClick = { onDismiss(); onOpenSettings() }, size = ButtonSize.Sm)
            }
            return@Sheet
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3),
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Dropdown(days, RANGES, "Look ahead", { days = it }, Modifier.weight(1f))
            Dropdown(duration, LENGTHS, "Length", { duration = it }, Modifier.weight(1f))
        }
        val d = data
        val zone = remember(d?.timeZone) { runCatching { ZoneId.of(d?.timeZone ?: zoneName) }.getOrDefault(ZoneId.systemDefault()) }
        when {
            failed -> {
                Text("Could not load your free times.", style = MaelTheme.type.label, color = colors.inkMuted, modifier = Modifier.padding(MaelSpacing.space3))
            }
            d == null && loading -> {
                Text("Looking at your calendar…", style = MaelTheme.type.label, color = colors.inkMuted, modifier = Modifier.padding(MaelSpacing.space3))
            }
            d != null && d.slots.isEmpty() -> {
                Text(
                    "No free time of that length in the next $days working days.",
                    style = MaelTheme.type.label,
                    color = colors.inkMuted,
                    modifier = Modifier.padding(MaelSpacing.space3),
                )
                if (days < 7) Box(Modifier.padding(horizontal = MaelSpacing.space3)) { Button("Look at 7 days", onClick = { days = 7 }, size = ButtonSize.Sm) }
            }
            d != null -> {
                d.slots.forEachIndexed { i, s ->
                    val on = i in ticked
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .defaultMinSize(minHeight = 48.dp)
                            .toggleable(on, role = Role.Checkbox) { ticked = if (on) ticked - i else ticked + i }
                            .padding(horizontal = MaelSpacing.space3),
                        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            Modifier.size(20.dp)
                                .background(if (on) colors.accent else androidx.compose.ui.graphics.Color.Transparent, RoundedCornerShape(5.dp))
                                .border(1.5.dp, if (on) colors.accent else colors.lineStrong, RoundedCornerShape(5.dp)),
                            contentAlignment = Alignment.Center,
                        ) { if (on) Icon(MaelIcons.Check, size = 14.dp, tint = colors.onAccent) }
                        Text(slotText(s.startMs, s.endMs, zone), style = MaelTheme.type.body, color = colors.ink)
                    }
                }
                Text("Times in ${d.timeZone}", style = MaelTheme.type.caption, color = colors.inkSubtle, modifier = Modifier.padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space1))
                val chosen = d.slots.filterIndexed { i, _ -> i in ticked }
                Row(
                    Modifier.fillMaxWidth().padding(MaelSpacing.space3),
                    horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2, Alignment.End),
                ) {
                    Button("Cancel", onClick = onDismiss, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
                    Button(
                        "Insert${if (chosen.isNotEmpty()) " ${chosen.size}" else ""}",
                        onClick = {
                            onInsert(availabilityLead(d.timeZone), chosen.map { slotText(it.startMs, it.endMs, zone) })
                            onDismiss()
                        },
                        variant = ButtonVariant.Primary,
                        size = ButtonSize.Sm,
                        enabled = chosen.isNotEmpty(),
                    )
                }
            }
        }
    }
}
