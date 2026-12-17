package app.ledgera.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import app.ledgera.theme.Ledgera

/**
 * Dark themes keep trend colors pastel for text; amounts, report totals and charts boost their
 * saturation by this factor, like the wallet sparklines.
 */
private const val DarkTrendSaturation = 1.6f

/**
 * The sparkline trend rule for income: on a dark surface the pastel income color is saturated by
 * [DarkTrendSaturation]; on a light surface it is used as is. The base color is theme-independent,
 * so every theme gets the same result in a given mode.
 */
internal fun vividIncome(income: Color, darkSurface: Boolean): Color =
    if (darkSurface) income.saturated(DarkTrendSaturation) else income

/**
 * The sparkline trend rule for expense: on a dark surface the pastel expense color is saturated
 * and no lighter than the saturated income color, so it reads as red instead of pink. On a light
 * surface it is used as is.
 */
internal fun vividExpense(expense: Color, income: Color, darkSurface: Boolean): Color {
    if (!darkSurface) return expense
    val vividIncomeColor = vividIncome(income, darkSurface = true)
    return expense.saturated(DarkTrendSaturation, maxLightness = vividIncomeColor.hslLightness())
}

/** Income color for amounts and charts, with the sparkline rule applied for the current surface. */
@Composable
internal fun ledgerIncomeColor(): Color = vividIncome(Ledgera.colors.income, isDarkSurface())

/** Expense color for amounts and charts, with the sparkline rule applied for the current surface. */
@Composable
internal fun ledgerExpenseColor(): Color =
    vividExpense(Ledgera.colors.expense, Ledgera.colors.income, isDarkSurface())

@Composable
private fun isDarkSurface(): Boolean = MaterialTheme.colorScheme.surface.luminance() < 0.5f

/**
 * The same hue with HSL saturation multiplied by [factor] (capped at full saturation) and lightness
 * kept, or lowered to [maxLightness] when it is above it, so a pastel tone gets more vivid.
 */
internal fun Color.saturated(factor: Float, maxLightness: Float = 1f): Color {
    val max = maxOf(red, green, blue)
    val min = minOf(red, green, blue)
    val lightness = hslLightness()
    val delta = max - min
    if (delta == 0f) return this
    val saturation = delta / (1f - kotlin.math.abs(2f * lightness - 1f))
    val hue = when (max) {
        red -> 60f * (((green - blue) / delta).mod(6f))
        green -> 60f * ((blue - red) / delta + 2f)
        else -> 60f * ((red - green) / delta + 4f)
    }
    return Color.hsl(hue, (saturation * factor).coerceIn(0f, 1f), lightness.coerceIn(0f, maxLightness), alpha)
}

/** HSL lightness of this color, `(max + min) / 2` of its channels. */
internal fun Color.hslLightness(): Float = (maxOf(red, green, blue) + minOf(red, green, blue)) / 2f
