package app.ledgera.dashboard

import app.ledgera.ui.FormErrors
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.relocation.BringIntoViewRequester
import app.ledgera.ui.Expanding
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.shape.RoundedCornerShape
import app.ledgera.ui.OutlinedButton
import kotlin.math.roundToInt
import androidx.compose.foundation.Canvas
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt
import app.ledgera.localization.regionDecimal
import app.ledgera.ui.LedgerTextField
import app.ledgera.localization.inputText
import app.ledgera.ui.touchRowHeight
import app.ledgera.ui.shrinkToFit
import app.ledgera.ui.FormProblem
import app.ledgera.ui.CapitalCard
import app.ledgera.ui.CapitalPoint
import app.ledgera.ui.chartCardHeight
import app.ledgera.ui.formMaxHeight
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.MissingRatesNotice
import app.ledgera.ui.AdaptiveRow
import app.ledgera.localization.regionAmount

import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.operations.RowFlash
import app.ledgera.operations.flashedColor
import app.ledgera.operations.interruptibleScroll
import app.ledgera.operations.rememberRowFlash
import app.ledgera.operations.revealCentered
import app.ledgera.ui.Caption
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.EmptyState
import app.ledgera.ui.PageAction
import app.ledgera.ui.shownAboveCreateButton
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.SectionCard
import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.FormField
import app.ledgera.ui.formProperties
import app.ledgera.ui.openFormProperties
import app.ledgera.ui.rememberOpenForm
import app.ledgera.ui.wideDialogWidth
import app.ledgera.ui.parseHexColor
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import app.ledgera.ui.MetricTile
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.unit.dp
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardAssetBreakdown
import app.ledgera.model.DashboardCapitalPoint
import app.ledgera.model.DashboardGoal
import app.ledgera.model.DashboardSnapshot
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

/** Gap between donut segments, so neighbouring categories read apart without rounded caps. */

private sealed class DashboardDialog {
    data object CreateAsset : DashboardDialog()
    data object RefreshAssets : DashboardDialog()
    data class EditAsset(val asset: DashboardAsset) : DashboardDialog()
    data class DeactivateAsset(val asset: DashboardAsset) : DashboardDialog()
    data class DeleteAsset(val asset: DashboardAsset) : DashboardDialog()
    data class DeleteGoal(val goal: DashboardGoal) : DashboardDialog()
    data object CreateGoal : DashboardDialog()
    data class EditGoal(val goal: DashboardGoal) : DashboardDialog()

    /** [EditAsset] that was open when Android ended the app, until the assets are read. */
    data class ReopenAsset(val assetId: Long) : DashboardDialog()

    /** The same for [EditGoal]. */
    data class ReopenGoal(val goalId: Long) : DashboardDialog()

    /** Another device deleted what the window is about. */
    fun isGone(snapshot: DashboardSnapshot): Boolean {
        val assetId = when (this) {
            is EditAsset -> asset.id
            is DeactivateAsset -> asset.id
            is DeleteAsset -> asset.id
            is DeleteGoal -> return snapshot.goals.none { it.id == goal.id }
            is EditGoal -> return snapshot.goals.none { it.id == goal.id }
            is ReopenGoal -> return snapshot.goals.none { it.id == goalId }
            is ReopenAsset -> assetId
            CreateAsset, RefreshAssets, CreateGoal -> return false
        }
        return snapshot.assets.none { it.id == assetId }
    }
}

private const val GOAL_KEY = "goal:"

/** The forms come back after Android ended the app; a question whether to delete something does not. */
private val DashboardDialogSaver = Saver<DashboardDialog?, Any>(
    save = { dialog ->
        when (dialog) {
            DashboardDialog.CreateAsset -> "asset"
            DashboardDialog.RefreshAssets -> "refresh"
            DashboardDialog.CreateGoal -> "goal"
            is DashboardDialog.EditAsset -> dialog.asset.id
            is DashboardDialog.ReopenAsset -> dialog.assetId
            is DashboardDialog.EditGoal -> GOAL_KEY + dialog.goal.id
            is DashboardDialog.ReopenGoal -> GOAL_KEY + dialog.goalId
            else -> null
        }
    },
    restore = { kept ->
        when (kept) {
            "asset" -> DashboardDialog.CreateAsset
            "refresh" -> DashboardDialog.RefreshAssets
            "goal" -> DashboardDialog.CreateGoal
            is String -> kept.removePrefix(GOAL_KEY).toLongOrNull()?.let(DashboardDialog::ReopenGoal)
            else -> (kept as? Long)?.let(DashboardDialog::ReopenAsset)
        }
    },
)

