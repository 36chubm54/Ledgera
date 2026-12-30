package app.ledgera.ui

import app.ledgera.theme.LocalPhoneLayout
import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import app.ledgera.localization.regionAmount
import app.ledgera.model.Money
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.validation.DateValidation
import kotlin.math.abs
import kotlin.math.roundToInt

/** Height of a chart card, the same on the dashboard and in analytics. Large text needs a taller one. */
@Composable
internal fun chartCardHeight(): Dp = 360.dp * maxOf(1f, LocalDensity.current.fontScale)

/** On a phone the words over a chart take as much as they need, and the chart keeps this. */
private val PhoneChartHeight = 220.dp

/** The capital at the end of a month, "2026-05". */
internal class CapitalPoint(val month: String, val balance: Money)

/** Capital by month, as the dashboard and the analytics show it. [notice] stands under the caption. */
@Composable
internal fun CapitalCard(
    points: List<CapitalPoint>,
    caption: String?,
    notice: @Composable ColumnScope.() -> Unit = {},
) {
    var pointed by remember(points.map { it.month to it.balance }) { mutableStateOf<Int?>(null) }
    val phone = LocalPhoneLayout.current
    SectionCard("Capital dynamics", if (phone || points.isEmpty()) Modifier else Modifier.height(chartCardHeight()), contentSpacing = LedgeraSpacing.xs) {
        caption?.let { Caption(it) }
        notice()
        if (points.isEmpty()) return@SectionCard EmptyState("No capital data")
        CapitalChart(points, pointed, { pointed = it }, Modifier.fillMaxWidth().then(if (phone) Modifier.height(PhoneChartHeight) else Modifier.weight(1f)))
        Box(Modifier.fillMaxWidth().heightIn(min = 24.dp), contentAlignment = Alignment.CenterStart) {
            val point = pointed?.let(points::getOrNull)
            if (point != null) {
                Text(
                    "${DateValidation.formatYearMonthForDisplay(point.month)}: ${point.balance.regionAmount()}",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                )
            } else if (LocalTouchHints.current != null) {
                Caption("Tap the chart to see the amount")
            }
        }
    }
}

private val ChartInset = 28.dp

@Composable
private fun CapitalChart(points: List<CapitalPoint>, pointed: Int?, onPoint: (Int?) -> Unit, modifier: Modifier) {
    val values = points.map { it.balance.toDouble() }
    val dataMin = values.min()
    val dataMax = values.max()
    val padding = maxOf((dataMax - dataMin) * .12, abs(dataMin) * .02, abs(dataMax) * .02, 1.0)
    val chartMin = dataMin - padding
    val chartSpan = (dataMax + padding - chartMin).coerceAtLeast(1.0)
    val axisColor = MaterialTheme.colorScheme.outlineVariant
    val lineColor = MaterialTheme.colorScheme.primary
    val surfaceColor = MaterialTheme.colorScheme.surface
    val textScale = maxOf(1f, LocalDensity.current.fontScale)
    val pointerInset = with(LocalDensity.current) { ChartInset.toPx() }
    BoxWithConstraints(modifier) {
        val contentWidth = maxOf(maxWidth, (points.size * 96).dp * textScale)
        val chartHeight = maxHeight
        Column(Modifier.fillMaxWidth().horizontalScroll(rememberChartScrollState())) {
            Box(Modifier.width(contentWidth).height(chartHeight)) {
                Canvas(
                    Modifier.fillMaxSize().chartPointer(points) { at, width, _ ->
                        onPoint(at?.let { capitalPointAt(it.x, width.toFloat(), pointerInset, points.size) })
                    },
                ) {
                    val inset = ChartInset.toPx()
                    val usableWidth = (size.width - inset * 2f).coerceAtLeast(1f)
                    val baseline = size.height - 24.dp.toPx() * textScale
                    val top = 10.dp.toPx()
                    val coords = values.mapIndexed { index, value ->
                        val x = if (values.size == 1) size.width / 2f else inset + index.toFloat() / values.lastIndex * usableWidth
                        Offset(x, baseline - (baseline - top) * ((value - chartMin) / chartSpan).toFloat())
                    }
                    // Quiet ruled grid, like the lines of a ledger page: the baseline and three rules above it.
                    for (step in 0..3) {
                        val y = baseline - (baseline - top) * step / 3f
                        drawLine(axisColor, Offset(inset, y), Offset(size.width - inset, y), 1f)
                    }
                    val path = Path().apply {
                        coords.forEachIndexed { index, point -> if (index == 0) moveTo(point.x, point.y) else lineTo(point.x, point.y) }
                    }
                    drawPath(path, lineColor, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                    // Only the current month and the pointed month get a point.
                    setOfNotNull(coords.lastIndex, pointed?.takeIf { it in coords.indices }).forEach { index ->
                        drawCircle(surfaceColor, 5.dp.toPx(), coords[index])
                        drawCircle(lineColor, 3.dp.toPx(), coords[index])
                    }
                }
                MonthLabels(points.map { DateValidation.formatYearMonthForDisplay(it.month) }, Modifier.align(Alignment.BottomStart))
            }
        }
    }
}

/** The month whose point is nearest to [x]. */
internal fun capitalPointAt(x: Float, width: Float, inset: Float, count: Int): Int {
    val usableWidth = (width - inset * 2f).coerceAtLeast(1f)
    return ((x - inset) / usableWidth * (count - 1)).roundToInt().coerceIn(0, count - 1)
}

/** Each month under its point. */
@Composable
private fun MonthLabels(labels: List<String>, modifier: Modifier) {
    Layout(
        content = {
            labels.forEach { Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        },
        modifier = modifier.height(20.dp * maxOf(1f, LocalDensity.current.fontScale)).fillMaxWidth(),
    ) { measurables, constraints ->
        val placeables = measurables.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val width = constraints.maxWidth
        val inset = ChartInset.roundToPx()
        val usableWidth = (width - inset * 2).coerceAtLeast(1)
        layout(width, placeables.maxOfOrNull { it.height } ?: 0) {
            placeables.forEachIndexed { index, placeable ->
                val target = if (labels.size == 1) width / 2 else inset + (index.toFloat() / labels.lastIndex * usableWidth).toInt()
                placeable.place((target - placeable.width / 2).coerceIn(0, (width - placeable.width).coerceAtLeast(0)), 0)
            }
        }
    }
}
