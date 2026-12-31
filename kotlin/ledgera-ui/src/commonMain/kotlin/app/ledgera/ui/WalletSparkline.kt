package app.ledgera.ui

import androidx.compose.foundation.clickable
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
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
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionAmount
import app.ledgera.model.Money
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

/**
 * Mini balance chart for a wallet row, colored by its trend over the window: income color when the
 * balance grew, expense color when it fell, muted when it ended where it started. On dark surfaces
 * the trend colors follow the same saturation rule as amounts and charts. Without a usable [series]
 * it keeps the same footprint empty, so the amounts next to it stay aligned.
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
    val incomeColor = vividIncome(Ledgera.colors.income, darkSurface)
    val expenseColor = vividExpense(Ledgera.colors.expense, Ledgera.colors.income, darkSurface)
    val lineColor = when (trend) {
        SparklineTrend.Up -> incomeColor
        SparklineTrend.Down -> expenseColor
        SparklineTrend.Flat -> Ledgera.colors.muted
    }
    // A flat series is a plain thin line: no glow to suggest movement that is not there.
    val glow = trend != SparklineTrend.Flat
    val zeroColor = MaterialTheme.colorScheme.outlineVariant
    val glowAlpha = if (darkSurface) SparklineGlowAlphaDark else SparklineGlowAlphaLight
    val hints = LocalTouchHints.current
    val tooltip = rememberTooltipState()
    val scope = rememberCoroutineScope()
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
        tooltip = { PlainTooltip { Text(label) } },
        state = tooltip,
        modifier = modifier,
    ) {
        val tap = if (hints == null) Modifier else Modifier.clickable(interactionSource = null, indication = null) {
            hints.openedSparkline()
            scope.launch { tooltip.show() }
        }
        Canvas(tap.then(footprint).semantics { contentDescription = label }) {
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

internal enum class SparklineTrend { Up, Down, Flat }

/** Direction of the balance over the window, read from the engine's exact `last - first` change. */
internal fun WalletBalanceSeries.trend(): SparklineTrend {
    val change = change ?: return SparklineTrend.Flat
    return when {
        change.isPositive -> SparklineTrend.Up
        change.isNegative -> SparklineTrend.Down
        else -> SparklineTrend.Flat
    }
}

/** `+1 234.50 KZT` style label: the change with an explicit sign and region digits. */
internal fun WalletBalanceSeries.signedChangeLabel(): String {
    val change = change ?: Money.zero(currency)
    val sign = if (change.isPositive) "+" else ""
    return "$sign${change.regionAmount()} ${change.currency}"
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