private data class TypedSnapshot(val value: String, val note: String)

private class AssetRefreshRow(val asset: DashboardAsset, val snapshot: TypedSnapshot) {
    val value get() = snapshot.value
    val note get() = snapshot.note
}

private fun DashboardAsset.asShown() = TypedSnapshot(currentValue.inputText(), "")

@Composable
fun DashboardScreen(
    viewModel: DashboardViewModel,
    scrollState: ScrollState,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.state.collectAsState()
    var dialog by rememberSaveable(stateSaver = DashboardDialogSaver) { mutableStateOf<DashboardDialog?>(null) }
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
                val snapshot = state.snapshot
                (snapshot?.assets?.firstOrNull { it.id == state.selectedAssetId }?.let(DashboardDialog::EditAsset)
                    ?: snapshot?.goals?.firstOrNull { it.id == state.selectedGoalId }?.let(DashboardDialog::EditGoal))
                    ?.let { dialog = it }
            }
            ShortcutCommand.DashboardDelete -> {
                shortcutController.consume(ShortcutCommand.DashboardDelete)
                val snapshot = state.snapshot
                dialog = snapshot?.assets?.firstOrNull { it.id == state.selectedAssetId }?.let { DashboardDialog.DeleteAsset(it) }
                    ?: snapshot?.goals?.firstOrNull { it.id == state.selectedGoalId }?.let { DashboardDialog.DeleteGoal(it) }
            }
            else -> Unit
        }
    }
    val rows = remember { DashboardRowPlaces() }
    val flash = rememberRowFlash(state.highlight, viewModel::highlightShown) { row ->
        val page = rows.page ?: return@rememberRowFlash
        val place = rows.places[row] ?: return@rememberRowFlash
        interruptibleScroll { scrollState.revealCentered(page, place) }
    }
    BoxWithConstraints(modifier.fillMaxSize().onPlaced { rows.page = it }) {
        val isWideLayout = maxWidth >= 900.dp
        PageScaffold(
            loading = state.loading,
            error = state.error,
            scrollState = scrollState,
            create = if (LocalViewOnly.current) emptyList() else listOf(
                PageAction("Create goal") { dialog = DashboardDialog.CreateGoal },
                PageAction("Create asset") { dialog = DashboardDialog.CreateAsset },
            ),
            menu = if (LocalViewOnly.current) emptyList() else listOf(
                PageAction("Refresh assets", enabled = state.snapshot != null) { dialog = DashboardDialog.RefreshAssets },
            ),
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
                    DashboardCapital(snapshot.capital)
                    AssetStructureCard(snapshot.assetBreakdown, state.selectedCategory, besideChart = false, viewModel::selectCategory)
                } else {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.section)) {
                        Box(Modifier.weight(1.25f)) { DashboardCapital(snapshot.capital) }
                        Box(Modifier.weight(.75f)) { AssetStructureCard(snapshot.assetBreakdown, state.selectedCategory, besideChart = true, viewModel::selectCategory) }
                    }
                }
                GoalsCard(
                    snapshot,
                    state.selectedGoalId,
                    viewModel,
                    flash,
                    rows,
                    onEdit = { goal -> dialog = DashboardDialog.EditGoal(goal) },
                    onDelete = { goal -> dialog = DashboardDialog.DeleteGoal(goal) },
                    Modifier.fillMaxWidth(),
                )
                AssetsCard(
                    snapshot.assets,
                    state.selectedAssetId,
                    state.selectedCategory,
                    viewModel,
                    flash,
                    rows,
                    onCreate = { dialog = DashboardDialog.CreateAsset },
                    onEdit = { asset -> dialog = DashboardDialog.EditAsset(asset) },
                    onDeactivate = { asset -> dialog = DashboardDialog.DeactivateAsset(asset) },
                    onDelete = { asset -> dialog = DashboardDialog.DeleteAsset(asset) },
                    onRefresh = { dialog = DashboardDialog.RefreshAssets },
                )
            }
        }
    }
    val snapshotNow = state.snapshot
    LaunchedEffect(dialog, snapshotNow) {
        if (snapshotNow != null && dialog?.isGone(snapshotNow) == true) {
            dialog = null
            viewModel.reportEntryGone()
            return@LaunchedEffect
        }
        (dialog as? DashboardDialog.ReopenAsset)?.let { reopened ->
            snapshotNow?.assets?.firstOrNull { it.id == reopened.assetId }?.let { dialog = DashboardDialog.EditAsset(it) }
        }
        (dialog as? DashboardDialog.ReopenGoal)?.let { reopened ->
            snapshotNow?.goals?.firstOrNull { it.id == reopened.goalId }?.let { dialog = DashboardDialog.EditGoal(it) }
        }
    }
    dialog?.takeIf { snapshotNow != null || !state.loading }?.let {
        DashboardDialogHost(
            dialog = it,
            goals = state.snapshot?.goals.orEmpty(),
            viewModel = viewModel,
            close = { dialog = null },
        )
    }
}

