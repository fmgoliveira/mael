package app.mael.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.mael.data.proto.Address
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * Every design-system component on one page, on the canvas gradient: for reviewing the look against the
 * web (debug builds show it from Settings › About; device tests screenshot it).
 */
@Composable
fun Gallery(modifier: Modifier = Modifier) {
    val colors = MaelTheme.colors
    var seg by remember { mutableStateOf("single") }
    var tab by remember { mutableStateOf("people") }
    var on by remember { mutableStateOf(true) }
    var choice by remember { mutableStateOf("delay") }
    var sheet by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf(false) }
    val email = rememberTextFieldState("ada@example.com")
    val empty = rememberTextFieldState()
    Canvas(modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState()).padding(MaelSpacing.space4),
            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        ) {
            Brand(height = 32.dp)
            Panel(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(MaelSpacing.space4), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3)) {
                    PageTitle("Appearance", hint = "These choices apply to this device.")
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
                        Button("Send", onClick = {}, variant = ButtonVariant.Primary, icon = MaelIcons.Send)
                        Button("Snooze", onClick = {})
                        Button("Reply", onClick = {}, variant = ButtonVariant.Ghost, icon = MaelIcons.Reply)
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
                        Button("Delete", onClick = {}, variant = ButtonVariant.Danger)
                        Button("Small", onClick = {}, size = ButtonSize.Sm)
                        IconButton(MaelIcons.Search, "Search", onClick = {})
                        IconButton(MaelIcons.Pin, "Pin", onClick = {}, active = true)
                        Avatar(Address("Ada Lovelace", "ada@example.com"), size = 32.dp, accountColor = colors.account(0))
                    }
                    Tabs(
                        listOf(Triple("people", "People", 3), Triple("invitations", "Invitations", null), Triple("newsletters", "Newsletters", 12)),
                        tab,
                        { tab = it },
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                        LabelChip("Work", colors.labelBg[5], colors.labelInk[5])
                        LabelChip("Until Mon 8:00", colors.snoozeSoft, colors.snooze)
                    }
                    TextField(email, "Email")
                    TextField(empty, "Server", placeholder = "mail.example.com")
                    Banner("Images are hidden to protect your privacy.", icon = MaelIcons.Image) {
                        Button("Show images", onClick = {}, size = ButtonSize.Sm)
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                        Button("Open sheet", onClick = { sheet = true })
                        Button("Open dialog", onClick = { dialog = true })
                    }
                }
            }
            SectionLabel("Layout")
            SettingsCard {
                SettingsRow("Conversations", hint = "Open on their own page", first = true) {
                    Seg(listOf("single" to "Single", "split" to "Split"), seg, { seg = it }, "Layout")
                }
                SettingsRow("Dark mode for styled mail", hint = "Invert newsletters that only come in white") {
                    Toggle(on, { on = it }, "Dark mode for styled mail")
                }
                SettingsRow("Mark as read") {
                    Dropdown(choice, listOf("immediately" to "Immediately", "delay" to "After one second", "manual" to "Only when I choose"), "Mark as read", { choice = it })
                }
            }
            Box(Modifier.padding(bottom = MaelSpacing.space12)) { Text(" ") }
        }
    }
    Sheet(sheet, onDismiss = { sheet = false }, title = "Snooze until") {
        MenuItem("Later today", onClick = { sheet = false }, icon = MaelIcons.Clock)
        MenuItem("Tomorrow", onClick = { sheet = false }, icon = MaelIcons.Sun)
        MenuItem("Next week", onClick = { sheet = false }, icon = MaelIcons.Calendar)
    }
    Dialog(
        dialog,
        onDismiss = { dialog = false },
        title = "Delete this signature?",
        actions = {
            Button("Cancel", onClick = { dialog = false }, variant = ButtonVariant.Ghost)
            Button("Delete", onClick = { dialog = false }, variant = ButtonVariant.Primary)
        },
    ) {
        Text("Addresses that use it will have no signature.", style = MaelTheme.type.body, color = colors.inkMuted)
    }
}
