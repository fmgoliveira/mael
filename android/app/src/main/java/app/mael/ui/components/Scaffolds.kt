package app.mael.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Kind, brief empty state centred in the available space. */
@Composable
fun EmptyState(text: String, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxSize().padding(MaelSpacing.space8), contentAlignment = Alignment.Center) {
        Text(text, style = MaelTheme.type.body, color = MaelTheme.colors.inkMuted, textAlign = TextAlign.Center)
    }
}
