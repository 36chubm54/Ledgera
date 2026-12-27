package app.ledgera.dashboard

import app.ledgera.ui.AdaptiveRow
import app.ledgera.localization.regionAmount

import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.EmptyState
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.SectionCard
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.parseHexColor
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import app.ledgera.ui.MetricTile
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardAssetBreakdown
import app.ledgera.model.DashboardCapitalPoint
import app.ledgera.model.DashboardGoal
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.ui.LedgerDateField
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.validation.DateValidation
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.validation.currentLedgerDate
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.roundToInt

private val DashboardChartCardHeight = 360.dp

/** Gap between donut segments, so neighbouring categories read apart without rounded caps. */
private const val DonutGapDegrees = 1.5f

private sealed class DashboardDialog {
    data object CreateAsset : DashboardDialog()
    data object ManageAssets : DashboardDialog()
    data object RefreshAssets : DashboardDialog()
    data class EditAsset(val asset: DashboardAsset) : DashboardDialog()
    data class DeleteAsset(val asset: DashboardAsset) : DashboardDialog()
    data object CreateGoal : DashboardDialog()
}

private data class AssetRefreshRow(
    val asset: DashboardAsset,
    val value: String,
    val note: String,
)

@Composable
fun DashboardScreen(
    viewModel: DashboardViewModel,
    scrollState: ScrollState,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.state.collectAsState()
    var dialog by remember { mutableStateOf<DashboardDialog?>(null) }
    val shortcutController = LocalShortcutController.current
    val pendingShortcut by shortcutController.pendingCommand
    val dialogOpen = dialog != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    LaunchedEffect(pendingShortcut, state.selectedAssetId, state.selectedGoalId, state.snapshot) {
        when (pendingShortcut) {
            ShortcutCommand.DashboardCreate -> {
                shortcutController.consume(ShortcutCommand.DashboardCreate)
                dialog = DashboardDialog.CreateGoal
            }
            ShortcutCommand.DashboardEdit -> {
                shortcutController.consume(ShortcutCommand.DashboardEdit)
                state.snapshot?.assets?.firstOrNull { it.id == state.selectedAssetId }?.let {
                    dialog = DashboardDialog.EditAsset(it)
                }
            }
            ShortcutCommand.DashboardDelete -> {
                shortcutController.consume(ShortcutCommand.DashboardDelete)
                state.selectedGoalId?.let(viewModel::deleteGoal)
            }
            else -> Unit
        }
    }
    BoxWithConstraints(modifier.fillMaxSize()) {
        val isWideLayout = maxWidth >= 900.dp
        PageScaffold(
            loading = state.loading,
            error = state.error,
            notice = state.notice,
            scrollState = scrollState,
            toolbar = {
                WhenEditable {
                    Button(onClick = { dialog = DashboardDialog.CreateGoal }) { LText("Create goal") }
                    OutlinedButton(onClick = { dialog = DashboardDialog.CreateAsset }) { LText("Create asset") }
                    TextButton(onClick = { dialog = DashboardDialog.RefreshAssets }, enabled = state.snapshot != null) { LText("Refresh assets") }
                }
            },
        ) {
            state.snapshot?.let { snapshot ->
                SummaryCard(snapshot)
                if (!isWideLayout) {
                    CapitalCard(snapshot.capital)
                    AssetStructureCard(snapshot.assetBreakdown, state.selectedCategory, viewModel::selectCategory)
                } else {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.section)) {
                        Box(Modifier.weight(1.25f)) { CapitalCard(snapshot.capital) }
                        Box(Modifier.weight(.75f)) { AssetStructureCard(snapshot.assetBreakdown, state.selectedCategory, viewModel::selectCategory) }
                    }
                }
                GoalsCard(snapshot.goals, state.selectedGoalId, viewModel, { dialog = DashboardDialog.CreateGoal }, Modifier.fillMaxWidth())
                AssetsCard(
                    snapshot.assets,
                    state.selectedAssetId,
                    state.selectedCategory,
                    viewModel,
                    onCreate = { dialog = DashboardDialog.CreateAsset },
                    onEdit = { asset -> dialog = DashboardDialog.EditAsset(asset) },
                    onDelete = { asset -> dialog = DashboardDialog.DeleteAsset(asset) },
                    onRefresh = { dialog = DashboardDialog.RefreshAssets },
                )
            }
        }
    }
    dialog?.let {
        DashboardDialogHost(
            dialog = it,
            viewModel = viewModel,
            close = { dialog = null },
            createAsset = { dialog = DashboardDialog.CreateAsset },
        )
    }
}

