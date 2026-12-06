package app.mael.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import app.mael.R

/**
 * Colour tokens of one theme, as a value so screens can read them through [MaelTheme.colors].
 * Built only from the generated [MaelColorsLight] / [MaelColorsDark]; never add a literal here.
 */
@Immutable
data class MaelColors(
    val isDark: Boolean,
    val bg: Color,
    val bgSidebar: Color,
    val bgCanvas: Color,
    val bgRaised: Color,
    val bgHover: Color,
    val bgSelected: Color,
    val bgInset: Color,
    val line: Color,
    val lineStrong: Color,
    val ink: Color,
    val inkMuted: Color,
    val inkSubtle: Color,
    val accent: Color,
    val onAccent: Color,
    val accentSoft: Color,
    val accentInk: Color,
    val snooze: Color,
    val snoozeSoft: Color,
    val done: Color,
    val doneSoft: Color,
    val danger: Color,
    val dangerSoft: Color,
    val scrim: Color,
    /** `account-1` … `account-12`, in order. */
    val accounts: List<Color>,
    /** `label-<hue>-bg`, hues in token order: gray, brown, orange, yellow, green, blue, purple, pink, red. */
    val labelBg: List<Color>,
    /** `label-<hue>-ink`, same order as [labelBg]. */
    val labelInk: List<Color>,
) {
    /** Colour of an account by its position (0-based), wrapping after twelve. */
    fun account(index: Int): Color = accounts[Math.floorMod(index, accounts.size)]
}

private val LightColors = with(MaelColorsLight) {
    MaelColors(
        isDark = false, bg = bg, bgSidebar = bgSidebar, bgCanvas = bgCanvas, bgRaised = bgRaised,
        bgHover = bgHover, bgSelected = bgSelected, bgInset = bgInset, line = line, lineStrong = lineStrong,
        ink = ink, inkMuted = inkMuted, inkSubtle = inkSubtle, accent = accent, onAccent = onAccent,
        accentSoft = accentSoft, accentInk = accentInk, snooze = snooze, snoozeSoft = snoozeSoft,
        done = done, doneSoft = doneSoft, danger = danger, dangerSoft = dangerSoft, scrim = scrim,
        accounts = listOf(
            account1, account2, account3, account4, account5, account6,
            account7, account8, account9, account10, account11, account12,
        ),
        labelBg = listOf(
            labelGrayBg, labelBrownBg, labelOrangeBg, labelYellowBg, labelGreenBg,
            labelBlueBg, labelPurpleBg, labelPinkBg, labelRedBg,
        ),
        labelInk = listOf(
            labelGrayInk, labelBrownInk, labelOrangeInk, labelYellowInk, labelGreenInk,
            labelBlueInk, labelPurpleInk, labelPinkInk, labelRedInk,
        ),
    )
}

private val DarkColors = with(MaelColorsDark) {
    MaelColors(
        isDark = true, bg = bg, bgSidebar = bgSidebar, bgCanvas = bgCanvas, bgRaised = bgRaised,
        bgHover = bgHover, bgSelected = bgSelected, bgInset = bgInset, line = line, lineStrong = lineStrong,
        ink = ink, inkMuted = inkMuted, inkSubtle = inkSubtle, accent = accent, onAccent = onAccent,
        accentSoft = accentSoft, accentInk = accentInk, snooze = snooze, snoozeSoft = snoozeSoft,
        done = done, doneSoft = doneSoft, danger = danger, dangerSoft = dangerSoft, scrim = scrim,
        accounts = listOf(
            account1, account2, account3, account4, account5, account6,
            account7, account8, account9, account10, account11, account12,
        ),
        labelBg = listOf(
            labelGrayBg, labelBrownBg, labelOrangeBg, labelYellowBg, labelGreenBg,
            labelBlueBg, labelPurpleBg, labelPinkBg, labelRedBg,
        ),
        labelInk = listOf(
            labelGrayInk, labelBrownInk, labelOrangeInk, labelYellowInk, labelGreenInk,
            labelBlueInk, labelPurpleInk, labelPinkInk, labelRedInk,
        ),
    )
}

