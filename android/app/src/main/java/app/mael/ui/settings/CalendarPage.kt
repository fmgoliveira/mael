package app.mael.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.mael.AppContainer
import app.mael.data.settings.SyncedSettings
import app.mael.ui.components.Dropdown
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.time.ZoneId
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

private val DAYS = listOf(1 to "M", 2 to "T", 3 to "W", 4 to "T", 5 to "F", 6 to "S", 7 to "S")
private val DAY_NAMES = listOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")
private val HALF_HOURS = (0..47).map { "%02d:%02d".format(it / 2, if (it % 2 == 0) 0 else 30) }.let { l -> l.map { it to it } }
private val BUFFERS = listOf(0, 5, 10, 15, 30).map { it to if (it == 0) "None" else "$it min" }

/**
 * Calendar settings (web `Calendar.svelte`): the working days and hours "Insert availability" offers
 * times in, a buffer around events and the time zone. Kept on the server like the other settings.
 */
@Composable
internal fun CalendarPage(container: AppContainer, onBack: () -> Unit) {
    val (synced, set) = rememberSynced(container)
    val zone = synced.calendarZone ?: ZoneId.systemDefault().id
    val zones = (setOf(zone, ZoneId.systemDefault().id) + ZoneId.getAvailableZoneIds().filter { '/' in it && !it.startsWith("Etc/") }.sorted())
        .map { it to it.replace('_', ' ') }
    SettingsScaffold(
        "Calendar",
        onBack,
        hint = "Mael only reads your Google and Microsoft calendars; it never changes them. To connect one, reconnect the account under Accounts.",
    ) {
        SectionLabel("Working days")
        SettingsCard {
            SettingsRow("Days you take meetings", hint = "Free times are only offered on these days.", first = true, stacked = true) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                    DAYS.forEachIndexed { i, (n, short) ->
                        val on = n in synced.workDays
                        DayChip(
                            text = short,
                            on = on,
                            name = DAY_NAMES[i],
                            onToggle = {
                                val next = (if (on) synced.workDays - n else synced.workDays + n).sorted()
                                if (next.isNotEmpty()) set(SyncedSettings.WORK_DAYS, JsonArray(next.map { JsonPrimitive(it) }))
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
        SectionLabel("Hours")
        SettingsCard {
            SettingsRow("From", first = true) {
                Dropdown(synced.workStart, HALF_HOURS, "Working day starts", { set(SyncedSettings.WORK_START, JsonPrimitive(it)) })
            }
            SettingsRow("Until") {
                Dropdown(synced.workEnd, HALF_HOURS, "Working day ends", { set(SyncedSettings.WORK_END, JsonPrimitive(it)) })
            }
            SettingsRow("Buffer around events", hint = "Keeps free times this far from meetings.") {
                Dropdown(synced.bufferMin, BUFFERS, "Buffer", { set(SyncedSettings.BUFFER_MIN, JsonPrimitive(it)) })
            }
        }
        SectionLabel("Time zone")
        SettingsCard {
            SettingsRow("Your time zone", hint = "Working hours are read in this zone, and the times you insert name it.", first = true, stacked = true) {
                Dropdown(zone, zones, "Time zone", { set(SyncedSettings.CALENDAR_ZONE, JsonPrimitive(it)) }, Modifier.fillMaxWidth())
            }
        }
    }
}

@Composable
private fun DayChip(text: String, on: Boolean, name: String, onToggle: () -> Unit, modifier: Modifier) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(8.dp)
    Box(
        modifier
            .defaultMinSize(minHeight = 44.dp)
            .background(if (on) colors.accent else colors.bgInset, shape)
            .border(1.dp, if (on) colors.accent else colors.line, shape)
            .semantics { contentDescription = name }
            .toggleable(on, role = Role.Checkbox) { onToggle() },
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = MaelTheme.type.label, color = if (on) colors.onAccent else colors.ink)
    }
}
