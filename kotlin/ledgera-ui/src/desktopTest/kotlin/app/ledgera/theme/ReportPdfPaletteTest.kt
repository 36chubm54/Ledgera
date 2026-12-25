package app.ledgera.theme

import androidx.compose.ui.graphics.Color
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class ReportPdfPaletteTest {
    private val hex = Regex("#[0-9A-F]{6}")

    @Test
    fun everyThemeGivesValidHexColors() {
        LedgeraThemes.all.forEach { theme ->
            val palette = theme.reportPdfPalette()
            listOf(
                palette.primary, palette.onPrimary, palette.primaryContainer, palette.onPrimaryContainer,
                palette.surface, palette.surfaceVariant, palette.onSurface, palette.onSurfaceVariant,
                palette.outline, palette.outlineVariant, palette.income, palette.expense,
            ).forEach { color -> assertTrue(hex.matches(color), "${theme.id}: $color") }
        }
    }

    @Test
    fun paletteAlwaysComesFromTheLightHalf() {
        val theme = LedgeraThemes.Lavender
        val palette = theme.reportPdfPalette()
        assertEquals(theme.light.material.primary.toHex(), palette.primary)
        assertEquals(theme.light.material.surfaceContainerLow.toHex(), palette.surface)
        assertEquals(theme.light.ledgera.expense.toHex(), palette.expense)
    }

    @Test
    fun defaultThemeMatchesTheEngineFallbackPalette() {
        // Keep in step with ReportPdfTheme::default in rust storage/src/reporting.rs.
        val palette = LedgeraThemes.default.reportPdfPalette()
        assertEquals("#285C52", palette.primary)
        assertEquals("#D3ECE5", palette.primaryContainer)
        assertEquals("#FBF7F0", palette.surface)
        assertEquals("#2E7D4F", palette.income)
        assertEquals("#B3261E", palette.expense)
    }

    @Test
    fun hexDropsAlphaAndPadsZeros() {
        assertEquals("#00000A", Color(0x8000000A).toHex())
    }
}
