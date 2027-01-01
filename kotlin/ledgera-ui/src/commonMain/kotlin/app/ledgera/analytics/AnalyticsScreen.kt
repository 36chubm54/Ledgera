package app.ledgera.analytics

import app.ledgera.ui.Caption
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.ui.platform.LocalDensity
import app.ledgera.ui.FieldPair
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.rememberChartScrollState
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.CapitalCard
import app.ledgera.ui.CapitalPoint
import app.ledgera.ui.chartPointer
import app.ledgera.ui.LocalTouchHints
import androidx.compose.ui.graphics.luminance
import app.ledgera.ui.MissingRatesNotice
import app.ledgera.ui.ratedAmount
import app.ledgera.model.AnalyticsSnapshot
import app.ledgera.ui.categoryPaletteColor
import app.ledgera.ui.ledgerExpenseColor
import app.ledgera.ui.ledgerIncomeColor
import app.ledgera.ui.LedgerRow
import app.ledgera.localization.regionAmount
import app.ledgera.localization.regionDecimal

import app.ledgera.localization.LText
import app.ledgera.localization.systemDisplayName
import app.ledgera.validation.DateValidation

import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.EmptyState
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.SectionCard
import app.ledgera.ui.parseHexColor
import app.ledgera.ui.LedgeraCard
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.TextButton
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.collectAsState
import androidx.compose.ui.Modifier
import androidx.compose.ui.Alignment
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.animation.core.animateFloatAsState
import app.ledgera.model.AnalyticsBreakdownRow
import app.ledgera.model.AnalyticsMonthlyRow
import app.ledgera.model.Money
import app.ledgera.model.OperationFilter
import app.ledgera.shortcuts.ShortcutInputKind
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.shortcutInput
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.ui.FigureText
import app.ledgera.ui.SHOW_OPERATIONS
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.launch
import app.ledgera.ui.LedgerDateField
import kotlin.math.max

@Composable
fun AnalyticsScreen(
    viewModel: AnalyticsViewModel,
    scrollState: ScrollState,
    onOpenRecords: (OperationFilter) -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.state.collectAsState()
    PageScaffold(modifier = modifier, loading = state.loading, error = state.error, scrollState = scrollState, menu = listOf(PageAction("Refresh", enabled = !state.loading, onClick = viewModel::generate)), toolbar = {
        TextButton(onClick = viewModel::generate, enabled = !state.loading) { LText("Refresh") }
    }) {
        SectionCard("Period") {
                FieldPair(
                    { half -> LedgerDateField(state.periodStart, { value -> viewModel.updatePeriodStart(value); viewModel.generate() }, "From", half, required = true) },
                    { half -> LedgerDateField(state.periodEnd, { value -> viewModel.updatePeriodEnd(value); viewModel.generate() }, "To", half, required = true) },
                )
                Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    FilterChip(state.breakdownMode == "category", { viewModel.updateBreakdownMode("category"); viewModel.generate() }, label = { LText("Category") })
                    FilterChip(state.breakdownMode == "tag", { viewModel.updateBreakdownMode("tag"); viewModel.generate() }, label = { LText("Tag") })
                }
        }
        state.snapshot?.let { snapshot ->
            SummaryCard(snapshot)
            CapitalCard(
                snapshot.capital.map { CapitalPoint(it.month, it.balanceBase) },
                caption = "Money in wallets by month, without assets",
                notice = { MissingRatesNotice(snapshot.capitalMissingRates) },
            )
            val breakdown = when {
                state.groupByCategory -> snapshot.groupedCategories
                state.breakdownMode == "tag" -> snapshot.tags
                else -> snapshot.categories
            }
            BreakdownSummaryCard(
                title = if (state.groupByCategory) "Grouped category breakdown"
                else if (state.breakdownMode == "tag") "Tag breakdown" else "Category breakdown",
                rows = breakdown,
                onOpenRecords = onOpenRecords,
            )
            MonthlyCard(snapshot.monthly, onOpenRecords)
            InfographicsSection(
                breakdown = snapshot.infographicCategories,
                daily = snapshot.infographicDaily.map {
                    CashflowBar(DateValidation.formatYmdToDmy(it.day), it.incomeBase, it.expensesBase, it.incomeFilter, it.expensesFilter, it.day.takeLast(2))
                },
                monthly = snapshot.infographicMonthly.map {
                    val month = DateValidation.formatYearMonthForDisplay(it.month)
                    CashflowBar(month, it.incomeBase, it.expensesBase, it.incomeFilter, it.expensesFilter, it.month.takeLast(2))
                },
                piePeriod = state.piePeriod,
                dailyMonth = state.dailyMonth,
                monthlyYear = state.monthlyYear,
                months = state.infographicMonths,
                years = state.infographicYears,
                onPiePeriodChange = viewModel::updatePiePeriod,
                onDailyMonthChange = viewModel::updateDailyMonth,
                onMonthlyYearChange = viewModel::updateMonthlyYear,
                onRefresh = viewModel::generate,
                onOpenRecords = onOpenRecords,
            )
            if (snapshot.capital.isEmpty() && snapshot.categories.isEmpty() && snapshot.monthly.isEmpty()) {
                SectionCard(null) { EmptyState("No analytics data for the selected period") }
            }
        }
    }
}

