// Generated from design/tokens.json — do not edit
package app.mael.ui.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

/** Colour tokens, light theme. */
object MaelColorsLight {
    val bg = Color(0xFFFFFFFF)
    val bgSidebar = Color(0xFFF7F7F5)
    val bgCanvas = Color(0xFFF2F3F8)
    val bgPanel = Color(0xA3FFFFFF)
    val glowA = Color(0x385163C4)
    val glowB = Color(0x2B9B4DCA)
    val bgRaised = Color(0xFFFFFFFF)
    val bgHover = Color(0xFFF1F1EF)
    val bgSelected = Color(0xFFEDEFF8)
    val bgInset = Color(0xFFF3F3F1)
    val line = Color(0xFFECECEA)
    val lineStrong = Color(0xFFD6D6D3)
    val ink = Color(0xFF1F1F1D)
    val inkMuted = Color(0xFF6B6A66)
    val inkSubtle = Color(0xFF72716D)
    val accent = Color(0xFF5163C4)
    val onAccent = Color(0xFFFFFFFF)
    val accentSoft = Color(0xFFEDEFF9)
    val accentInk = Color(0xFF3E4FA8)
    val findMatch = Color(0xFFFCE38A)
    val findCurrent = Color(0xFFF7B955)
    val snooze = Color(0xFF9A5B00)
    val snoozeSoft = Color(0xFFFDF1DC)
    val done = Color(0xFF1C7048)
    val doneSoft = Color(0xFFE3F4EA)
    val danger = Color(0xFFBE3127)
    val dangerSoft = Color(0xFFFCE8E6)
    val scrim = Color(0x660F0F0E)
    val account1 = Color(0xFF2A8DA0)
    val account2 = Color(0xFFD9622B)
    val account3 = Color(0xFF1F9D6B)
    val account4 = Color(0xFF9B4DCA)
    val account5 = Color(0xFFC9407A)
    val account6 = Color(0xFFB88A00)
    val account7 = Color(0xFFD64545)
    val account8 = Color(0xFF3F6FD8)
    val account9 = Color(0xFF6E9A1E)
    val account10 = Color(0xFF5B54D6)
    val account11 = Color(0xFF9A6A3A)
    val account12 = Color(0xFF5F7381)
    val labelGrayBg = Color(0xFFEDEDEB)
    val labelGrayInk = Color(0xFF5A5955)
    val labelBrownBg = Color(0xFFF3E9E2)
    val labelBrownInk = Color(0xFF7A4E2E)
    val labelOrangeBg = Color(0xFFFBE7D9)
    val labelOrangeInk = Color(0xFFA44B12)
    val labelYellowBg = Color(0xFFFBF1CF)
    val labelYellowInk = Color(0xFF866100)
    val labelGreenBg = Color(0xFFE1F1E6)
    val labelGreenInk = Color(0xFF2C6B45)
    val labelBlueBg = Color(0xFFE2EBFB)
    val labelBlueInk = Color(0xFF2350B8)
    val labelPurpleBg = Color(0xFFEEE6F8)
    val labelPurpleInk = Color(0xFF6B3FA8)
    val labelPinkBg = Color(0xFFF9E3EE)
    val labelPinkInk = Color(0xFFA3346E)
    val labelRedBg = Color(0xFFFBE4E1)
    val labelRedInk = Color(0xFFB0322A)
}