private val OverviewOneLineMinWidth = 600.dp

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SummaryCard(snapshot: app.ledgera.model.DashboardSnapshot) {
    SectionCard("Overview") {
            // Wide: the tiles share one line by weight. Narrow: they keep their natural width and wrap,
            // so a figure is never broken across lines.
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val wide = maxWidth >= OverviewOneLineMinWidth
                FlowRow(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xl),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                    itemVerticalAlignment = Alignment.Bottom,
                ) {
                    MetricTile(
                        "Net worth",
                        "${snapshot.netWorth.regionAmount()} ${snapshot.baseCurrency}",
                        if (wide) Modifier.weight(1.4f) else Modifier,
                        total = true,
                    )
                    MetricTile(
                        "Total assets",
                        "${snapshot.totalAssets.regionAmount()} ${snapshot.baseCurrency}",
                        if (wide) Modifier.weight(1f) else Modifier,
                    )
                    MetricTile(
                        "Goals",
                        LocalAppLocalization.current.text("${snapshot.completedGoalCount} / ${snapshot.totalGoalCount} completed"),
                        if (wide) Modifier.weight(1f) else Modifier,
                    )
                }
            }
            Caption("Assets: ${snapshot.activeAssetCount} active / ${snapshot.totalAssetCount} total")
    }
}

@Composable
private fun CapitalCard(points: List<DashboardCapitalPoint>) {
    var hoveredIndex by remember(points) { mutableStateOf<Int?>(null) }
    SectionCard("Capital dynamics", Modifier.height(DashboardChartCardHeight), contentSpacing = LedgeraSpacing.xs) {
            Caption("Current capital based on wallets and tracked assets")
            if (points.isEmpty()) EmptyState("No capital data")
            else {
                CapitalChart(points, hoveredIndex, { hoveredIndex = it }, Modifier.fillMaxWidth().weight(1f))
                Box(Modifier.fillMaxWidth().height(24.dp), contentAlignment = Alignment.CenterStart) {
                    hoveredIndex?.let { index -> points.getOrNull(index)?.let { point ->
                        Text(
                            "${DateValidation.formatYearMonthForDisplay(point.month)}: ${point.balanceBase.regionAmount()}",
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodySmall,
                        )
                    } }
                }
            }
    }
}

