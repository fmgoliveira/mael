package app.mael.ui.thread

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
fun ThreadScreen(
    container: AppContainer,
    threadId: String,
    onBack: () -> Unit,
    onCompose: (Routes.Composer) -> Unit,
) {
    val colors = MaelTheme.colors
    Scaffold(
        containerColor = colors.bg,
        topBar = {
            TopAppBar(
                title = {},
                navigationIcon = { IconButton(onClick = onBack) { Icon(MaelIcons.Back, contentDescription = "Back") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = colors.bg),
            )
        },
    ) { padding ->
        EmptyState("Loading conversation.", Modifier.padding(padding))
    }
}
