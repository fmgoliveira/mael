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
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import android.provider.Settings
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
    /** The floating main panel: slightly see-through so the canvas glow shows. */
    val bgPanel: Color,
    /** Corner glows of the canvas gradient (top left, bottom right). */
    val glowA: Color,
    val glowB: Color,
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
    /** Neutral fills derived from `ink` like the web's `--hover-fill` (6%) and `--active-fill` (10%). */
    val hoverFill: Color get() = ink.copy(alpha = 0.06f)
    val activeFill: Color get() = ink.copy(alpha = 0.10f)

    /** Soft cards (settings cards, message cards): `ink` at 3.5%. */
    val softFill: Color get() = ink.copy(alpha = 0.035f)

    /** `shadow-sm`, `shadow-pop`, `shadow-window` of this theme. */
    val shadowSm: List<MaelShadowLayer> get() = if (isDark) MaelShadowLayersDark.shadowSm else MaelShadowLayersLight.shadowSm
    val shadowPop: List<MaelShadowLayer> get() = if (isDark) MaelShadowLayersDark.shadowPop else MaelShadowLayersLight.shadowPop
    val shadowWindow: List<MaelShadowLayer> get() = if (isDark) MaelShadowLayersDark.shadowWindow else MaelShadowLayersLight.shadowWindow

    /** Colour of an account by its position (0-based), wrapping after twelve. */
    fun account(index: Int): Color = accounts[Math.floorMod(index, accounts.size)]
}

private val LightColors = with(MaelColorsLight) {
    MaelColors(
        isDark = false, bg = bg, bgSidebar = bgSidebar, bgCanvas = bgCanvas, bgPanel = bgPanel,
        glowA = glowA, glowB = glowB, bgRaised = bgRaised,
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
        isDark = true, bg = bg, bgSidebar = bgSidebar, bgCanvas = bgCanvas, bgPanel = bgPanel,
        glowA = glowA, glowB = glowB, bgRaised = bgRaised,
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

/** Bricolage Grotesque for `display`, `title` and page titles (the web's `--font-display`). */
val DisplayFamily = FontFamily(
    Font(R.font.bricolage_grotesque, FontWeight.Normal),
    Font(R.font.bricolage_grotesque, FontWeight.SemiBold, variationSettings = FontVariation.Settings(FontVariation.weight(600))),
    Font(R.font.bricolage_grotesque, FontWeight.Bold, variationSettings = FontVariation.Settings(FontVariation.weight(700))),
)

/** UI text (the web's `--font-sans`): Inter variable, OFL 1.1 (licence in assets/licenses). */
val SansFamily = FontFamily(
    Font(R.font.inter, FontWeight.Normal, variationSettings = FontVariation.Settings(FontVariation.weight(400))),
    Font(R.font.inter, FontWeight.Medium, variationSettings = FontVariation.Settings(FontVariation.weight(500))),
    Font(R.font.inter, FontWeight.SemiBold, variationSettings = FontVariation.Settings(FontVariation.weight(600))),
    Font(R.font.inter, FontWeight.Bold, variationSettings = FontVariation.Settings(FontVariation.weight(700))),
)

/** Mael type styles with the theme's font families applied. */
@Immutable
data class MaelTypography(
    val display: TextStyle = MaelType.display.copy(fontFamily = DisplayFamily),
    val title: TextStyle = MaelType.title.copy(fontFamily = DisplayFamily),
    val heading: TextStyle = MaelType.heading.copy(fontFamily = SansFamily),
    val body: TextStyle = MaelType.body.copy(fontFamily = SansFamily),
    val bodyStrong: TextStyle = MaelType.bodyStrong.copy(fontFamily = SansFamily),
    val reading: TextStyle = MaelType.reading.copy(fontFamily = SansFamily),
    val label: TextStyle = MaelType.label.copy(fontFamily = SansFamily),
    val caption: TextStyle = MaelType.caption.copy(fontFamily = SansFamily),
    /** Settings and page titles (web `.s-title`: display family, 24/32, 650, -0.02em). */
    val pageTitle: TextStyle = MaelType.display.copy(fontFamily = DisplayFamily, fontSize = 24.sp, lineHeight = 32.sp),
    /** Small uppercase section label (web `.s-label`: 12/16, 600, 0.06em). */
    val sectionLabel: TextStyle = MaelType.caption.copy(fontFamily = SansFamily, fontWeight = FontWeight(600), letterSpacing = 0.06.em),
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

/** Theme choice of this device (web: Settings › Appearance › Theme). */
enum class ThemeMode { System, Light, Dark }

private val LocalMaelColors = staticCompositionLocalOf { LightColors }
private val LocalReducedMotion = staticCompositionLocalOf { false }
private val LocalMaelTypography = staticCompositionLocalOf { MaelTypography() }

/**
 * The Mael theme: token colours for light or dark (no dynamic colour), token type and shapes.
 */
@Composable
fun MaelTheme(darkTheme: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val colors = if (darkTheme) DarkColors else LightColors
    val type = MaelTypography()
    val context = LocalContext.current
    // Android's "Remove animations" (animator scale 0) is the platform's reduced-motion setting.
    val reduced = remember(context) {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    CompositionLocalProvider(
        LocalMaelColors provides colors,
        LocalMaelTypography provides type,
        LocalReducedMotion provides reduced,
    ) {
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

    /** True when the person turned animations off: replace movement with a short fade. */
    val reducedMotion: Boolean
        @Composable get() = LocalReducedMotion.current
}

/** Whether the app is dark for [mode], given the system setting. */
@Composable
fun ThemeMode.isDark(): Boolean = when (this) {
    ThemeMode.System -> isSystemInDarkTheme()
    ThemeMode.Light -> false
    ThemeMode.Dark -> true
}
