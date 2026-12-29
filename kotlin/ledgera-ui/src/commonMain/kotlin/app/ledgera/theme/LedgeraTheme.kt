package app.ledgera.theme

import androidx.compose.material3.ProvideTextStyle
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider

/** Applies the palette of [appearance]; color codes live in [LedgeraThemes]. */
@Composable
fun LedgeraTheme(
    appearance: AppearanceSettings = AppearanceSettings(),
    phone: Boolean = false,
    content: @Composable () -> Unit,
) {
    val dark = appearance.mode.resolveDark(isSystemInDarkTheme())
    val palette = appearance.theme.palette(dark = dark, trueBlack = appearance.trueBlack)
    CompositionLocalProvider(LocalLedgeraColors provides palette.ledgera, LocalPhoneLayout provides phone) {
        MaterialTheme(
            colorScheme = palette.material,
            typography = if (phone) LedgeraPhoneTypography else LedgeraTypography,
            shapes = LedgeraShapes,
        ) {
            // Text without a style of its own is body text; on a phone it must not outgrow the row titles.
            // One call for both: with two, turning the phone would drop the whole app, forms included.
            ProvideTextStyle(if (phone) LedgeraPhoneTypography.bodyMedium else LocalTextStyle.current, content)
        }
    }
}