@Composable
private fun BreakdownSummaryCard(
    title: String,
    rows: List<AnalyticsBreakdownRow>,
    onOpenRecords: (OperationFilter) -> Unit,
) {
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            LText(title, style = MaterialTheme.typography.titleMedium)
            if (rows.isEmpty()) {
                LText("No breakdown data", color = Ledgera.colors.muted)
            } else {
                BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val columns = when {
                        maxWidth >= 640.dp -> 4
                        maxWidth >= 440.dp -> 3
                        else -> 2
                    }
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        rows.chunked(columns).forEach { rowGroup ->
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.lg)) {
                                rowGroup.forEach { row ->
                                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                        Text(row.label.systemDisplayName(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        FigureText(
                                            "${ratedAmount(row.amountBase, row.incomplete) { it.regionAmount() }} (${row.recordCount})",
                                            row.filter,
                                            onOpenRecords,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = Ledgera.colors.muted,
                                        )
                                    }
                                }
                                repeat(columns - rowGroup.size) { Spacer(Modifier.weight(1f)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

private val SummaryTwoColumnMinWidth = 520.dp

@Composable
internal fun SummaryCard(snapshot: AnalyticsSnapshot) {
    val summary = snapshot.summary
    val netWorth = ratedAmount(summary.netWorthBase, snapshot.capitalMissingRates.isNotEmpty()) { it.regionAmount() }
    val totals: @Composable () -> Unit = {
        LedgerRow("Money in wallets at the end of the period", netWorth)
        LedgerRow("Savings rate", "${summary.savingsRate.regionDecimal()}%")
        LedgerRow("Burn rate", summary.burnRate.regionAmount())
        LedgerRow("Average monthly income", summary.averageMonthlyIncome.regionAmount())
        LedgerRow("Average monthly expenses", summary.averageMonthlyExpenses.regionAmount())
        LedgerRow("Year income", summary.yearIncome.regionAmount())
        LedgerRow("Year expenses", summary.yearExpense.regionAmount())
    }
    val costs: @Composable () -> Unit = {
        LedgerRow("Day cost", summary.burnRate.regionAmount())
        LedgerRow("Hour cost", (summary.burnRate.toDouble() / 24.0).regionDecimal())
        LedgerRow("Minute cost", (summary.burnRate.toDouble() / 1440.0).regionDecimal())
    }
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            LText("Summary", style = MaterialTheme.typography.titleMedium)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                if (maxWidth >= SummaryTwoColumnMinWidth) {
                    // Two ledger columns: labels on the left, figures aligned to the right edge of each column.
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxl)) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) { totals() }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) { costs() }
                    }
                } else {
                    // In a narrow window the second column moves under the first instead of squeezing the labels.
                    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
                        totals()
                        costs()
                    }
                }
            }
            MissingRatesNotice(snapshot.missingRates)
        }
    }
}

private val MonthlyTableMinWidth = 520.dp