/** Where the page and its asset and goal rows are, to scroll a new one into view. */
private class DashboardRowPlaces {
    var page: LayoutCoordinates? = null
    val places = mutableMapOf<DashboardRow, LayoutCoordinates>()
}

private fun Modifier.placeOf(row: DashboardRow, rows: DashboardRowPlaces): Modifier = onPlaced { rows.places[row] = it }

private val OverviewOneLineMinWidth = 600.dp

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SummaryCard(snapshot: app.ledgera.model.DashboardSnapshot) {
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
            MissingRatesNotice(snapshot.missingRates)
    }
}

@Composable
private fun DashboardCapital(points: List<DashboardCapitalPoint>) = CapitalCard(
    points.map { CapitalPoint(it.month, it.balanceBase) },
    caption = "Current capital based on wallets and tracked assets",
)

/**
 * The place decides the look, never the number of categories: beside the capital chart ([besideChart]) the card is as
 * tall as the chart and a ring fills it; under the chart, on a phone or in a narrow window, a bar saves the height.
 */
@Composable
private fun AssetStructureCard(rows: List<DashboardAssetBreakdown>, selected: String?, besideChart: Boolean, onSelected: (String?) -> Unit) {
    SectionCard("Asset structure", if (besideChart) Modifier.height(chartCardHeight()) else Modifier, contentSpacing = LedgeraSpacing.xs) {
        Caption("Active assets by category")
        if (rows.isEmpty()) return@SectionCard EmptyState("No active assets")
        val shares = assetShares(rows.map { it.amountBase.minor })
        if (besideChart) {
            Row(Modifier.fillMaxWidth().weight(1f), verticalAlignment = Alignment.CenterVertically) {
                AssetDonut(rows, selected, onSelected, Modifier.size(192.dp))
                Column(Modifier.weight(1f).padding(start = LedgeraSpacing.md), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
                    rows.forEachIndexed { index, row -> AssetStructureRow(row, shares[index], selected, onSelected, underName = true) }
                }
            }
        } else {
            AssetShareBar(rows, shares, selected, onSelected)
            rows.forEachIndexed { index, row -> AssetStructureRow(row, shares[index], selected, onSelected) }
        }
    }
}

/** The part of the whole each amount makes, 0 to 1. */
internal fun assetShares(amounts: List<Long>): List<Double> {
    val total = amounts.sumOf { it.toDouble() }
    return amounts.map { if (total > 0.0) it / total else 0.0 }
}

/** "62.4%", "100%"; a part too small for a tenth of a percent does not read as nothing. */
internal fun shareText(share: Double): String {
    val tenths = (share * 1000).roundToInt()
    return when {
        share > 0.0 && tenths == 0 -> "<${0.1.regionDecimal(1)}%"
        tenths % 10 == 0 -> "${tenths / 10}%"
        else -> "${(tenths / 10.0).regionDecimal(1)}%"
    }
}

