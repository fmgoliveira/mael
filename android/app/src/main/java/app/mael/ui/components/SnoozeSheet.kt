package app.mael.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import app.mael.ui.format.Preset
import app.mael.ui.format.presets
import app.mael.ui.format.whenText
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/**
 * Bottom sheet with snooze (or send-later) presets and "Pick date and time…", as the web's `TimeChoices`.
 * [extra] goes under the choices (the composer's reminder).
 */
@Composable
fun TimeSheet(
    title: String,
    snooze: Boolean,
    onPick: (Preset) -> Unit,
    onDismiss: () -> Unit,
    extra: (@Composable ColumnScope.() -> Unit)? = null,
) {
    val now = remember { ZonedDateTime.now() }
    val choices = remember(now, snooze) { presets(now, snooze) }
    var custom by remember { mutableStateOf(false) }
    Sheet(visible = true, onDismiss = onDismiss, title = title) {
        if (!custom) {
            choices.forEach { p ->
                MenuItem(p.label, onClick = { onPick(p) }, trailing = {
                    Text(whenText(p.at, now), style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
                })
            }
            MenuItem("Pick date and time…", onClick = { custom = true }, icon = MaelIcons.Calendar)
        } else {
            CustomTime(now, if (snooze) "Snooze" else "Schedule", onBack = { custom = false }, onPick = onPick)
        }
        extra?.invoke(this)
    }
}

/** Day and time from two dropdowns (no system picker): the next 60 days, every 15 minutes. */
@Composable
private fun CustomTime(now: ZonedDateTime, verb: String, onBack: () -> Unit, onPick: (Preset) -> Unit) {
    val today = now.toLocalDate()
    val days = remember(today) {
        val fmt = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)
        (0L until 60L).map { i ->
            val d = today.plusDays(i)
            d to when (i) {
                0L -> "Today"
                1L -> "Tomorrow"
                else -> d.format(fmt)
            }
        }
    }
    val times = remember {
        val fmt = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)
        (0 until 24 * 4).map { i -> LocalTime.of(i / 4, (i % 4) * 15).let { it to it.format(fmt) } }
    }
    var day by remember { mutableStateOf<LocalDate>(today.plusDays(1)) }
    var slot by remember { mutableIntStateOf(9 * 4) }
    val at = ZonedDateTime.of(day, times[slot].first, now.zone)
    val valid = at.isAfter(ZonedDateTime.now())
    Column(
        Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3),
        verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
            Dropdown(day, days, "Day", { day = it }, Modifier.weight(1f))
            Dropdown(slot, times.mapIndexed { i, t -> i to t.second }, "Time", { slot = it }, Modifier.weight(1f))
        }
        if (!valid) Text("Pick a time in the future.", style = MaelTheme.type.label, color = MaelTheme.colors.danger)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2, Alignment.End)) {
            Button("Back", onClick = onBack, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
            Button(verb, onClick = {
                val ms = at.toInstant().toEpochMilli()
                onPick(Preset("custom", whenText(ms, ZonedDateTime.now()), ms))
            }, variant = ButtonVariant.Primary, size = ButtonSize.Sm, enabled = valid)
        }
    }
}
