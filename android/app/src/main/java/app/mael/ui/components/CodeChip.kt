package app.mael.ui.components

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * Copies a one-time code. The clip is marked sensitive, so Android 13+ hides it from the clipboard
 * preview and from suggestions. Older versions show a short "Code copied" message instead of the
 * system's own confirmation.
 */
fun copyCode(context: Context, code: String) {
    val clip = ClipData.newPlainText("Code", code)
    clip.description.extras = PersistableBundle().apply { putBoolean(SENSITIVE, true) }
    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
        Toast.makeText(context, "Code copied", Toast.LENGTH_SHORT).show()
    }
}

/** `ClipDescription.EXTRA_IS_SENSITIVE` (API 33); the same string is ignored on older versions. */
private const val SENSITIVE = "android.content.extra.IS_SENSITIVE"

/**
 * "Copy 482913": tap to copy a one-time login code. At least 44dp tall to touch, except in a list row
 * ([compact]): the row itself is the large target there and a 44dp chip would stretch its line.
 */
@Composable
fun CodeChip(code: String, modifier: Modifier = Modifier, compact: Boolean = false) {
    val colors = MaelTheme.colors
    val context = LocalContext.current
    Row(
        modifier
            .clip(RoundedCornerShape(MaelRadius.radiusPill))
            .clickable(role = Role.Button, onClickLabel = "Copy code") { copyCode(context, code) }
            .then(if (compact) Modifier else Modifier.defaultMinSize(minHeight = TouchTarget))
            .padding(horizontal = MaelSpacing.space1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier
                .background(colors.accentSoft, RoundedCornerShape(MaelRadius.radiusPill))
                .padding(horizontal = MaelSpacing.space2, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        ) {
            Icon(MaelIcons.Copy, size = 12.dp, tint = colors.accentInk)
            Text("Copy $code", style = MaelTheme.type.caption, color = colors.accentInk, maxLines = 1)
        }
    }
}