/** A category of assets: its name and share, and its amount at the far edge. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AssetStructureRow(
    row: DashboardAssetBreakdown,
    share: Double,
    selected: String?,
    onSelected: (String?) -> Unit,
    /** Beside the ring there is seldom room for both, so there every amount goes under its name. */
    underName: Boolean = false,
) {
    val amount = @Composable { Text(row.amountBase.regionAmount(), Modifier.shrinkToFit(), maxLines = 1, softWrap = false) }
    // The name keeps whole: where the amount does not fit beside it, the amount goes under it.
    AdaptiveRow(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .clickable { onSelected(if (selected == row.label) null else row.label) }
            .touchRowHeight(),
        spacing = LedgeraSpacing.sm,
        lineSpacing = 0.dp,
        leading = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                Box(Modifier.size(8.dp).background(parseColor(row.color, MaterialTheme.colorScheme.outline), CircleShape))
                Column {
                    // With large text the share goes under the name instead of being cut by the amount.
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        Text(LocalAppLocalization.current.text(row.label).replaceFirstChar { it.uppercase() })
                        Text(shareText(share), color = Ledgera.colors.muted, maxLines = 1, softWrap = false)
                    }
                    if (underName) amount()
                }
            }
        },
        trailing = { if (!underName) amount() },
    )
}

/** The assets as one bar divided between the categories. The rows under it say and do the same for the keyboard and TalkBack. */
@Composable
private fun AssetShareBar(rows: List<DashboardAssetBreakdown>, shares: List<Double>, selected: String?, onSelected: (String?) -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(48.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        rows.forEachIndexed { index, row ->
            if (shares[index] <= 0.0) return@forEachIndexed
            val isSelected = selected == row.label
            Box(
                Modifier
                    // A small part stays wide enough to be seen.
                    .weight(shares[index].coerceAtLeast(MinShareShown).toFloat())
                    .fillMaxHeight()
                    .pointerInput(row.label, isSelected) { detectTapGestures { onSelected(if (isSelected) null else row.label) } },
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(if (isSelected) 24.dp else 16.dp)
                        .background(parseColor(row.color, MaterialTheme.colorScheme.outline), RoundedCornerShape(4.dp)),
                )
            }
        }
    }
}

private const val MinShareShown = .02

private const val DonutGapDegrees = 1.5f

@Composable
private fun AssetDonut(rows: List<DashboardAssetBreakdown>, selected: String?, onSelected: (String?) -> Unit, modifier: Modifier) {
    val fallbackColor = MaterialTheme.colorScheme.outline
    val total = rows.sumOf { it.amountBase.toDouble() }.coerceAtLeast(1.0)
    // A single part closes the ring.
    val gap = if (rows.size > 1) DonutGapDegrees else 0f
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
        val width = 16.dp.toPx()
        // The line is drawn on both sides of its circle: without this half of it lies outside the ring's place.
        val ring = size.minDimension - width
        rows.forEach { row ->
            val sweep = (row.amountBase.toDouble() / total * 360.0).toFloat()
            val offset = if (selected == row.label) 8f else 0f
            val radians = Math.toRadians((start + sweep / 2f).toDouble())
            val shift = Offset(cos(radians).toFloat() * offset, sin(radians).toFloat() * offset)
            drawArc(
                color = parseColor(row.color, fallbackColor),
                startAngle = start,
                sweepAngle = (sweep - gap).coerceAtLeast(0f),
                useCenter = false,
                style = Stroke(width, cap = StrokeCap.Butt),
                size = Size(ring, ring),
                topLeft = Offset((size.width - ring) / 2f, (size.height - ring) / 2f) + shift,
            )
            start += sweep
        }
    }
}

