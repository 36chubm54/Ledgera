package app.ledgera.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipAnchorPosition
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionNumber
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.theme.Ledgera

private val SparklineWidth = 72.dp
private val SparklineHeight = 28.dp
private val SparklineStroke = 1.5.dp

/**
 * Opacity of the glow under the line at its highest point; it fades to transparent at the bottom.
 * Dark surfaces get a stronger tint so deep wallet colors do not sink into the card.
 */
private const val SparklineGlowAlphaLight = 0.35f
private const val SparklineGlowAlphaDark = 0.45f

/** Dark themes keep trend colors pastel for text; the sparkline boosts their saturation by this factor. */
private const val DarkTrendSaturation = 1.6f

/**
 * Mini balance chart for a wallet row, colored by its trend over the window: income color when the
 * balance grew, expense color when it fell, muted when it ended where it started. Without a usable
 * [series] it keeps the same footprint empty, so the amounts next to it stay aligned.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun WalletSparkline(
    series: WalletBalanceSeries?,
    modifier: Modifier = Modifier,
) {
    val footprint = Modifier.size(SparklineWidth, SparklineHeight)
    if (series == null || series.balances.size < 2) {
        Spacer(modifier.then(footprint))
        return
    }
    val localization = LocalAppLocalization.current
    val label = localization.text("Change over 30 days: ${series.signedChangeLabel()}")
    val trend = series.trend()
    val darkSurface = MaterialTheme.colorScheme.surface.luminance() < 0.5f
    val trendColor = when (trend) {
        SparklineTrend.Up -> Ledgera.colors.income
        SparklineTrend.Down -> Ledgera.colors.expense
        SparklineTrend.Flat -> Ledgera.colors.muted
    }
    val lineColor = if (darkSurface) {
        darkTrendColor(trend, Ledgera.colors.income, Ledgera.colors.expense, Ledgera.colors.muted)
    } else {
        trendColor
    }
    // A flat series is a plain thin line: no glow to suggest movement that is not there.
    val glow = trend != SparklineTrend.Flat
    val zeroColor = MaterialTheme.colorScheme.outlineVariant
    val glowAlpha = if (darkSurface) SparklineGlowAlphaDark else SparklineGlowAlphaLight
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
        tooltip = { PlainTooltip { Text(label) } },
        state = rememberTooltipState(),
        modifier = modifier,
    ) {
        Canvas(footprint.semantics { contentDescription = label }) {
            val strokePx = SparklineStroke.toPx()
            val geometry = sparklineGeometry(series.balances, size.width, size.height, strokePx / 2f)
            val path = Path().apply {
                geometry.points.forEachIndexed { index, point ->
                    if (index == 0) moveTo(point.x, point.y) else lineTo(point.x, point.y)
                }
            }
            val first = geometry.points.first()
            val last = geometry.points.last()
            val area = Path().apply {
                moveTo(first.x, size.height)
                geometry.points.forEach { point -> lineTo(point.x, point.y) }
                lineTo(last.x, size.height)
                close()
            }
            if (glow) drawPath(
                area,
                Brush.verticalGradient(
                    colors = listOf(lineColor.copy(alpha = glowAlpha), lineColor.copy(alpha = 0f)),
                    startY = geometry.points.minOf { it.y },
                    endY = size.height,
                ),
            )
            geometry.zeroY?.let { y ->
                drawLine(zeroColor, Offset(0f, y), Offset(size.width, y), strokeWidth = 1f)
            }
            drawPath(path, lineColor, style = Stroke(strokePx, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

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

/**
 * Trend color on a dark surface: income and expense saturated by [DarkTrendSaturation], and the
 * expense color no lighter than the saturated income color. Dark themes make expense so light that
 * it reads as pink even at full saturation; at the income color's lightness red and green match.
 */
internal fun darkTrendColor(trend: SparklineTrend, income: Color, expense: Color, muted: Color): Color {
    val vividIncome = income.saturated(DarkTrendSaturation)
    return when (trend) {
        SparklineTrend.Up -> vividIncome
        SparklineTrend.Down -> expense.saturated(DarkTrendSaturation, maxLightness = vividIncome.hslLightness())
        SparklineTrend.Flat -> muted
    }
}

/** HSL lightness of this color, `(max + min) / 2` of its channels. */
internal fun Color.hslLightness(): Float = (maxOf(red, green, blue) + minOf(red, green, blue)) / 2f

internal enum class SparklineTrend { Up, Down, Flat }

/** Direction of the balance over the window, read from the engine's exact `last - first` change. */
internal fun WalletBalanceSeries.trend(): SparklineTrend {
    val trimmed = change.trim()
    val value = trimmed.toDoubleOrNull() ?: 0.0
    return when {
        value == 0.0 -> SparklineTrend.Flat
        trimmed.startsWith("-") -> SparklineTrend.Down
        else -> SparklineTrend.Up
    }
}

/** `+1 234.50 KZT` style label: engine-formatted change with an explicit sign and region digits. */
internal fun WalletBalanceSeries.signedChangeLabel(): String {
    val trimmed = change.trim()
    val positive = trimmed.isNotEmpty() && !trimmed.startsWith("-") && (trimmed.toDoubleOrNull() ?: 0.0) != 0.0
    val signed = if (positive) "+$trimmed" else trimmed
    return "${signed.regionNumber()} $currency"
}

internal data class SparklineGeometry(val points: List<Offset>, val zeroY: Float?)

/**
 * Lays [values] out across [width] and min–max scales them into [height], keeping [inset] free at
 * the top and bottom for the stroke. A flat series sits in the middle. [SparklineGeometry.zeroY]
 * is set only when the series crosses zero, i.e. it has both negative and positive values.
 */
internal fun sparklineGeometry(values: List<Double>, width: Float, height: Float, inset: Float): SparklineGeometry {
    if (values.isEmpty()) return SparklineGeometry(emptyList(), null)
    val min = values.min()
    val max = values.max()
    val top = inset
    val usable = (height - 2 * inset).coerceAtLeast(0f)
    val span = max - min
    fun yOf(value: Double): Float = if (span == 0.0) {
        height / 2f
    } else {
        top + usable * ((max - value) / span).toFloat()
    }
    val step = if (values.size > 1) width / (values.size - 1) else 0f
    val points = values.mapIndexed { index, value -> Offset(step * index, yOf(value)) }
    val zeroY = if (min < 0.0 && max > 0.0) yOf(0.0) else null
    return SparklineGeometry(points, zeroY)
}