@Composable
private fun MonthlyCard(rows: List<AnalyticsMonthlyRow>, onOpenRecords: (OperationFilter) -> Unit) {
    if (LocalPhoneLayout.current) return PhoneMonthlyCard(rows, onOpenRecords)
    SectionCard("Monthly report", contentSpacing = LedgeraSpacing.xs) {
        // Below MonthlyTableMinWidth the table keeps that width and scrolls sideways, so headers never break mid-word.
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            Column(
                Modifier.horizontalScroll(rememberScrollState()).width(maxOf(maxWidth, MonthlyTableMinWidth)),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
            ) {
                Row(Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    val header = MaterialTheme.typography.labelLarge
                    LText("Month", Modifier.weight(1f), color = Ledgera.colors.muted, style = header)
                    listOf("Income", "Expenses", "Cashflow", "Savings %").forEach {
                        LText(it, Modifier.weight(1f), color = Ledgera.colors.muted, style = header, textAlign = TextAlign.End)
                    }
                }
                rows.forEach { row ->
                    val cashflowColor = when {
                        row.cashflowBase.isPositive -> ledgerIncomeColor()
                        row.cashflowBase.isNegative -> ledgerExpenseColor()
                        else -> Color.Unspecified
                    }
                    Row(Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.xs), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        Text(DateValidation.formatYearMonthForDisplay(row.month), Modifier.weight(1f))
                        val figure = Modifier.weight(1f)
                        val end = Alignment.CenterEnd
                        FigureText(row.incomeBase.regionAmount(), row.incomeFilter, onOpenRecords, figure, alignment = end)
                        FigureText(row.expensesBase.regionAmount(), row.expensesFilter, onOpenRecords, figure, alignment = end)
                        FigureText(row.cashflowBase.regionAmount(), row.cashflowFilter, onOpenRecords, figure, cashflowColor, alignment = end)
                        Text("${row.savingsRate.regionDecimal(1)}%", Modifier.weight(1f), textAlign = TextAlign.End)
                    }
                }
            }
        }
    }
}

/** Five columns do not fit a phone: the month and its savings rate stand above its three amounts. */
@Composable
private fun PhoneMonthlyCard(rows: List<AnalyticsMonthlyRow>, onOpenRecords: (OperationFilter) -> Unit) {
    SectionCard("Monthly report") {
        val small = MaterialTheme.typography.bodySmall
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            LText("Income", Modifier.weight(1f), color = Ledgera.colors.muted, style = small)
            LText("Expenses", Modifier.weight(1f), color = Ledgera.colors.muted, style = small, textAlign = TextAlign.Center)
            LText("Cashflow", Modifier.weight(1f), color = Ledgera.colors.muted, style = small, textAlign = TextAlign.End)
        }
        rows.forEach { row ->
            val cashflowColor = when {
                row.cashflowBase.isPositive -> ledgerIncomeColor()
                row.cashflowBase.isNegative -> ledgerExpenseColor()
                else -> Color.Unspecified
            }
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(DateValidation.formatYearMonthForDisplay(row.month), style = MaterialTheme.typography.labelLarge)
                    LText("Savings ${row.savingsRate.regionDecimal(1)}%", color = Ledgera.colors.muted, style = small)
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    val figure = Modifier.weight(1f)
                    FigureText(row.incomeBase.regionAmount(), row.incomeFilter, onOpenRecords, figure, style = small)
                    FigureText(row.expensesBase.regionAmount(), row.expensesFilter, onOpenRecords, figure, style = small, alignment = Alignment.Center)
                    FigureText(row.cashflowBase.regionAmount(), row.cashflowFilter, onOpenRecords, figure, cashflowColor, small, Alignment.CenterEnd)
                }
            }
        }
    }
}