/** Material colour roles mapped onto Mael tokens, so stock Material 3 components look like Mael. */
private fun MaelColors.toScheme(): ColorScheme {
    val base = if (isDark) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = accentSoft,
        onPrimaryContainer = accentInk,
        inversePrimary = accentInk,
        secondary = accentInk,
        onSecondary = onAccent,
        secondaryContainer = accentSoft,
        onSecondaryContainer = accentInk,
        tertiary = snooze,
        onTertiary = bg,
        tertiaryContainer = snoozeSoft,
        onTertiaryContainer = snooze,
        background = bg,
        onBackground = ink,
        surface = bg,
        onSurface = ink,
        surfaceVariant = bgInset,
        onSurfaceVariant = inkMuted,
        surfaceTint = bg,
        inverseSurface = ink,
        inverseOnSurface = bg,
        error = danger,
        onError = bg,
        errorContainer = dangerSoft,
        onErrorContainer = danger,
        outline = lineStrong,
        outlineVariant = line,
        scrim = scrim,
        surfaceBright = bgRaised,
        surfaceDim = bgCanvas,
        surfaceContainerLowest = bg,
        surfaceContainerLow = bg,
        surfaceContainer = bgSidebar,
        surfaceContainerHigh = bgRaised,
        surfaceContainerHighest = bgInset,
    )
}

/** Bricolage Grotesque for `display` and `title`; the rest uses the platform sans (Roboto). */
val DisplayFamily = FontFamily(Font(R.font.bricolage_grotesque))

/** Mael type styles with the theme's font families applied. */
@Immutable
data class MaelTypography(
    val display: TextStyle = MaelType.display.copy(fontFamily = DisplayFamily),
    val title: TextStyle = MaelType.title.copy(fontFamily = DisplayFamily),
    val heading: TextStyle = MaelType.heading,
    val body: TextStyle = MaelType.body,
    val bodyStrong: TextStyle = MaelType.bodyStrong,
    val reading: TextStyle = MaelType.reading,
    val label: TextStyle = MaelType.label,
    val caption: TextStyle = MaelType.caption,
    val code: TextStyle = MaelType.code.copy(fontFamily = FontFamily.Monospace),
)

private fun MaelTypography.toMaterial() = Typography(
    displayLarge = display,
    displayMedium = display,
    displaySmall = display,
    headlineLarge = display,
    headlineMedium = title,
    headlineSmall = title,
    titleLarge = title,
    titleMedium = heading,
    titleSmall = bodyStrong,
    bodyLarge = body,
    bodyMedium = body,
    bodySmall = caption,
    labelLarge = label,
    labelMedium = label,
    labelSmall = caption,
)

private val MaelShapes = Shapes(
    extraSmall = RoundedCornerShape(MaelRadius.radiusXs),
    small = RoundedCornerShape(MaelRadius.radiusSm),
    medium = RoundedCornerShape(MaelRadius.radiusMd),
    large = RoundedCornerShape(MaelRadius.radiusLg),
    extraLarge = RoundedCornerShape(MaelRadius.radiusLg),
)

private val LocalMaelColors = staticCompositionLocalOf { LightColors }
private val LocalMaelTypography = staticCompositionLocalOf { MaelTypography() }

/**
 * The Mael theme: token colours for light or dark (no dynamic colour), token type and shapes.
 */
@Composable
fun MaelTheme(darkTheme: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val colors = if (darkTheme) DarkColors else LightColors
    val type = MaelTypography()
    CompositionLocalProvider(LocalMaelColors provides colors, LocalMaelTypography provides type) {
        MaterialTheme(
            colorScheme = colors.toScheme(),
            typography = type.toMaterial(),
            shapes = MaelShapes,
            content = content,
        )
    }
}

/** Accessors for the current theme's tokens. */
object MaelTheme {
    val colors: MaelColors
        @Composable get() = LocalMaelColors.current
    val type: MaelTypography
        @Composable get() = LocalMaelTypography.current
}