@Composable
private fun CapitalChart(points: List<DashboardCapitalPoint>, hovered: Int?, onHover: (Int?) -> Unit, modifier: Modifier) {
    val values = points.map { it.balanceBase.toDouble() }
    val dataMin = values.minOrNull() ?: 0.0
    val dataMax = values.maxOrNull() ?: 0.0
    val padding = maxOf((dataMax - dataMin) * .12, kotlin.math.abs(dataMin) * .02, kotlin.math.abs(dataMax) * .02, 1.0)
    val chartMin = dataMin - padding
    val chartSpan = (dataMax + padding - chartMin).coerceAtLeast(1.0)
    val axisColor = MaterialTheme.colorScheme.outlineVariant
    val lineColor = MaterialTheme.colorScheme.primary
    val surfaceColor = MaterialTheme.colorScheme.surface
    BoxWithConstraints(modifier) {
        val scrollState = rememberScrollState()
        val contentWidth = maxOf(maxWidth, (points.size * 96).dp)
        Column(Modifier.width(contentWidth).horizontalScroll(scrollState)) {
            Box(Modifier.width(contentWidth).height(this@BoxWithConstraints.maxHeight)) {
                Canvas(
                    Modifier.fillMaxSize().pointerInput(points) {
                        awaitPointerEventScope {
                            while (true) {
                                val event = awaitPointerEvent()
                                val position = event.changes.firstOrNull()?.position
                                if (event.type == PointerEventType.Exit) onHover(null)
                                else onHover(position?.let {
                                    val inset = 28f
                                    val usableWidth = (size.width - inset * 2f).coerceAtLeast(1f)
                                    (((it.x - inset) / usableWidth) * points.lastIndex.coerceAtLeast(0)).roundToInt().coerceIn(0, points.lastIndex.coerceAtLeast(0))
                                })
                            }
                        }
                    },
                ) {
                    val horizontalInset = 28f
                    val usableWidth = (size.width - horizontalInset * 2f).coerceAtLeast(1f)
                    val coords = values.mapIndexed { index, value ->
                        val x = if (values.size == 1) size.width / 2f
                        else horizontalInset + index.toFloat() / values.lastIndex * usableWidth
                        Offset(x, size.height - 24f - (size.height - 42f) * ((value - chartMin) / chartSpan).toFloat())
                    }
                    val baseline = size.height - 24f
                    // Quiet ruled grid, like the lines of a ledger page: the baseline and three rules above it.
                    for (step in 0..3) {
                        val y = baseline - (baseline - 18f) * step / 3f
                        drawLine(axisColor, Offset(horizontalInset, y), Offset(size.width - horizontalInset, y), 1f)
                    }
                    val stroke = 2.dp.toPx()
                    val path = Path().apply {
                        coords.forEachIndexed { index, point -> if (index == 0) moveTo(point.x, point.y) else lineTo(point.x, point.y) }
                    }
                    drawPath(path, lineColor, style = Stroke(stroke, cap = StrokeCap.Round, join = StrokeJoin.Round))
                    // Only the current month and the hovered month get a point.
                    val marked = listOfNotNull(coords.lastIndex.takeIf { it >= 0 }, hovered?.takeIf { it in coords.indices }).distinct()
                    marked.forEach { index ->
                        drawCircle(surfaceColor, 5.dp.toPx(), coords[index])
                        drawCircle(lineColor, 3.dp.toPx(), coords[index])
                    }
                }
                DashboardChartLabels(
                    labels = points.map { DateValidation.formatYearMonthForDisplay(it.month) },
                    show = { true },
                    horizontalInset = 28.dp,
                    modifier = Modifier.align(Alignment.BottomStart),
                )
            }
        }
    }
}