@Composable
private fun InfographicsSection(
    breakdown: List<AnalyticsBreakdownRow>,
    daily: List<CashflowBar>,
    monthly: List<CashflowBar>,
    piePeriod: String,
    dailyMonth: String,
    monthlyYear: String,
    months: List<String>,
    years: List<String>,
    onPiePeriodChange: (String) -> Unit,
    onDailyMonthChange: (String) -> Unit,
    onMonthlyYearChange: (String) -> Unit,
    onRefresh: () -> Unit,
    onOpenRecords: (OperationFilter) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        LText("Infographics", style = MaterialTheme.typography.titleLarge)
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            if (maxWidth < 760.dp) {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    InfographicCard("Expenses by category") {
                        SelectorRow("Period", if (piePeriod == "all_time") "All time" else piePeriod, listOf("all_time") + months, onPiePeriodChange, onRefresh)
                        CategoryChart(breakdown, onOpenRecords)
                    }
                    InfographicCard("Daily cashflow") {
                        SelectorRow("Month", dailyMonth.ifEmpty { months.lastOrNull().orEmpty() }, months, onDailyMonthChange, onRefresh)
                        CashflowChart(daily, onOpenRecords, labelStep = 3, chartHeight = 320.dp)
                    }
                }
            } else {
                Row(
                    Modifier.fillMaxWidth().height(420.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    InfographicCard("Expenses by category", Modifier.weight(1f).fillMaxHeight()) {
                        SelectorRow("Period", if (piePeriod == "all_time") "All time" else piePeriod, listOf("all_time") + months, onPiePeriodChange, onRefresh)
                        CategoryChart(breakdown, onOpenRecords)
                    }
                    InfographicCard("Daily cashflow", Modifier.weight(1f).fillMaxHeight()) {
                        SelectorRow("Month", dailyMonth.ifEmpty { months.lastOrNull().orEmpty() }, months, onDailyMonthChange, onRefresh)
                        CashflowChart(daily, onOpenRecords, labelStep = 3, chartHeight = 260.dp - ChartAmountsHeight)
                    }
                }
            }
        }
        InfographicCard("Monthly cashflow") {
            SelectorRow("Year", monthlyYear.ifEmpty { years.lastOrNull().orEmpty() }, years, onMonthlyYearChange, onRefresh)
            CashflowChart(monthly, onOpenRecords, labelStep = 1, stretchToWidth = true)
        }
    }
}

@Composable
private fun SelectorRow(
    label: String,
    selected: String,
    options: List<String>,
    onChange: (String) -> Unit,
    onRefresh: () -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        LText(label, style = MaterialTheme.typography.labelLarge)
        Box {
            OutlinedButton(onClick = { expanded = true }, enabled = options.isNotEmpty()) {
                LText(if (selected.isEmpty()) "No data" else selected)
            }
            DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
                options.forEach { option ->
                    DropdownMenuItem(
                        text = { LText(if (option == "all_time") "All time" else option) },
                        onClick = {
                            expanded = false
                            onChange(option)
                            onRefresh()
                        },
                    )
                }
            }
        }
    }
}

@Composable
internal fun InfographicCard(
    title: String,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    // Without the width a card with nothing to draw shrinks to its texts.
    LedgeraCard(modifier.fillMaxWidth()) {
        Column(
            Modifier.padding(LedgeraSpacing.card),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        ) {
            LText(title, style = MaterialTheme.typography.titleMedium)
            content()
        }
    }
}

