package app.mael.ui.inbox

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.mael.AppContainer
import app.mael.ui.components.EmptyState
import app.mael.ui.components.MaelIcons
import app.mael.ui.theme.MaelTheme

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InboxScreen(
    container: AppContainer,
    onOpenThread: (String) -> Unit,
    onCompose: () -> Unit,
    onSettings: () -> Unit,
) {
    val colors = MaelTheme.colors
    Scaffold(
        containerColor = colors.bg,
        topBar = {
            TopAppBar(
                title = { Text("Inbox", style = MaelTheme.type.title) },
                actions = {
                    IconButton(onClick = onSettings) { Icon(MaelIcons.Settings, contentDescription = "Settings") }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bgSidebar),
            )
        },
        floatingActionButton = {
            FloatingActionButton(onClick = onCompose, containerColor = colors.accent, contentColor = colors.onAccent) {
                Icon(MaelIcons.Compose, contentDescription = "Compose")
            }
        },
    ) { padding ->
        EmptyState("You're all done. Nothing left in your inbox.", Modifier.padding(padding))
    }
}
