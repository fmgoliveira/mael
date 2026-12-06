package app.mael.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.settings.Density
import app.mael.data.settings.DevicePrefs
import app.mael.data.settings.SyncedSettings
import app.mael.ui.components.TouchTarget
import app.mael.ui.inbox.SmartInboxMode
import app.mael.ui.inbox.SwipeAction
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonPrimitive

/** List density, Smart Inbox presentation and the four swipe slots. */
@Composable
fun ListSettings(container: AppContainer) {
    val prefs by container.prefs.prefs.collectAsStateWithLifecycle(DevicePrefs())
    val synced by container.mail.settings.collectAsStateWithLifecycle(SyncedSettings())
    val scope = rememberCoroutineScope()
    SettingsGroup(title = "List") {
        Segmented(
            label = "Density",
            options = Density.entries,
            selected = prefs.density,
            text = { it.name },
            onSelect = { scope.launch { container.prefs.setDensity(it) } },
        )
        Segmented(
            label = "Smart Inbox",
            options = SmartInboxMode.entries,
            selected = synced.smartInbox,
            text = { it.name },
            onSelect = { mode -> scope.launch { container.mail.setSetting("smartInbox", JsonPrimitive(mode.name.lowercase())) } },
        )
    }
    SettingsGroup(title = "Swipe actions") {
        val s = prefs.swipe
        fun set(update: (SwipeAction) -> app.mael.ui.inbox.SwipeConfig): (SwipeAction) -> Unit = { a ->
            scope.launch { container.prefs.setSwipe(update(a)) }
        }
        ActionPicker("Short swipe right", s.rightShort, set { s.copy(rightShort = it) })
        ActionPicker("Long swipe right", s.rightLong, set { s.copy(rightLong = it) })
        ActionPicker("Short swipe left", s.leftShort, set { s.copy(leftShort = it) })
        ActionPicker("Long swipe left", s.leftLong, set { s.copy(leftLong = it) })
    }
}

/** Segmented control: a soft track with the active option filled (design system Controls). */
@Composable
private fun <T> Segmented(label: String, options: List<T>, selected: T, text: (T) -> String, onSelect: (T) -> Unit) {
    val colors = MaelTheme.colors
    Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        Text(label, style = MaelTheme.type.body, color = colors.ink)
        Row(
            Modifier.fillMaxWidth().background(colors.bgHover, RoundedCornerShape(MaelRadius.radiusMd)).padding(MaelSpacing.space1),
        ) {
            options.forEach { o ->
                val active = o == selected
                Box(
                    Modifier
                        .weight(1f)
                        .heightIn(min = TouchTarget - MaelSpacing.space2)
                        .background(if (active) colors.bgRaised else colors.bgHover, RoundedCornerShape(MaelRadius.radiusSm))
                        .semantics { this.selected = active }
                        .clickable(role = Role.RadioButton) { onSelect(o) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(text(o), style = MaelTheme.type.label, color = if (active) colors.ink else colors.inkMuted)
                }
            }
        }
    }
}

@Composable
private fun ActionPicker(label: String, value: SwipeAction, onPick: (SwipeAction) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val colors = MaelTheme.colors
    Box {
        Row(
            Modifier.fillMaxWidth().heightIn(min = TouchTarget).clickable(role = Role.DropdownList) { open = true },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(label, style = MaelTheme.type.body, color = colors.ink, modifier = Modifier.weight(1f))
            Text(value.label, style = MaelTheme.type.body, color = colors.accentInk)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = colors.bgRaised) {
            SwipeAction.entries.forEach { a ->
                DropdownMenuItem(text = { Text(a.label) }, onClick = { open = false; onPick(a) })
            }
        }
    }
}