@Composable
private fun GoalsCard(snapshot: DashboardSnapshot, selectedId: Long?, viewModel: DashboardViewModel, flash: RowFlash<DashboardRow>, rows: DashboardRowPlaces, onEdit: (DashboardGoal) -> Unit, onDelete: (DashboardGoal) -> Unit, modifier: Modifier) {
    val goals = snapshot.goals
    SectionCard("Goals", modifier, contentSpacing = LedgeraSpacing.xs) {
            if (goals.isEmpty()) EmptyState("Goals have not been added")
            val phone = LocalPhoneLayout.current
            goals.forEach { goal ->
                val row = DashboardRow.Goal(goal.id)
                val target = goal.targetAmount.minor.toDouble().coerceAtLeast(1.0)
                val progress = (goal.currentAmount.minor / target).toFloat().coerceIn(0f, 1f)
                // Row actions show on the selected goal only; their space stays reserved so the row does not shift.
                // A phone opens them on a line of their own.
                val actionsShown = selectedId == goal.id
                val enabled = actionsShown || phone
                val actions: @Composable () -> Unit = {
                    WhenEditable {
                        FlowRow(Modifier.alpha(if (enabled) 1f else 0f)) {
                            TextButton(onClick = { onEdit(goal) }, enabled = enabled) { LText("Edit") }
                            if (!goal.isCompleted) {
                                TextButton(onClick = { viewModel.setGoalCompleted(goal.id, true) }, enabled = enabled) { LText("Complete") }
                            }
                            TextButton(
                                onClick = { onDelete(goal) },
                                enabled = enabled,
                                colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                            ) { LText("Delete") }
                        }
                    }
                }
                Column(Modifier.placeOf(row, rows).fillMaxWidth().clip(MaterialTheme.shapes.small).background(flashedColor(if (selectedId == goal.id) Ledgera.colors.rowMarked else Color.Transparent, flash.of(row))).clickable { if (phone && selectedId == goal.id) viewModel.clearSelection() else viewModel.selectGoal(goal.id) }.padding(LedgeraSpacing.sm)) {
                    AdaptiveRow(
                        Modifier.fillMaxWidth(),
                        spacing = LedgeraSpacing.md,
                        leading = {
                            Column(Modifier.fillMaxWidth()) {
                                Text(goal.title, style = MaterialTheme.typography.titleSmall)
                                LinearProgressIndicator({ progress }, Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.xs))
                                Text("${goal.currentAmount.regionAmount()} / ${goal.targetAmount.regionAmount()} ${goal.currency} (${(progress * 100).toInt()}%)", color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
                                GoalSources(goal, snapshot)
                            }
                        },
                        trailing = {
                            // With large text the buttons go under the date instead of breaking their words.
                            FlowRow(itemVerticalAlignment = Alignment.CenterVertically) {
                                LText(
                                    when {
                                        goal.isCompleted -> "Completed"
                                        goal.currentAmount.minor >= goal.targetAmount.minor -> "Reached"
                                        else -> goal.targetDate?.let(DateValidation::formatForDisplay) ?: "No date"
                                    },
                                    color = Ledgera.colors.muted,
                                    maxLines = 1,
                                )
                                if (!phone) actions()
                            }
                        },
                    )
                    if (phone) Expanding(actionsShown) { actions() }
                }
            }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AssetsCard(
    assets: List<DashboardAsset>,
    selectedId: Long?,
    category: String?,
    viewModel: DashboardViewModel,
    flash: RowFlash<DashboardRow>,
    rows: DashboardRowPlaces,
    onCreate: () -> Unit,
    onEdit: (DashboardAsset) -> Unit,
    onDeactivate: (DashboardAsset) -> Unit,
    onDelete: (DashboardAsset) -> Unit,
    onRefresh: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    val selected = assets.firstOrNull { it.id == selectedId }
    val phone = LocalPhoneLayout.current
    val actions: @Composable (DashboardAsset?) -> Unit = { selected ->
        WhenEditable {
            OutlinedButton(onClick = { selected?.let(onEdit) }, enabled = selected != null) { LText("Edit") }
            OutlinedButton(
                onClick = { selected?.let { if (it.isActive) onDeactivate(it) else viewModel.activateAsset(it.id) } },
                enabled = selected != null,
            ) {
                LText(if (selected?.isActive == true) "Deactivate" else "Activate")
            }
            TextButton(
                onClick = { selected?.let(onDelete) },
                enabled = selected != null,
                colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
            ) { LText("Delete") }
        }
    }
    // A phone keeps them under the selected asset: over the list they took room while nothing was selected.
    SectionCard("Assets", contentSpacing = LedgeraSpacing.xs, actions = if (phone) null else ({ actions(selected) })) {
            Caption("Review current values, status, and snapshot details for tracked assets")
            if (assets.isEmpty()) EmptyState("No assets yet. Add a deposit, a home or a car to count it in your net worth.")
            val visibleAssets = assets.filter { it.shownIn(category) }
            visibleAssets.forEach { asset ->
                val row = DashboardRow.Asset(asset.id)
                Column {
                    AdaptiveRow(
                        Modifier.placeOf(row, rows).fillMaxWidth().clip(MaterialTheme.shapes.small).background(flashedColor(if (selectedId == asset.id) Ledgera.colors.rowMarked else Color.Transparent, flash.of(row))).clickable { if (phone && selectedId == asset.id) viewModel.clearSelection() else viewModel.selectAsset(asset) }.touchRowHeight().padding(LedgeraSpacing.sm),
                        leading = { Text(asset.name, style = MaterialTheme.typography.titleSmall) },
                        trailing = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("${asset.currentValue.regionAmount()} ${asset.currency}")
                                LText(if (asset.isActive) "Active" else "Inactive", Modifier.padding(start = LedgeraSpacing.md), color = if (asset.isActive) Ledgera.colors.success else Ledgera.colors.muted)
                            }
                        },
                    )
                    Expanding(selectedId == asset.id, Modifier.fillMaxWidth()) {
                        Column((if (phone) Modifier.shownAboveCreateButton() else Modifier).padding(start = LedgeraSpacing.sm, top = LedgeraSpacing.xs, bottom = LedgeraSpacing.xs), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxs)) {
                            Text(asset.note.ifBlank { localization.text("No note") }, color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
                            Caption("Latest snapshot: ${asset.currentSnapshotDate?.let(DateValidation::formatForDisplay) ?: localization.text("No snapshot")}")
                            if (phone) FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action)) { actions(asset) }
                        }
                    }
                }
            }
    }
}