@Composable
private fun DashboardChartLabels(
    labels: List<String>,
    show: (Int) -> Boolean,
    modifier: Modifier = Modifier,
    horizontalInset: Dp = 0.dp,
) {
    val visibleLabels = labels.mapIndexedNotNull { index, label ->
        if (show(index)) index to label else null
    }
    Layout(
        content = {
            visibleLabels.forEach { (_, label) ->
                LText(label, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        },
        modifier = modifier.height(20.dp).fillMaxWidth(),
    ) { measurables, constraints ->
        val placeables = measurables.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val width = constraints.maxWidth
        val height = placeables.maxOfOrNull { it.height } ?: 0
        val inset = horizontalInset.roundToPx()
        val usableWidth = (width - inset * 2).coerceAtLeast(1)
        layout(width, height) {
            placeables.forEachIndexed { childIndex, placeable ->
                val dataIndex = visibleLabels[childIndex].first
                val targetX = if (labels.size == 1) {
                    width / 2
                } else {
                    inset + (dataIndex.toFloat() / labels.lastIndex * usableWidth).toInt()
                }
                val x = (targetX - placeable.width / 2).coerceIn(0, width - placeable.width)
                placeable.place(x, 0)
            }
        }
    }
}

@Composable
private fun AssetStructureCard(rows: List<DashboardAssetBreakdown>, selected: String?, onSelected: (String?) -> Unit) {
    SectionCard("Asset structure", Modifier.height(DashboardChartCardHeight), contentSpacing = LedgeraSpacing.xs) {
            Caption("Active assets by category")
            Row(Modifier.fillMaxWidth().weight(1f), verticalAlignment = Alignment.CenterVertically) {
                AssetDonut(rows, selected, onSelected, Modifier.size(192.dp))
                Column(Modifier.padding(start = LedgeraSpacing.md), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
                    rows.forEach { row ->
                        Row(
                            Modifier.clickable { onSelected(if (selected == row.label) null else row.label) },
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                        ) {
                            Box(Modifier.size(8.dp).background(parseColor(row.color, MaterialTheme.colorScheme.outline), CircleShape))
                            Text(LocalAppLocalization.current.text(row.label).replaceFirstChar { it.uppercase() })
                            Text(row.amountBase.regionAmount(), color = Ledgera.colors.muted)
                        }
                    }
                }
            }
    }
}

@Composable
private fun AssetDonut(rows: List<DashboardAssetBreakdown>, selected: String?, onSelected: (String?) -> Unit, modifier: Modifier) {
    val fallbackColor = MaterialTheme.colorScheme.outline
    val total = rows.sumOf { it.amountBase.toDouble() }.coerceAtLeast(1.0)
    Canvas(modifier.pointerInput(rows, selected) {
        detectTapGestures { position ->
            val center = Offset(size.width / 2f, size.height / 2f)
            val dx = position.x - center.x
            val dy = position.y - center.y
            val radius = sqrt(dx * dx + dy * dy)
            val minDimension = minOf(size.width, size.height).toFloat()
            if (radius < minDimension * .20f || radius > minDimension * .5f) return@detectTapGestures
            val angle = (Math.toDegrees(atan2(dy.toDouble(), dx.toDouble())) + 450.0) % 360.0
            var cursor = 0.0
            rows.firstOrNull { row ->
                val sweep = row.amountBase.toDouble() / total * 360.0
                val match = angle >= cursor && angle < cursor + sweep
                cursor += sweep
                match
            }?.let { row -> onSelected(if (selected == row.label) null else row.label) }
        }
    }) {
        var start = -90f
        rows.forEach { row ->
            val sweep = (row.amountBase.toDouble() / total * 360.0).toFloat()
            val offset = if (selected == row.label) 8f else 0f
            val radians = Math.toRadians((start + sweep / 2f).toDouble())
            val shift = Offset(cos(radians).toFloat() * offset, sin(radians).toFloat() * offset)
            drawArc(
                color = parseColor(row.color, fallbackColor),
                startAngle = start,
                sweepAngle = (sweep - DonutGapDegrees).coerceAtLeast(0f),
                useCenter = false,
                style = Stroke(16.dp.toPx(), cap = StrokeCap.Butt),
                size = Size(size.minDimension, size.minDimension),
                topLeft = Offset((size.width - size.minDimension) / 2f, (size.height - size.minDimension) / 2f) + shift,
            )
            start += sweep
        }
    }
}

@Composable
private fun GoalsCard(goals: List<DashboardGoal>, selectedId: Long?, viewModel: DashboardViewModel, onCreate: () -> Unit, modifier: Modifier) {
    SectionCard("Goals", modifier, contentSpacing = LedgeraSpacing.xs) {
            if (goals.isEmpty()) EmptyState("Goals have not been added")
            goals.forEach { goal ->
                val target = goal.targetAmount.minor.toDouble().coerceAtLeast(1.0)
                val progress = (goal.currentAmount.minor / target).toFloat().coerceIn(0f, 1f)
                AdaptiveRow(
                    Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).background(if (selectedId == goal.id) MaterialTheme.colorScheme.primaryContainer else Color.Transparent).clickable { viewModel.selectGoal(goal.id) }.padding(LedgeraSpacing.sm),
                    spacing = LedgeraSpacing.md,
                    leading = {
                        Column(Modifier.fillMaxWidth()) {
                            Text(goal.title, style = MaterialTheme.typography.titleSmall)
                            LinearProgressIndicator({ progress }, Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.xs))
                            Text("${goal.currentAmount.regionAmount()} / ${goal.targetAmount.regionAmount()} ${goal.currency} (${(progress * 100).toInt()}%)", color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
                        }
                    },
                    trailing = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            LText(
                                if (goal.isCompleted) "Completed" else goal.targetDate?.let(DateValidation::formatForDisplay) ?: "No date",
                                color = Ledgera.colors.muted,
                                maxLines = 1,
                            )
                            // Row actions show on the selected goal only; their space stays reserved so the row does not shift.
                            val actionsShown = selectedId == goal.id
                            WhenEditable {
                                Row(Modifier.alpha(if (actionsShown) 1f else 0f)) {
                                    if (!goal.isCompleted) {
                                        TextButton(onClick = { viewModel.setGoalCompleted(goal.id, true) }, enabled = actionsShown) { LText("Complete") }
                                    }
                                    TextButton(
                                        onClick = { viewModel.deleteGoal(goal.id) },
                                        enabled = actionsShown,
                                        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                                    ) { LText("Delete") }
                                }
                            }
                        }
                    },
                )
            }
    }
}

