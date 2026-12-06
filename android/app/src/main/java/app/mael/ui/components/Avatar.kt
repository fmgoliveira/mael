package app.mael.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import app.mael.data.proto.Address
import app.mael.ui.format.hueFor
import app.mael.ui.format.initials
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Two initials on the label colour pair hashed from the address (design system `Avatar`). Decorative. */
@Composable
fun Avatar(address: Address?, size: Dp = MaelSize.sizeControl, modifier: Modifier = Modifier) {
    val hue = hueFor(address?.email?.lowercase() ?: "")
    val colors = MaelTheme.colors
    Box(
        modifier.size(size).background(colors.labelBg[hue.ordinal], CircleShape).clearAndSetSemantics {},
        contentAlignment = Alignment.Center,
    ) {
        Text(initials(address), style = MaelTheme.type.label, color = colors.labelInk[hue.ordinal])
    }
}

/** The 10dp `account-*` dot that marks which account received a conversation in unified views. */
@Composable
fun AccountDot(color: Color, modifier: Modifier = Modifier) {
    Box(
        modifier
            .size(MaelSpacing.space2 + MaelSpacing.space1 / 2)
            .background(color, CircleShape)
            .border(MaelSpacing.space1 / 4, MaelTheme.colors.bg, CircleShape),
    )
}

/** The unread dot (`accent`). */
@Composable
fun UnreadDot(modifier: Modifier = Modifier) {
    Box(modifier.size(MaelSpacing.space2).background(MaelTheme.colors.accent, CircleShape))
}