@Composable
private fun DashboardDialogHost(
    dialog: DashboardDialog,
    goals: List<DashboardGoal>,
    viewModel: DashboardViewModel,
    close: () -> Unit,
) {
    val state by viewModel.state.collectAsState()
    DisposableEffect(dialog) { onDispose(viewModel::clearFormError) }
    when (dialog) {
        DashboardDialog.CreateAsset -> AssetDialog(null, viewModel, close)
        DashboardDialog.RefreshAssets -> AssetRefreshDialog(viewModel, close)
        is DashboardDialog.EditAsset -> AssetDialog(dialog.asset, viewModel, close)
        is DashboardDialog.DeactivateAsset -> DeactivateAssetDialog(
            dialog.asset,
            goalsLosingProgress(dialog.asset, goals),
            onConfirm = { day -> viewModel.deactivateAsset(dialog.asset.id, day, close) },
            onCancel = close,
            saving = state.saving,
            error = state.formError,
        )
        is DashboardDialog.DeleteAsset -> DeleteAssetDialog(
            dialog.asset,
            goalsLosingProgress(dialog.asset, goals),
            onDelete = { day -> viewModel.deleteAsset(dialog.asset.id, day, close) },
            onErase = { viewModel.eraseAsset(dialog.asset.id, close) },
            onCancel = close,
            saving = state.saving,
            error = state.formError,
        )
        is DashboardDialog.DeleteGoal -> ConfirmDeleteDialog(
            title = "Delete goal?",
            message = "The goal \"${dialog.goal.title}\" will be deleted, on synced devices too. This cannot be undone.",
            onConfirm = { viewModel.deleteGoal(dialog.goal.id, close) },
            onDismiss = close,
            submitting = state.saving,
            error = state.formError,
        )
        DashboardDialog.CreateGoal -> GoalDialog(null, viewModel, close)
        is DashboardDialog.EditGoal -> GoalDialog(dialog.goal, viewModel, close)
        is DashboardDialog.ReopenAsset, is DashboardDialog.ReopenGoal -> Unit
    }
}

/**
 * Why the ledger refused to save the open form, until its [input] changes. A long form scrolls to it: the
 * form is still open after Save, and the reason must not wait under the edge of the screen.
 */
@Composable
internal fun SaveRefusal(viewModel: DashboardViewModel, input: Any?) {
    val state by viewModel.state.collectAsState()
    var refused by remember { mutableStateOf(input) }
    LaunchedEffect(input) {
        if (input != refused) viewModel.clearFormError()
        refused = input
    }
    val error = state.formError ?: return
    val place = remember { BringIntoViewRequester() }
    LaunchedEffect(error) {
        // It has no place before the first frame.
        withFrameNanos { }
        place.bringIntoView()
    }
    Box(Modifier.bringIntoViewRequester(place)) { FormErrors(error) }
}

private data class AssetDraft(
    val name: String,
    val category: String,
    val currency: String,
    val value: String,
    val date: String,
    val note: String,
)