@Composable
private fun AssetsCard(
    assets: List<DashboardAsset>,
    selectedId: Long?,
    category: String?,
    viewModel: DashboardViewModel,
    onCreate: () -> Unit,
    onEdit: (DashboardAsset) -> Unit,
    onDelete: (DashboardAsset) -> Unit,
    onRefresh: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    val selected = assets.firstOrNull { it.id == selectedId }
    SectionCard("Assets", contentSpacing = LedgeraSpacing.xs, actions = {
        WhenEditable {
            OutlinedButton(onClick = { selected?.let(onEdit) }, enabled = selected != null) { LText("Edit") }
            OutlinedButton(onClick = { selected?.let { viewModel.setAssetActive(it.id, !it.isActive) } }, enabled = selected != null) {
                LText(if (selected?.isActive == true) "Deactivate" else "Activate")
            }
            TextButton(
                onClick = { selected?.let(onDelete) },
                enabled = selected != null,
                colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
            ) { LText("Delete") }
        }
    }) {
            Caption("Review current values, status, and snapshot details for tracked assets")
            val visibleAssets = assets.filter { category == null || it.category == category }
            visibleAssets.forEach { asset ->
                Row(Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).background(if (selectedId == asset.id) MaterialTheme.colorScheme.primaryContainer else Color.Transparent).clickable { viewModel.selectAsset(asset) }.padding(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
                    Text(asset.name, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
                    Text("${asset.currentValue.regionAmount()} ${asset.currency}")
                    LText(if (asset.isActive) "Active" else "Inactive", Modifier.padding(start = LedgeraSpacing.md), color = if (asset.isActive) Ledgera.colors.success else Ledgera.colors.muted)
                }
                if (selectedId == asset.id) {
                    Column(Modifier.padding(start = LedgeraSpacing.sm, bottom = LedgeraSpacing.xs), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxs)) {
                        Text(asset.note.ifBlank { localization.text("No note") }, color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
                        Caption("Latest snapshot: ${asset.currentSnapshotDate?.let(DateValidation::formatForDisplay) ?: localization.text("No snapshot")}")
                    }
                }
            }
    }
}

@Composable
private fun DashboardDialogHost(
    dialog: DashboardDialog,
    viewModel: DashboardViewModel,
    close: () -> Unit,
    createAsset: () -> Unit,
) {
    when (dialog) {
        DashboardDialog.CreateAsset -> AssetDialog(null, viewModel, close)
        DashboardDialog.ManageAssets -> AssetManagementDialog(viewModel, close, createAsset)
        DashboardDialog.RefreshAssets -> AssetRefreshDialog(viewModel, close)
        is DashboardDialog.EditAsset -> AssetDialog(dialog.asset, viewModel, close)
        is DashboardDialog.DeleteAsset -> DeleteAssetDialog(
            dialog.asset,
            onConfirm = {
                viewModel.deleteAsset(dialog.asset.id)
                close()
            },
            onCancel = close,
        )
        DashboardDialog.CreateGoal -> GoalDialog(viewModel, close)
    }
}

@Composable
internal fun DeleteAssetDialog(asset: DashboardAsset, onConfirm: () -> Unit, onCancel: () -> Unit) {
    ConfirmDeleteDialog(
        title = "Delete asset?",
        message = "\"${asset.name}\" will no longer count in net worth and goals, on synced devices too. This cannot be undone.",
        // A deactivated asset is not in the chart, and its deletion does not bring it there.
        extraContent = if (asset.isActive) {
            { Caption("Its snapshots stay: the capital chart keeps the past months as they are.") }
        } else {
            null
        },
        onConfirm = onConfirm,
        onDismiss = onCancel,
    )
}

@Composable
private fun AssetDialog(asset: DashboardAsset?, viewModel: DashboardViewModel, close: () -> Unit) {
    val initialFocus = rememberInitialFocusRequester()
    var name by remember(asset) { mutableStateOf(asset?.name ?: "") }
    var category by remember(asset) { mutableStateOf(asset?.category ?: "bank") }
    var currency by remember(asset) { mutableStateOf(asset?.currency ?: "KZT") }
    var value by remember(asset) { mutableStateOf(asset?.currentValue?.toDecimalText() ?: "0") }
    var date by remember(asset) { mutableStateOf(asset?.currentSnapshotDate ?: "") }
    var note by remember(asset) { mutableStateOf(asset?.note ?: "") }
    val validValue = MoneyValidation.isNonNegativeMoneyAmount(value)
    val validCurrency = CurrencyValidation.isValidCurrencyCode(currency)
    val dateError = DateValidation.validateGuiNotFuture(date)
    val validDate = dateError == null
    val invalid = name.isBlank() || !validCurrency || !validValue || !validDate
    val validationMessages = buildList {
        if (name.isBlank()) add("Name is required")
        if (!validCurrency) add("Currency must contain 3 letters")
        if (!validValue) add("Value must be zero or greater")
        if (dateError != null) add(dateError)
    }
    fun submitAsset() {
        DateValidation.formatGuiDateToYmd(date)?.let { snapshotDate ->
            if (asset == null) viewModel.createAsset(name, category, currency, value, snapshotDate, note)
            else viewModel.updateAsset(asset.id, name, category, currency, value, snapshotDate, note)
            close()
        }
    }
    AlertDialog(
        onDismissRequest = close,
        title = { LText(if (asset == null) "Create asset" else "Edit asset") },
        text = {
            Column(
                modifier = Modifier.formKeyboardNavigation(close, { if (!invalid) submitAsset() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                OutlinedTextField(name, { name = it }, label = { LText("Name") }, singleLine = true, modifier = Modifier.focusOnOpen(initialFocus))
                Row(
                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                ) {
                    listOf("bank", "crypto", "cash", "other").forEach { option ->
                        FilterChip(category == option, { category = option }, label = { LText(option) })
                    }
                }
                OutlinedTextField(currency, { currency = it.uppercase() }, label = { LText("Currency") }, singleLine = true)
                OutlinedTextField(value, { value = it }, label = { LText("Value") }, singleLine = true)
                LedgerDateField(
                    value = date,
                    onValueChange = { date = it },
                    label = "Snapshot date",
                    modifier = Modifier.fillMaxWidth(.55f),
                    required = true,
                    allowFuture = false,
                    externalError = dateError,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                OutlinedTextField(note, { note = it }, label = { LText("Note") }, singleLine = true)
                validationMessages.forEach { message ->
                    LErrorText(message, color = MaterialTheme.colorScheme.error)
                }
            }
        },
        confirmButton = {
            Button(
                onClick = ::submitAsset,
                enabled = !invalid,
            ) { LText("Save") }
        },
        dismissButton = { TextButton(onClick = close) { LText("Cancel") } },
    )
}

@Composable
private fun AssetManagementDialog(viewModel: DashboardViewModel, close: () -> Unit, createAsset: () -> Unit) {
    val state by viewModel.state.collectAsState()
    var editing by remember { mutableStateOf<DashboardAsset?>(null) }
    var selectedId by remember { mutableStateOf<Long?>(null) }
    val assets = state.snapshot?.assets.orEmpty()
    val selected = assets.firstOrNull { it.id == selectedId }
    AlertDialog(
        onDismissRequest = close,
        title = { LText("Manage assets") },
        text = {
            Column(Modifier.height(390.dp).formKeyboardNavigation(close)) {
                Row(Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.sm, vertical = LedgeraSpacing.sm)) {
                    LText("Name", Modifier.weight(1.2f), color = MaterialTheme.colorScheme.primary)
                    LText("Category", Modifier.weight(.8f), color = MaterialTheme.colorScheme.primary)
                    LText("Currency", Modifier.weight(.7f), color = MaterialTheme.colorScheme.primary)
                    LText("Created", Modifier.weight(1f), color = MaterialTheme.colorScheme.primary)
                    LText("Status", Modifier.weight(.8f), color = MaterialTheme.colorScheme.primary)
                }
                Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState())) {
                    assets.forEach { asset ->
                        val isSelected = asset.id == selectedId
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(4.dp))
                                .background(if (isSelected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
                                .clickable { selectedId = asset.id }
                                .padding(horizontal = LedgeraSpacing.sm, vertical = LedgeraSpacing.sm),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(asset.name, Modifier.weight(1.2f))
                            LText(asset.category, Modifier.weight(.8f))
                            Text(asset.currency, Modifier.weight(.7f))
                            Text(DateValidation.formatForDisplay(asset.createdAt), Modifier.weight(1f))
                            LText(if (asset.isActive) "Active" else "Inactive", Modifier.weight(.8f))
                        }
                    }
                }
            }
        },
        confirmButton = {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = createAsset) { LText("Create") }
                OutlinedButton(onClick = { selected?.let { editing = it } }, enabled = selected != null) { LText("Edit") }
                OutlinedButton(
                    onClick = { selected?.let { viewModel.setAssetActive(it.id, !it.isActive) } },
                    enabled = selected != null,
                ) { LText(if (selected?.isActive == true) "Deactivate" else "Activate") }
                Spacer(Modifier.weight(1f))
                TextButton(onClick = close) { LText("Close") }
            }
        },
        dismissButton = {},
    )
    editing?.let { asset -> AssetDialog(asset, viewModel) { editing = null } }
}

