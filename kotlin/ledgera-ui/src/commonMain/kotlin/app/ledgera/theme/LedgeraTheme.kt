package app.ledgera.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.Color

private val LightColors = lightColorScheme(
    primary = Color(0xFF285C52),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD3ECE5),
    onPrimaryContainer = Color(0xFF002019),
    secondary = Color(0xFF4F6360),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD5E6E1),
    onSecondaryContainer = Color(0xFF0C1F1C),
    tertiary = Color(0xFF9C6A2F),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFFFDDB5),
    onTertiaryContainer = Color(0xFF321A00),
    background = Color(0xFFF6F1E8),
    onBackground = Color(0xFF1D1B19),
    surface = Color(0xFFFFFBF4),
    onSurface = Color(0xFF1D1B19),
    surfaceVariant = Color(0xFFE9E3D8),
    onSurfaceVariant = Color(0xFF4B4841),
    surfaceTint = Color(0xFF285C52),
    surfaceBright = Color(0xFFFFFBF4),
    surfaceDim = Color(0xFFE8E2D8),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFFBF7F0),
    surfaceContainer = Color(0xFFFFFBF4),
    surfaceContainerHigh = Color(0xFFFFFCF7),
    surfaceContainerHighest = Color(0xFFFFFFFF),
    outline = Color(0xFF7B776F),
    outlineVariant = Color(0xFFD5CFC4),
    error = Color(0xFFB3261E),
    onError = Color.White,
    errorContainer = Color(0xFFFFDAD6),
    onErrorContainer = Color(0xFF410002),
    inverseSurface = Color(0xFF32302D),
    inverseOnSurface = Color(0xFFF5F0E8),
)

private val DarkColors = darkColorScheme(
    primary = Color(0xFF8DD8C8),
    onPrimary = Color(0xFF00382F),
    primaryContainer = Color(0xFF2D4A44),
    onPrimaryContainer = Color(0xFFCDEEE6),
    secondary = Color(0xFFB4CCC6),
    onSecondary = Color(0xFF1F3531),
    secondaryContainer = Color(0xFF354B47),
    onSecondaryContainer = Color(0xFFD0E8E2),
    tertiary = Color(0xFFE8B776),
    onTertiary = Color(0xFF4F2B00),
    tertiaryContainer = Color(0xFF704A15),
    onTertiaryContainer = Color(0xFFFFDDB5),
    background = Color(0xFF171A18),
    onBackground = Color(0xFFE6E2DB),
    surface = Color(0xFF1C211E),
    onSurface = Color(0xFFE6E2DB),
    surfaceVariant = Color(0xFF39403C),
    onSurfaceVariant = Color(0xFFC3CAC4),
    surfaceTint = Color(0xFF8DD8C8),
    surfaceBright = Color(0xFF353B37),
    surfaceDim = Color(0xFF151816),
    surfaceContainerLowest = Color(0xFF121513),
    surfaceContainerLow = Color(0xFF1A1F1C),
    surfaceContainer = Color(0xFF1F2421),
    surfaceContainerHigh = Color(0xFF232925),
    surfaceContainerHighest = Color(0xFF262C28),
    outline = Color(0xFF8B938D),
    outlineVariant = Color(0xFF414844),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF4A2522),
    onErrorContainer = Color(0xFFFFDAD6),
    inverseSurface = Color(0xFFE6E2DB),
    inverseOnSurface = Color(0xFF30312D),
)

/**
 * True-black surfaces for OLED screens: background and pages are pure black so unlit pixels stay
 * off, while cards are lifted slightly and outlined so they remain distinguishable.
 */
private val OledColors = DarkColors.copy(
    background = Color.Black,
    surface = Color.Black,
    surfaceDim = Color.Black,
    surfaceBright = Color(0xFF262B28),
    surfaceVariant = Color(0xFF2A302C),
    surfaceContainerLowest = Color.Black,
    surfaceContainerLow = Color(0xFF080A09),
    surfaceContainer = Color(0xFF0C0F0D),
    surfaceContainerHigh = Color(0xFF111412),
    surfaceContainerHighest = Color(0xFF0F1211),
    outlineVariant = Color(0xFF333A36),
    inverseOnSurface = Color.Black,
)

@Composable
fun LedgeraTheme(mode: ThemeMode = ThemeMode.SYSTEM, content: @Composable () -> Unit) {
    val dark = mode.resolveDark(isSystemInDarkTheme())
    CompositionLocalProvider(LocalLedgeraColors provides if (dark) DarkLedgeraColors else LightLedgeraColors) {
        MaterialTheme(
            colorScheme = when {
                mode == ThemeMode.OLED -> OledColors
                dark -> DarkColors
                else -> LightColors
            },
            typography = LedgeraTypography,
            shapes = LedgeraShapes,
            content = content,
        )
    }
}
