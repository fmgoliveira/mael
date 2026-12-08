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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.Image
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import app.mael.data.avatars.AvatarLoader
import app.mael.data.proto.Address
import app.mael.ui.format.hueFor
import app.mael.ui.format.initials
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Where avatars get senders' pictures; none (previews, tests) means initials only. */
val LocalAvatars = staticCompositionLocalOf<AvatarLoader<ImageBitmap>?> { null }

/**
 * The sender's picture from their address book when the server has one (web `Avatar.svelte`), else two initials on the label colour pair hashed from the address (web `Avatar.svelte`: 600 weight, text at
 * 38% of the size), with the receiving account's dot at the bottom right when [accountColor] is given.
 */
@Composable
fun Avatar(address: Address?, modifier: Modifier = Modifier, size: Dp = MaelSize.sizeControl, accountColor: Color? = null) {
    val hue = hueFor(address?.email?.lowercase() ?: "")
    val colors = MaelTheme.colors
    val fontSize = with(LocalDensity.current) { (size * 0.38f).toSp() }
    val loader = LocalAvatars.current
    val email = address?.email
    val photo by produceState(email?.let { loader?.peek(it) }, email, loader) {
        // The slot may be reused for another address: start from that one's picture, or initials.
        value = email?.let { loader?.peek(it) }
        if (value == null && email != null && loader != null) value = runCatching { loader.load(email) }.getOrNull()
    }
    Box(modifier.size(size).clearAndSetSemantics {}) {
        Box(Modifier.size(size).background(colors.labelBg[hue.ordinal], CircleShape), contentAlignment = Alignment.Center) {
            val image = photo
            if (image != null) {
                Image(image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.size(size).clip(CircleShape))
            } else Text(
                initials(address),
                style = MaelTheme.type.label.copy(fontSize = fontSize, lineHeight = fontSize, fontWeight = FontWeight.SemiBold, letterSpacing = 0.01.em),
                color = colors.labelInk[hue.ordinal],
            )
        }
        if (accountColor != null) {
            Box(
                Modifier.align(Alignment.BottomEnd).offset(2.dp, 2.dp).size(14.dp)
                    .background(colors.bg, CircleShape).padding(2.dp).background(accountColor, CircleShape),
            )
        }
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