@Composable
private fun AssetRefreshDialog(viewModel: DashboardViewModel, close: () -> Unit) {
    val state by viewModel.state.collectAsState()
    val assets = state.snapshot?.assets.orEmpty().filter { it.isActive }
    var date by remember { mutableStateOf(DateValidation.formatYmd(currentLedgerDate())) }
    var rows by remember(assets) {
        mutableStateOf(assets.map { asset -> AssetRefreshRow(asset, asset.currentValue.toDecimalText(), "") })
    }
    val dateError = DateValidation.validateGuiNotFuture(date)
    val validDate = dateError == null
    val hasInvalidValue = rows.any { row ->
        row.value.isNotBlank() && !MoneyValidation.isNonNegativeMoneyAmount(row.value)
    }
    val canSave = validDate && !hasInvalidValue
    fun saveSnapshots() {
        DateValidation.formatGuiDateToYmd(date)?.let { snapshotDate ->
            viewModel.saveAssetSnapshots(
                rows.map { row -> DashboardAssetSnapshotUpdate(row.asset.id, row.value, row.note) },
                snapshotDate,
            )
            close()
        }
    }
    AlertDialog(
        onDismissRequest = close,
        title = { LText("Refresh assets") },
        text = {
            Column(
                Modifier
                    .height(480.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(close, { if (canSave) saveSnapshots() }),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LText("Fill only assets that need updating. Empty rows will be skipped.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                LedgerDateField(
                    value = date,
                    onValueChange = { date = it },
                    label = "Snapshot date",
                    required = true,
                    allowFuture = false,
                    externalError = dateError,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                Row(Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.xs), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    LText("Asset", Modifier.weight(1.1f), color = MaterialTheme.colorScheme.primary)
                    LText("Current", Modifier.weight(.9f), color = MaterialTheme.colorScheme.primary)
                    LText("Currency", Modifier.weight(.55f), color = MaterialTheme.colorScheme.primary)
                    LText("New value", Modifier.weight(1f), color = MaterialTheme.colorScheme.primary)
                    LText("Note", Modifier.weight(1f), color = MaterialTheme.colorScheme.primary)
                }
                rows.forEachIndexed { index, row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
                        Text(row.asset.name, Modifier.weight(1.1f))
                        Text(row.asset.currentValue.regionAmount(), Modifier.weight(.9f), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(row.asset.currency, Modifier.weight(.55f))
                        OutlinedTextField(
                            value = row.value,
                            onValueChange = { value -> rows = rows.updated(index, row.copy(value = value)) },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                        )
                        OutlinedTextField(
                            value = row.note,
                            onValueChange = { note -> rows = rows.updated(index, row.copy(note = note)) },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                        )
                    }
                }
                if (!validDate) {
                    LErrorText(dateError.ifBlank { "Date is invalid" }, color = MaterialTheme.colorScheme.error)
                }
                if (hasInvalidValue) {
                    LText("Every new value must be zero or greater", color = MaterialTheme.colorScheme.error)
                }
                LText("Invalid values block saving. Empty values are ignored.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        },
        confirmButton = {
            Button(
                onClick = ::saveSnapshots,
                enabled = canSave,
            ) { LText("Save snapshots") }
        },
        dismissButton = { TextButton(onClick = close) { LText("Cancel") } },
    )
}

private fun <T> List<T>.updated(index: Int, value: T): List<T> =
    toMutableList().also { it[index] = value }

@Composable
private fun GoalDialog(viewModel: DashboardViewModel, close: () -> Unit) {
    val initialFocus = rememberInitialFocusRequester()
    var title by remember { mutableStateOf("") }; var target by remember { mutableStateOf("") }; var currency by remember { mutableStateOf("KZT") }; var date by remember { mutableStateOf("") }
    val validTarget = MoneyValidation.isPositiveMoneyAmount(target)
    val validDate = date.isBlank() || DateValidation.formatGuiDateToYmd(date) != null
    val invalid = title.isBlank() || !validTarget || !CurrencyValidation.isValidCurrencyCode(currency) || !validDate
    fun submitGoal() {
        viewModel.createGoal(title, target, currency, DateValidation.formatGuiDateToYmd(date), "")
        close()
    }
    AlertDialog(onDismissRequest = close, title = { LText("Create goal") }, text = { Column(Modifier.formKeyboardNavigation(close, { if (!invalid) submitGoal() }), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field)) {
        OutlinedTextField(title, { title = it }, label = { LText("Title") }, singleLine = true, modifier = Modifier.focusOnOpen(initialFocus))
        OutlinedTextField(target, { target = it }, label = { LText("Target amount") }, singleLine = true)
        OutlinedTextField(currency, { currency = it.uppercase() }, label = { LText("Currency") }, singleLine = true)
        LedgerDateField(
            value = date,
            onValueChange = { date = it },
            label = "Target date",
            modifier = Modifier.fillMaxWidth(.55f),
            required = false,
            allowFuture = true,
            externalError = if (!validDate) "Date must use the selected regional date format" else null,
            showErrorOutline = false,
            showErrorText = false,
        )
        if (title.isBlank()) LText("Title is required", color = MaterialTheme.colorScheme.error)
        if (!validTarget) LText("Target amount must be greater than zero", color = MaterialTheme.colorScheme.error)
        if (currency.length != 3) LText("Currency must contain 3 letters", color = MaterialTheme.colorScheme.error)
        if (!validDate) LText("Date must use the selected regional date format", color = MaterialTheme.colorScheme.error)
    } }, confirmButton = { Button(onClick = ::submitGoal, enabled = !invalid) { LText("Save") } }, dismissButton = { TextButton(onClick = close) { LText("Cancel") } })
}

private fun parseColor(value: String, fallback: Color): Color = parseHexColor(value) ?: fallback
