package app.ledgera.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import kotlin.math.max
import kotlin.math.min
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertSame
import kotlin.test.assertTrue

class LedgeraThemesTest {
    @Test
    fun registryHasStableUniqueIdsAndDefaultFirst() {
        val ids = LedgeraThemes.all.map { it.id }
        assertEquals(listOf("ledgera", "ocean", "graphite", "lavender", "amber"), ids)
        assertEquals(ids.size, ids.toSet().size)
        assertSame(LedgeraThemes.Ledgera, LedgeraThemes.default)
    }

    @Test
    fun lookupIsTolerantAndFallsBackToDefault() {
        assertSame(LedgeraThemes.Ocean, LedgeraThemes.byId(" OCEAN "))
        assertSame(LedgeraThemes.default, LedgeraThemes.byId("unknown"))
        assertSame(LedgeraThemes.default, LedgeraThemes.byId(null))
    }

    @Test
    fun paletteFollowsModeAndTrueBlackOnlyTouchesDark() {
        val theme = LedgeraThemes.Lavender
        assertSame(theme.light, theme.palette(dark = false, trueBlack = true))
        assertSame(theme.dark, theme.palette(dark = true, trueBlack = false))
        val black = theme.palette(dark = true, trueBlack = true).material
        assertEquals(Color.Black, black.background)
        assertEquals(Color.Black, black.surface)
        assertEquals(theme.dark.material.primary, black.primary)
    }

    @Test
    fun trueBlackIsOnlyAvailableOutsideLightMode() {
        assertTrue(AppearanceSettings(mode = ThemeMode.DARK).trueBlackAvailable)
        assertTrue(AppearanceSettings(mode = ThemeMode.SYSTEM).trueBlackAvailable)
        assertEquals(false, AppearanceSettings(mode = ThemeMode.LIGHT).trueBlackAvailable)
    }

    @Test
    fun everyPaletteMeetsWcagAaForKeyPairs() {
        val failures = mutableListOf<String>()
        LedgeraThemes.all.forEach { theme ->
            listOf(
                "light" to theme.light,
                "dark" to theme.dark,
                "dark+black" to theme.dark.withTrueBlack(),
            ).forEach { (mode, palette) ->
                val scheme = palette.material
                val card = scheme.surfaceContainerHighest
                mapOf(
                    "onPrimary/primary" to (scheme.onPrimary to scheme.primary),
                    "onSurface/surface" to (scheme.onSurface to scheme.surface),
                    "onSurface/card" to (scheme.onSurface to card),
                    "income/card" to (palette.ledgera.income to card),
                    "expense/card" to (palette.ledgera.expense to card),
                    "muted/card" to (palette.ledgera.muted to card),
                    "warning/card" to (palette.ledgera.warning to card),
                    "onWarning/warningContainer" to
                        (palette.ledgera.onWarningContainer to palette.ledgera.warningContainer),
                ).plus(rowPairs(palette)).forEach { (pair, colors) ->
                    val ratio = contrast(colors.first, colors.second)
                    if (ratio < 4.5) failures += "${theme.id} $mode $pair = ${"%.2f".format(ratio)}"
                }
            }
        }
        assertTrue(failures.isEmpty(), "Contrast below WCAG AA 4.5:1: $failures")
    }

    private fun rowPairs(palette: ThemePalette): Map<String, Pair<Color, Color>> {
        val colors = palette.ledgera
        val texts = mapOf(
            "onSurface" to palette.material.onSurface,
            "primary" to palette.material.primary,
            "error" to palette.material.error,
            "income" to colors.income,
            "expense" to colors.expense,
            "warning" to colors.warning,
            "muted" to colors.muted,
        )
        return listOf("page" to colors.page, "row" to colors.row, "marked row" to colors.rowMarked).flatMap { (name, row) ->
            texts.map { (text, color) -> "$text/$name" to (color to row) }
        }.toMap()
    }

    /** They used to differ by 1.03 to 1: rows ran together with the card. */
    @Test
    fun rowsStandOutFromTheirCard() {
        LedgeraThemes.all.forEach { theme ->
            assertTrue(contrast(theme.light.ledgera.row, theme.light.material.surfaceContainerHighest) >= 1.1, "${theme.id} light")
            listOf(theme.dark, theme.dark.withTrueBlack()).forEach { palette ->
                val card = palette.material.surfaceContainerHighest
                assertTrue(contrast(palette.ledgera.row, card) >= 1.25, "${theme.id} dark row")
                assertTrue(contrast(card, palette.material.background) >= 1.2, "${theme.id} dark card")
            }
        }
    }

    /** Light pages used to differ from their cards by 1.03 to 1. */
    @Test
    fun cardsStandOutFromTheLightPage() {
        LedgeraThemes.all.forEach { theme ->
            assertTrue(contrast(theme.light.ledgera.page, theme.light.material.surfaceContainerHighest) >= 1.15, theme.id)
        }
    }

    /** WCAG asks 3 to 1 for the border that shows where to press. */
    @Test
    fun outlinedButtonsAreSeenWhereverTheyLie() {
        LedgeraThemes.all.forEach { theme ->
            listOf(theme.light, theme.dark, theme.dark.withTrueBlack()).forEach { palette ->
                val scheme = palette.material
                listOf(palette.ledgera.page, palette.ledgera.row, scheme.surface, scheme.surfaceContainerHigh, scheme.surfaceContainerHighest)
                    .forEach { assertTrue(contrast(scheme.outline, it) >= 3.0, "${theme.id} outline") }
            }
        }
    }

    @Test
    fun amberWarningsDifferFromItsAccent() {
        val amber = LedgeraThemes.Amber
        assertTrue(amber.light.ledgera.warning != LedgeraThemes.Ledgera.light.ledgera.warning)
        assertTrue(amber.dark.ledgera.warning != LedgeraThemes.Ledgera.dark.ledgera.warning)
    }

    @Test
    fun incomeAndExpenseAreThemeIndependent() {
        val light = LedgeraThemes.all.map { it.light.ledgera.income to it.light.ledgera.expense }.toSet()
        val dark = LedgeraThemes.all.map { it.dark.ledgera.income to it.dark.ledgera.expense }.toSet()
        assertEquals(1, light.size, "income/expense must not vary across light themes")
        assertEquals(1, dark.size, "income/expense must not vary across dark themes")
    }

    @Test
    fun incomeIsGreenAndExpenseIsRedInEveryPalette() {
        LedgeraThemes.all.forEach { theme ->
            listOf(theme.light, theme.dark).forEach { palette ->
                val income = palette.ledgera.income
                val expense = palette.ledgera.expense
                assertTrue(income.green > income.red && income.green > income.blue, "${theme.id} income is not green")
                assertTrue(expense.red > expense.green && expense.red > expense.blue, "${theme.id} expense is not red")
            }
        }
    }

    private fun contrast(a: Color, b: Color): Double {
        val la = a.luminance().toDouble()
        val lb = b.luminance().toDouble()
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }
}