private val assetFields = arrayOf(
    FormField<AssetDraft>({ it.name }, { into, from -> into.copy(name = from.name) }),
    FormField({ it.category }, { into, from -> into.copy(category = from.category) }),
    // A value belongs to its day and its currency.
    FormField(
        { Triple(it.value, it.date, it.currency) },
        { into, from -> into.copy(value = from.value, date = from.date, currency = from.currency) },
    ),
    FormField({ it.note }, { into, from -> into.copy(note = from.note) }),
)

private val AssetDraftSaver = listSaver<AssetDraft, String>(
    save = { listOf(it.name, it.category, it.currency, it.value, it.date, it.note) },
    restore = { AssetDraft(it[0], it[1], it[2], it[3], it[4], it[5]) },
)

private val TypedSnapshotsSaver = Saver<Map<Long, TypedSnapshot>, Map<Long, List<String>>>(
    save = { typed -> typed.mapValues { (_, row) -> listOf(row.value, row.note) } },
    restore = { kept -> kept.mapValues { (_, row) -> TypedSnapshot(row[0], row[1]) } },
)

private fun DashboardAsset.toDraft() =
    AssetDraft(name, category, currency, currentValue.inputText(), currentSnapshotDate.orEmpty(), note)

@Composable
internal fun AssetDialog(asset: DashboardAsset?, viewModel: DashboardViewModel, close: () -> Unit) {
    val state by viewModel.state.collectAsState()
    fun cancel() {
        if (!state.saving) close()
    }
    val now = asset?.let { opened -> state.snapshot?.assets?.firstOrNull { it.id == opened.id } ?: opened }
    val baseCurrency = state.snapshot?.baseCurrency.orEmpty()
    val form = rememberOpenForm(asset?.id, now?.toDraft() ?: AssetDraft("", "bank", baseCurrency, "0", "", ""), AssetDraftSaver, *assetFields)
    val (name, category, currency, value, date, note) = form.draft
    val initialFocus = rememberInitialFocusRequester()
    val validValue = MoneyValidation.isNonNegativeMoneyAmount(value)
    val validCurrency = CurrencyValidation.isValidCurrencyCode(currency)
    val dateError = DateValidation.validateGuiNotFuture(date)
    val validDate = dateError == null
    val invalid = name.isBlank() || !validCurrency || !validValue || !validDate
    val validationMessages = buildList {
        if (name.isBlank()) add("Name is required")
        if (!validCurrency) add("Currency must contain 3 letters")
        if (!validValue) add("Value must be zero or greater")
        if (date.isBlank()) add("Date is required") else if (dateError != null) add(dateError)
    }
    fun submitAsset() {
        DateValidation.formatGuiDateToYmd(date)?.let { snapshotDate ->
            if (asset == null) {
                viewModel.createAsset(name, category, currency, value, snapshotDate, note, close)
            } else {
                viewModel.updateAsset(asset.id, name, category, currency, value, snapshotDate, note, close)
            }
        }
    }
    FormDialog(
        onDismissRequest = ::cancel,
        properties = openFormProperties(form.touched),
        title = { LText(if (asset == null) "Create asset" else "Edit asset") },
        text = {
            Column(
                modifier = Modifier.dialogWidth().verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(::cancel, { if (!invalid) submitAsset() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                if (form.changedElsewhere) ChangedElsewhereNotice(form::takeChangedVersion)
                LedgerTextField(name, { form.draft = form.draft.copy(name = it) }, label = { LText("Name") }, singleLine = true, modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus))
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                ) {
                    listOf("bank", "crypto", "cash", "other").forEach { option ->
                        FilterChip(category == option, { form.draft = form.draft.copy(category = option) }, label = { LText(option) })
                    }
                }
                LedgerTextField(currency, { form.draft = form.draft.copy(currency = it.uppercase()) }, label = { LText("Currency") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(value, { form.draft = form.draft.copy(value = it) }, label = { LText("Value") }, keyboardOptions = AmountKeyboard, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerDateField(
                    value = date,
                    onValueChange = { form.draft = form.draft.copy(date = it) },
                    label = "Snapshot date",
                    modifier = Modifier.fillMaxWidth(),
                    required = true,
                    allowFuture = false,
                    externalError = dateError,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                LedgerTextField(note, { form.draft = form.draft.copy(note = it) }, label = { LText("Note") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                validationMessages.forEach { FormProblem(it) }
                SaveRefusal(viewModel, form.draft)
            }
        },
        confirmButton = {
            Button(
                onClick = ::submitAsset,
                enabled = !invalid && !state.saving,
            ) { LText("Save") }
        },
        dismissButton = { TextButton(onClick = ::cancel, enabled = !state.saving) { LText("Cancel") } },
    )
}

@Composable
internal fun AssetRefreshDialog(viewModel: DashboardViewModel, close: () -> Unit) {
    val state by viewModel.state.collectAsState()
    fun cancel() {
        if (!state.saving) close()
    }
    val assets = state.snapshot?.assets.orEmpty().filter { it.isActive }
    var date by rememberSaveable { mutableStateOf(DateValidation.formatYmd(currentLedgerDate())) }
    // By asset, apart from the list: it is read again when a sync brings something, and what was
    // typed must outlive that. A row nobody touched shows the new value.
    var typed by rememberSaveable(stateSaver = TypedSnapshotsSaver) { mutableStateOf(emptyMap<Long, TypedSnapshot>()) }
    val rows = assets.map { asset -> AssetRefreshRow(asset, typed[asset.id] ?: asset.asShown()) }
    fun type(asset: DashboardAsset, snapshot: TypedSnapshot) {
        typed = if (snapshot == asset.asShown()) typed - asset.id else typed + (asset.id to snapshot)
    }
    val dateError = DateValidation.validateGuiNotFuture(date)
    val validDate = dateError == null
    val hasInvalidValue = rows.any { row ->
        row.value.isNotBlank() && !MoneyValidation.isNonNegativeMoneyAmount(row.value)
    }
    val canSave = validDate && !hasInvalidValue && typed.values.any { it.value.isNotBlank() }
    fun saveSnapshots() {
        DateValidation.formatGuiDateToYmd(date)?.let { snapshotDate ->
            // Only what was typed: an untouched row saved as of today would replace, on every
            // device, a value entered on another one that has not come here yet.
            viewModel.saveAssetSnapshots(
                typed.map { (id, row) -> DashboardAssetSnapshotUpdate(id, row.value, row.note) },
                snapshotDate,
                close,
            )
        }
    }
    FormDialog(
        onDismissRequest = ::cancel,
        properties = formProperties(date, typed),
        title = { LText("Refresh assets") },
        text = {
            Column(
                Modifier
                    .wideDialogWidth()
                    .formMaxHeight(480.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(::cancel, { if (canSave) saveSnapshots() }),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LText("Fill only assets that need updating. Empty rows will be skipped.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                LedgerDateField(
                    value = date,
                    onValueChange = { date = it },
                    label = "Snapshot date",
                    modifier = Modifier.fillMaxWidth(),
                    required = true,
                    allowFuture = false,
                    externalError = dateError,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    LText("Asset", Modifier.weight(1.1f), color = MaterialTheme.colorScheme.primary)
                    LText("Current", Modifier.weight(.9f), color = MaterialTheme.colorScheme.primary)
                    LText("Currency", Modifier.weight(.75f), color = MaterialTheme.colorScheme.primary)
                    LText("New value", Modifier.weight(1f), color = MaterialTheme.colorScheme.primary)
                    LText("Note", Modifier.weight(1f), color = MaterialTheme.colorScheme.primary)
                }
                rows.forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
                        Text(row.asset.name, Modifier.weight(1.1f))
                        Text(row.asset.currentValue.regionAmount(), Modifier.weight(.9f), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(row.asset.currency, Modifier.weight(.75f))
                        LedgerTextField(
                            value = row.value,
                            onValueChange = { value -> type(row.asset, row.snapshot.copy(value = value)) },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                        )
                        LedgerTextField(
                            value = row.note,
                            onValueChange = { note -> type(row.asset, row.snapshot.copy(note = note)) },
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
                SaveRefusal(viewModel, date to typed)
            }
        },
        confirmButton = {
            Button(
                onClick = ::saveSnapshots,
                enabled = canSave && !state.saving,
            ) { LText("Save snapshots") }
        },
        dismissButton = { TextButton(onClick = ::cancel, enabled = !state.saving) { LText("Cancel") } },
    )
}

private fun parseColor(value: String, fallback: Color): Color = parseHexColor(value) ?: fallback
