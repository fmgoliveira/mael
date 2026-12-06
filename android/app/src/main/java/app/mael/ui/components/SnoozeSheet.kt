package app.mael.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import app.mael.ui.format.Preset
import app.mael.ui.format.presets
import app.mael.ui.format.whenText
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.time.ZonedDateTime

/** Bottom sheet with snooze (or send-later) presets, as on the web. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TimeSheet(title: String, snooze: Boolean, onPick: (Preset) -> Unit, onDismiss: () -> Unit) {
    val now = remember { ZonedDateTime.now() }
    val choices = remember(now, snooze) { presets(now, snooze) }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded)),
        containerColor = MaelTheme.colors.bgRaised,
        shape = RoundedCornerShape(topStart = MaelRadius.radiusLg, topEnd = MaelRadius.radiusLg),
    ) {
        Column(Modifier.navigationBarsPadding().padding(bottom = MaelSpacing.space4)) {
            Text(
                title,
                style = MaelTheme.type.heading,
                color = MaelTheme.colors.ink,
                modifier = Modifier.padding(horizontal = MaelSpacing.space6, vertical = MaelSpacing.space2),
            )
            choices.forEach { p ->
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = TouchTarget)
                        .clickable { onPick(p) }
                        .padding(horizontal = MaelSpacing.space6),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(p.label, style = MaelTheme.type.body, color = MaelTheme.colors.ink)
                    Text(whenText(p.at, now), style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
                }
            }
        }
    }
}