/** Colour tokens, dark theme. */
object MaelColorsDark {
    val bg = Color(0xFF191919)
    val bgSidebar = Color(0xFF202020)
    val bgCanvas = Color(0xFF131315)
    val bgPanel = Color(0x9E191919)
    val glowA = Color(0x527C95FF)
    val glowB = Color(0x40C3A4F0)
    val bgRaised = Color(0xFF252525)
    val bgHover = Color(0xFF2A2A2A)
    val bgSelected = Color(0xFF252C45)
    val bgInset = Color(0xFF1E1E1E)
    val line = Color(0xFF2C2C2C)
    val lineStrong = Color(0xFF3B3B3B)
    val ink = Color(0xFFEDEDEB)
    val inkMuted = Color(0xFFA5A4A0)
    val inkSubtle = Color(0xFF8C8B87)
    val accent = Color(0xFF7C95FF)
    val onAccent = Color(0xFF0E1430)
    val accentSoft = Color(0xFF232B47)
    val accentInk = Color(0xFF9BAEFF)
    val findMatch = Color(0xFF6E5A12)
    val findCurrent = Color(0xFF8A5C0A)
    val snooze = Color(0xFFF0B354)
    val snoozeSoft = Color(0xFF3A2E17)
    val done = Color(0xFF5BC98F)
    val doneSoft = Color(0xFF16301F)
    val danger = Color(0xFFFF8A7F)
    val dangerSoft = Color(0xFF3A1C1A)
    val scrim = Color(0x99000000)
    val account1 = Color(0xFF5CC3D6)
    val account2 = Color(0xFFF4A672)
    val account3 = Color(0xFF5BC98F)
    val account4 = Color(0xFFC3A4F0)
    val account5 = Color(0xFFF0A0C8)
    val account6 = Color(0xFFEBCB6B)
    val account7 = Color(0xFFF08A8A)
    val account8 = Color(0xFF8FB0F5)
    val account9 = Color(0xFFB5D96A)
    val account10 = Color(0xFFA9A4F2)
    val account11 = Color(0xFFD8B08A)
    val account12 = Color(0xFFA8B7C2)
    val labelGrayBg = Color(0xFF33332F)
    val labelGrayInk = Color(0xFFC9C8C4)
    val labelBrownBg = Color(0xFF3A2C22)
    val labelBrownInk = Color(0xFFE0B898)
    val labelOrangeBg = Color(0xFF43281A)
    val labelOrangeInk = Color(0xFFF4A672)
    val labelYellowBg = Color(0xFF3D3418)
    val labelYellowInk = Color(0xFFEBCB6B)
    val labelGreenBg = Color(0xFF1D3527)
    val labelGreenInk = Color(0xFF86D4A3)
    val labelBlueBg = Color(0xFF1E2B47)
    val labelBlueInk = Color(0xFF93B4F5)
    val labelPurpleBg = Color(0xFF30243F)
    val labelPurpleInk = Color(0xFFC3A4F0)
    val labelPinkBg = Color(0xFF3F2232)
    val labelPinkInk = Color(0xFFF0A0C8)
    val labelRedBg = Color(0xFF432320)
    val labelRedInk = Color(0xFFF4998F)
}

/** Shadow tokens as CSS strings (reference only; Compose elevation is chosen per component). */
object MaelShadowsLight {
    const val shadowSm = "0 1px 2px #0000000F"
    const val shadowPop = "0 0 0 1px #0000000D, 0 8px 24px #00000014"
    const val shadowWindow = "0 0 0 1px #0000000F, 0 24px 64px #0000002E"
}

object MaelShadowsDark {
    const val shadowSm = "0 1px 2px #00000066"
    const val shadowPop = "0 0 0 1px #FFFFFF14, 0 8px 24px #00000080"
    const val shadowWindow = "0 0 0 1px #FFFFFF1A, 0 24px 64px #000000A6"
}

/** One layer of a CSS box-shadow: offset, blur and spread in dp. */
data class MaelShadowLayer(val x: Dp, val y: Dp, val blur: Dp, val spread: Dp, val color: Color)

/** Shadow tokens as layers, light theme (drawn with Modifier.dropShadow, first layer on top). */
object MaelShadowLayersLight {
    val shadowSm = listOf(MaelShadowLayer(0.dp, 1.dp, 2.dp, 0.dp, Color(0x0F000000)))
    val shadowPop = listOf(MaelShadowLayer(0.dp, 0.dp, 0.dp, 1.dp, Color(0x0D000000)), MaelShadowLayer(0.dp, 8.dp, 24.dp, 0.dp, Color(0x14000000)))
    val shadowWindow = listOf(MaelShadowLayer(0.dp, 0.dp, 0.dp, 1.dp, Color(0x0F000000)), MaelShadowLayer(0.dp, 24.dp, 64.dp, 0.dp, Color(0x2E000000)))
}

