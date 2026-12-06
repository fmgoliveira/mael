package app.mael.ui.composer

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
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
import app.mael.ui.nav.Routes
import app.mael.ui.theme.MaelTheme

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ComposerScreen(container: AppContainer, route: Routes.Composer, onClose: () -> Unit) {
    val colors = MaelTheme.colors
    Scaffold(
        containerColor = colors.bgRaised,
        topBar = {
            TopAppBar(
                title = { Text("New message", style = MaelTheme.type.heading) },
                navigationIcon = { IconButton(onClick = onClose) { Icon(MaelIcons.Close, contentDescription = "Close") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bgRaised),
            )
        },
    ) { padding ->
        EmptyState("The editor arrives with the composer.", Modifier.padding(padding))
    }
}
