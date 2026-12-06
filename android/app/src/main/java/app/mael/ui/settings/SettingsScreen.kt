package app.mael.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.ui.components.GhostButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(container: AppContainer, onBack: () -> Unit) {
    val colors = MaelTheme.colors
    val session by container.auth.session.collectAsStateWithLifecycle(initialValue = null)
    val scope = rememberCoroutineScope()
    Scaffold(
        containerColor = colors.bg,
        topBar = {
            TopAppBar(
                title = { Text("Settings", style = MaelTheme.type.title) },
                navigationIcon = {
                    IconButton(onClick = onBack) { Icon(MaelIcons.ChevronLeft, contentDescription = "Back") }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bgSidebar),
            )
        },
    ) { padding ->
        Column(
            Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(MaelSpacing.space4),
            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space4),
        ) {
            ListSettings(container)
            SettingsGroup(title = "Account") {
                SettingsRow(label = "Signed in as", hint = session?.email ?: "")
                SettingsRow(label = "Server", hint = session?.serverUrl ?: "")
                GhostButton(
                    text = "Sign out",
                    danger = true,
                    onClick = { scope.launch { container.auth.logout() } },
                )
            }
        }
    }
}

/** A titled card of settings rows, per the design system's settings layout. */
@Composable
fun SettingsGroup(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        Text(title, style = MaelTheme.type.heading, color = MaelTheme.colors.ink)
        Column(
            Modifier
                .fillMaxWidth()
                .background(MaelTheme.colors.bgInset, RoundedCornerShape(MaelRadius.radiusLg))
                .padding(MaelSpacing.space4),
            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        ) { content() }
    }
}

/** Label on the first line, hint below in `ink-muted`. */
@Composable
fun SettingsRow(label: String, hint: String) {
    Column {
        Text(label, style = MaelTheme.type.body, color = MaelTheme.colors.ink)
        if (hint.isNotEmpty()) Text(hint, style = MaelTheme.type.caption, color = MaelTheme.colors.inkMuted)
    }
}