@Composable
internal fun CategoryChart(rows: List<AnalyticsBreakdownRow>, onOpenRecords: (OperationFilter) -> Unit) {
    val total = rows.sumOf { it.amountBase.toDouble() }
    if (rows.isEmpty() || total <= 0.0) {
        LText("No category data", color = Ledgera.colors.muted)
        return
    }
    var selected by remember(rows) { mutableStateOf<AnalyticsBreakdownRow?>(null) }
    var showOtherDialog by remember(rows) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally) {
        Box(Modifier.size(290.dp), contentAlignment = androidx.compose.ui.Alignment.Center) {
            InteractiveDonutChart(rows, selected?.label, Modifier.fillMaxSize()) { selected = it }
            if (selected == null && LocalTouchHints.current != null) {
                LText(
                    "Tap a segment to see the amount",
                    Modifier.width(150.dp),
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            selected?.let { row ->
                Column(
                    Modifier.padding(12.dp),
                    horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
                ) {
                    if (row.isOther) {
                        LText("Other", style = MaterialTheme.typography.labelLarge, maxLines = 2)
                    } else {
                        Text(row.label.systemDisplayName(), style = MaterialTheme.typography.labelLarge, maxLines = 2)
                    }
                    Text(row.amountBase.regionAmount())
                    Text("${(row.amountBase.toDouble() / total * 100.0).regionDecimal(1)}%", style = MaterialTheme.typography.bodySmall)
                    if (row.isOther && row.details.isNotEmpty()) {
                        Button(onClick = { showOtherDialog = true }) { LText("More...") }
                    }
                    row.filter?.let { filter ->
                        TextButton(
                            onClick = { onOpenRecords(filter) },
                            modifier = Modifier.shortcutInput(ShortcutInputKind.LINK),
                        ) { LText(SHOW_OPERATIONS) }
                    }
                }
            }
        }
    }
    if (showOtherDialog && selected?.isOther == true) {
        app.ledgera.shortcuts.DialogShortcutMarker()
        AlertDialog(
            onDismissRequest = { showOtherDialog = false },
            title = { LText("Other categories") },
            text = {
                Column(
                    Modifier
                        .height(220.dp)
                        .verticalScroll(rememberScrollState())
                        .formKeyboardNavigation({ showOtherDialog = false }),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    selected?.details?.forEach { detail ->
                        FigureText(
                            "${detail.label.systemDisplayName()}: ${detail.amountBase.regionAmount()} (${detail.recordCount})",
                            detail.filter,
                            oneLine = false,
                            onOpen = { filter ->
                                // The dialog goes first: nothing opens under it.
                                showOtherDialog = false
                                onOpenRecords(filter)
                            },
                        )
                    }
                }
            },
            confirmButton = { TextButton(onClick = { showOtherDialog = false }) { LText("Close") } },
        )
    }
}

/**
 * Share of the diameter, from the center, where the pointer selects no slice: the button in the
 * middle can be reached without another slice taking its place on the way.
 */
private const val DONUT_HOLE_RADIUS = .36f

/** Tab reaches the chart, Left and Right walk its parts; the selected one shows its links. */
@Composable
private fun Modifier.chartKeyboard(count: Int, selected: Int?, onSelect: (Int) -> Unit): Modifier {
    var focused by remember { mutableStateOf(false) }
    val outline = MaterialTheme.colorScheme.primary
    return this
        .then(if (focused) Modifier.border(1.dp, outline, MaterialTheme.shapes.small) else Modifier)
        .shortcutInput(ShortcutInputKind.LINK)
        .onFocusChanged { focused = it.isFocused }
        .onKeyEvent { event ->
            val step = when (event.key) {
                Key.DirectionLeft -> -1
                Key.DirectionRight -> 1
                else -> 0
            }
            if (step == 0 || event.isAltPressed || event.type != KeyEventType.KeyDown) return@onKeyEvent false
            onSelect(if (selected == null) 0 else (selected + step).coerceIn(0, count - 1))
            true
        }
        .focusable()
}

@Composable
private fun InteractiveDonutChart(
    rows: List<AnalyticsBreakdownRow>,
    selectedLabel: String?,
    modifier: Modifier,
    onSelected: (AnalyticsBreakdownRow?) -> Unit,
) {
    val otherColor = MaterialTheme.colorScheme.onSurfaceVariant
    val accent = MaterialTheme.colorScheme.primary
    val darkSurface = MaterialTheme.colorScheme.surface.luminance() < 0.5f
    val total = rows.sumOf { it.amountBase.toDouble() }
    val sweeps = rows.mapIndexed { index, row ->
        val targetSweep = (row.amountBase.toDouble() / total * 360.0).toFloat()
        animateFloatAsState(targetSweep, LedgeraMotion.enter(), label = "pie-sweep-$index").value
    }
    val offsets = rows.mapIndexed { index, row ->
        animateFloatAsState(
            if (row.label == selectedLabel) 8f else 0f,
            LedgeraMotion.feedback(),
            label = "donut-offset-$index",
        ).value
    }
    Canvas(
        modifier.chartKeyboard(
            count = rows.size,
            selected = rows.indexOfFirst { it.label == selectedLabel }.takeIf { it >= 0 },
            onSelect = { onSelected(rows[it]) },
        ).chartPointer(rows) { at, width, height ->
            // Off the ring the choice stays: its buttons are in the middle.
            if (at == null) return@chartPointer
            val dx = at.x - width / 2f
            val dy = at.y - height / 2f
            val radius = kotlin.math.sqrt(dx * dx + dy * dy)
            val diameter = minOf(width, height)
            if (radius > diameter / 2f || radius < diameter * DONUT_HOLE_RADIUS) return@chartPointer
            val angle = (Math.toDegrees(kotlin.math.atan2(dy.toDouble(), dx.toDouble())) + 450.0) % 360.0
            var cursor = 0.0
            rows.firstOrNull { row ->
                val next = cursor + row.amountBase.toDouble() / total * 360.0
                val match = angle >= cursor && angle < next
                cursor = next
                match
            }?.let(onSelected)
        },
    ) {
        val strokeWidth = 16.dp.toPx()
        // The whole width of the ring is inside the canvas, where the pointer reaches it.
        val diameter = minOf(size.width, size.height) - strokeWidth
        var start = -90f
        rows.forEachIndexed { index, row ->
            val targetSweep = (row.amountBase.toDouble() / total * 360.0).toFloat()
            // A thin angular gap keeps neighbouring categories apart; butt caps end exactly at the gap.
            val sweep = (sweeps[index] - 1.5f).coerceAtLeast(0f)
            val color = if (row.isOther) otherColor else parseHexColor(row.color) ?: categoryPaletteColor(index, accent, darkSurface)
            val midAngle = Math.toRadians((start + targetSweep / 2f).toDouble())
            val offset = Offset(
                kotlin.math.cos(midAngle).toFloat() * offsets[index],
                kotlin.math.sin(midAngle).toFloat() * offsets[index],
            )
            drawArc(
                color,
                start,
                sweep,
                false,
                style = Stroke(width = strokeWidth, cap = StrokeCap.Butt),
                size = Size(diameter, diameter),
                topLeft = Offset((size.width - diameter) / 2f, (size.height - diameter) / 2f) + offset,
            )
            start += targetSweep
        }
    }
}



/** A day or a month of a cashflow chart. */
internal class CashflowBar(
    val label: String,
    val income: Money,
    val expenses: Money,
    val incomeFilter: OperationFilter?,
    val expensesFilter: OperationFilter?,
    /** The number of the day or the month, for the axis: the rest of the date is chosen over the chart. */
    val number: String = label.takeLast(2),
)

/** How much of the room of its day or month a bar takes; the rest is the gap to the next one. */
private const val BarShareOfGroup = .6f
private val BarMaxWidth = 48.dp
private val PhoneBarRoom = 24.dp

/** The line under a cashflow chart with the amounts of the chosen bar. */
internal val ChartAmountsHeight = 24.dp

private fun barIndex(x: Float, width: Int, count: Int): Int = (x / width * count).toInt().coerceIn(0, count - 1)

@Composable
internal fun CashflowChart(
    rows: List<CashflowBar>,
    onOpenRecords: (OperationFilter) -> Unit,
    labelStep: Int,
    stretchToWidth: Boolean = false,
    chartHeight: Dp = 190.dp,
) {
    if (rows.isEmpty()) {
        LText("No cashflow data", color = Ledgera.colors.muted)
        return
    }
    val maxValue = rows.maxOf {
        max(kotlin.math.abs(it.income.toDouble()), kotlin.math.abs(it.expenses.toDouble()))
    }.coerceAtLeast(1.0)
    val axisColor = MaterialTheme.colorScheme.outlineVariant
    val incomeColor = ledgerIncomeColor()
    val expenseColor = ledgerExpenseColor()
    var selectedIndex by remember(rows) { mutableStateOf<Int?>(null) }
    val incomeHeights = rows.mapIndexed { index, row ->
        animateFloatAsState(
            (kotlin.math.abs(row.income.toDouble()) / maxValue).toFloat(),
            LedgeraMotion.enter(),
            label = "income-bar-$index",
        ).value
    }
    val expenseHeights = rows.mapIndexed { index, row ->
        animateFloatAsState(
            (kotlin.math.abs(row.expenses.toDouble()) / maxValue).toFloat(),
            LedgeraMotion.enter(),
            label = "expense-bar-$index",
        ).value
    }
    Column(Modifier.fillMaxWidth()) {
        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.lg)) {
            LegendDot(incomeColor, "Income")
            LegendDot(expenseColor, "Expenses")
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val chartWidth = when {
                // A phone fits a year whole and half a month: fewer days would hide the ones that set the scale.
                LocalPhoneLayout.current -> maxOf(maxWidth, PhoneBarRoom * rows.size)
                stretchToWidth -> maxOf(560.dp, maxWidth, (rows.size * 48).dp)
                else -> maxOf(560.dp, (rows.size * 48).dp)
            }
            val scroll = rememberChartScrollState()
            val scope = rememberCoroutineScope()
            // The upper half of a column is its income, the lower one its expenses.
            fun filterAt(position: Offset, size: IntSize): OperationFilter? {
                val bar = rows[barIndex(position.x, size.width, rows.size)]
                return if (position.y < size.height / 2f) bar.incomeFilter else bar.expensesFilter
            }
            var overLink by remember(rows) { mutableStateOf(false) }
            val touch = LocalTouchHints.current != null
            Box(Modifier.fillMaxWidth().horizontalScroll(scroll)) {
                Column(Modifier.width(chartWidth)) {
                Canvas(
                    Modifier.fillMaxWidth().height(chartHeight).chartKeyboard(rows.size, selectedIndex) { index ->
                        selectedIndex = index
                        val barStart = (scroll.maxValue + scroll.viewportSize) * index / rows.size
                        scope.launch { scroll.animateScrollTo(barStart - scroll.viewportSize / 2) }
                    }.pointerHoverIcon(if (overLink) PointerIcon.Hand else PointerIcon.Default).chartPointer(rows) { at, width, height ->
                        if (at == null) return@chartPointer
                        selectedIndex = barIndex(at.x, width, rows.size)
                        overLink = filterAt(at, IntSize(width, height)) != null
                    }.pointerInput(rows, touch) {
                        // A finger sees the amounts first; they open their operations themselves.
                        if (!touch) detectTapGestures { position -> filterAt(position, size)?.let(onOpenRecords) }
                    },
                ) {
                    val baseline = size.height / 2f
                    drawLine(
                        axisColor,
                        Offset(0f, baseline),
                        Offset(size.width, baseline),
                        strokeWidth = 1f,
                    )
                    val group = size.width / rows.size
                    val barWidth = (group * BarShareOfGroup).coerceAtMost(BarMaxWidth.toPx())
                    rows.forEachIndexed { index, row ->
                        val x = group * index + group / 2f
                        val incomeHeight = incomeHeights[index] * (size.height * .42f)
                        val expenseHeight = expenseHeights[index] * (size.height * .42f)
                        drawRect(incomeColor, Offset(x - barWidth / 2f, baseline - incomeHeight), Size(barWidth, incomeHeight))
                        drawRect(expenseColor, Offset(x - barWidth / 2f, baseline), Size(barWidth, expenseHeight))
                    }
                }
                ChartLabels(
                    labels = rows.map { it.number },
                    show = { index -> index % labelStep == 0 || index == rows.lastIndex },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            }
        }
        // Under the chart, not over it, where the bars would run into the amounts. The room is there from
        // the start, so nothing moves when the pointer comes.
        Box(Modifier.fillMaxWidth().heightIn(min = ChartAmountsHeight), contentAlignment = Alignment.CenterStart) {
            val style = MaterialTheme.typography.bodySmall
            val row = selectedIndex?.let(rows::getOrNull)
            if (row != null) {
                val localization = LocalAppLocalization.current
                FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
                    Text(row.label, style = style)
                    FigureText(
                        "${localization.text("Income")}: ${row.income.regionAmount()}",
                        row.incomeFilter,
                        onOpenRecords,
                        style = style,
                    )
                    FigureText(
                        "${localization.text("Expenses")}: ${row.expenses.regionAmount()}",
                        row.expensesFilter,
                        onOpenRecords,
                        style = style,
                    )
                }
            } else if (LocalTouchHints.current != null) {
                Caption("Tap a bar to see the amounts")
            }
        }
    }
}

/** Each label in the middle of the room of its bar. */
@Composable
private fun ChartLabels(labels: List<String>, show: (Int) -> Boolean, modifier: Modifier = Modifier) {
    Row(modifier.height(24.dp * maxOf(1f, LocalDensity.current.fontScale))) {
        labels.forEachIndexed { index, label ->
            Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.TopCenter) {
                if (show(index)) Text(label, Modifier.wrapContentWidth(unbounded = true), softWrap = false, style = MaterialTheme.typography.labelSmall, color = Ledgera.colors.muted)
            }
        }
    }
}

@Composable
private fun LegendDot(color: Color, label: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(8.dp)) {
            androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) { drawCircle(color) }
        }
        LText(label, style = MaterialTheme.typography.bodySmall)
    }
}