/** Shadow tokens as layers, dark theme (drawn with Modifier.dropShadow, first layer on top). */
object MaelShadowLayersDark {
    val shadowSm = listOf(MaelShadowLayer(0.dp, 1.dp, 2.dp, 0.dp, Color(0x66000000)))
    val shadowPop = listOf(MaelShadowLayer(0.dp, 0.dp, 0.dp, 1.dp, Color(0x14FFFFFF)), MaelShadowLayer(0.dp, 8.dp, 24.dp, 0.dp, Color(0x80000000)))
    val shadowWindow = listOf(MaelShadowLayer(0.dp, 0.dp, 0.dp, 1.dp, Color(0x1AFFFFFF)), MaelShadowLayer(0.dp, 24.dp, 64.dp, 0.dp, Color(0xA6000000)))
}

/** Font family stacks (CSS strings); the theme maps them to bundled fonts. */
object MaelFontFamilies {
    const val sans = "Inter, \"Segoe UI Variable Text\", \"Segoe UI\", Roboto, system-ui, sans-serif"
    const val mono = "\"JetBrains Mono\", ui-monospace, Consolas, monospace"
    const val display = "\"Bricolage Grotesque\", Inter, \"Segoe UI Variable Display\", \"Segoe UI\", Roboto, system-ui, sans-serif"
}

/** Spacing tokens in dp. */
object MaelSpacing {
    val space1 = 4.dp
    val space2 = 8.dp
    val space3 = 12.dp
    val space4 = 16.dp
    val space5 = 20.dp
    val space6 = 24.dp
    val space8 = 32.dp
    val space12 = 48.dp
}

/** Corner radius tokens in dp. */
object MaelRadius {
    val radiusXs = 4.dp
    val radiusSm = 6.dp
    val radiusMd = 10.dp
    val radiusLg = 14.dp
    val radiusPill = 999.dp
}

/** Fixed layout dimensions in dp (desktop values; Android touch targets are set per component). */
object MaelSize {
    val sizeSidebar = 240.dp
    val sizeList = 380.dp
    val sizeRow = 68.dp
    val sizeRowCozy = 52.dp
    val sizeRowCompact = 36.dp
    val sizeControl = 32.dp
    val sizeComposer = 640.dp
}

/** Motion durations in milliseconds. */
object MaelDuration {
    const val durInstant: Int = 80
    const val durFast: Int = 140
    const val durBase: Int = 220
    const val durSlow: Int = 320
}

/** Easing curves. */
object MaelEasing {
    val easeOut = CubicBezierEasing(0.2f, 0.8f, 0.2f, 1f)
    val easeInOut = CubicBezierEasing(0.65f, 0f, 0.35f, 1f)
    val easeIn = CubicBezierEasing(0.4f, 0f, 1f, 1f)
    val easeSpring = CubicBezierEasing(0.34f, 1.4f, 0.64f, 1f)
}

/** Type styles. Android sizes follow the "Android: Nsp/Msp" note in each token; otherwise desktop px become sp. */
object MaelType {
    val display = TextStyle(fontSize = 28.sp, lineHeight = 34.sp, fontWeight = FontWeight(650), letterSpacing = (-0.02).em)
    val title = TextStyle(fontSize = 20.sp, lineHeight = 28.sp, fontWeight = FontWeight(600), letterSpacing = (-0.01).em)
    val heading = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, fontWeight = FontWeight(600))
    val body = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, fontWeight = FontWeight(400))
    val bodyStrong = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, fontWeight = FontWeight(600))
    val reading = TextStyle(fontSize = 16.sp, lineHeight = 25.sp, fontWeight = FontWeight(400))
    val label = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight(500))
    val caption = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight(400))
    val code = TextStyle(fontSize = 13.sp, lineHeight = 20.sp, fontWeight = FontWeight(400))
}
