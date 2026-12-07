package app.ledgera.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider

/** Applies the palette of [appearance]; color codes live in [LedgeraThemes]. */
@Composable
fun LedgeraTheme(appearance: AppearanceSettings = AppearanceSettings(), content: @Composable () -> Unit) {
    val dark = appearance.mode.resolveDark(isSystemInDarkTheme())
    val palette = appearance.theme.palette(dark = dark, trueBlack = appearance.trueBlack)
    CompositionLocalProvider(LocalLedgeraColors provides palette.ledgera) {
        MaterialTheme(
            colorScheme = palette.material,
            typography = LedgeraTypography,
            shapes = LedgeraShapes,
            content = content,
        )
    }
}
