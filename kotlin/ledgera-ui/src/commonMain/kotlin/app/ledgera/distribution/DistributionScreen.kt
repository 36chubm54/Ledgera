package app.ledgera.distribution

import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.key
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.animation.animateContentSize
import app.ledgera.ui.expanding
import app.ledgera.ui.ExpandArrow
import app.ledgera.ui.Expanding
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import app.ledgera.ui.LedgerTextField
import app.ledgera.ui.FormProblem
import app.ledgera.ui.FormRefusal
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.touchRowHeight
import app.ledgera.ui.SplitRow
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.localization.regionDecimal
import app.ledgera.localization.regionNumber

import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText

import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.EmptyState
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.FormField
import app.ledgera.ui.openFormProperties
import app.ledgera.ui.rememberOpenForm
import app.ledgera.ui.ledgerExpenseColor
import app.ledgera.ui.ledgerIncomeColor
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.LedgeraCard
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.ui.text.style.TextOverflow
import app.ledgera.ui.Caption
import app.ledgera.ui.DestructiveOutlinedButton
import app.ledgera.localization.LocalAppLocalization
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.shape.RoundedCornerShape
import app.ledgera.model.DistributionItem
import app.ledgera.model.DistributionSubitem
import app.ledgera.model.DistributionColumn
import app.ledgera.model.DistributionFrozenRow
import app.ledgera.model.DistributionMonthlyResult
import app.ledgera.validation.MoneyValidation
import app.ledgera.validation.DateValidation
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.LocalShortcutFocusTracker
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.ShortcutInputKind
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.shortcutTextInput
import kotlinx.coroutines.delay

@Composable
fun DistributionScreen(
    viewModel: DistributionViewModel,
    scrollState: ScrollState,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.state.collectAsState()
    var dialog by rememberSaveable(stateSaver = DistributionDialogSaver) { mutableStateOf<DistributionDialog?>(null) }
    val shortcutController = LocalShortcutController.current
    val pendingShortcut by shortcutController.pendingCommand
    val dialogOpen = dialog != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    LaunchedEffect(pendingShortcut, state.selectedItemId, state.selectedSubitemId) {
        when (pendingShortcut) {
            ShortcutCommand.DistributionCreate -> {
                shortcutController.consume(ShortcutCommand.DistributionCreate)
                dialog = DistributionDialog.NewItem
            }
            ShortcutCommand.DistributionEdit -> {
                shortcutController.consume(ShortcutCommand.DistributionEdit)
                val item = state.items.firstOrNull { it.id == state.selectedItemId }
                val subitem = item?.subitems?.firstOrNull { it.id == state.selectedSubitemId }
                val editDialog = subitem?.let { DistributionDialog.EditNode(it.id, true, it.name, it.pct.inputText()) }
                    ?: item?.let { DistributionDialog.EditNode(it.id, false, it.name, it.pct.inputText()) }
                if (editDialog != null) dialog = editDialog else viewModel.reportSelectionRequired()
            }
            ShortcutCommand.DistributionDelete -> {
                shortcutController.consume(ShortcutCommand.DistributionDelete)
                val item = state.items.firstOrNull { it.id == state.selectedItemId }
                val subitem = item?.subitems?.firstOrNull { it.id == state.selectedSubitemId }
                when {
                    subitem != null -> viewModel.deleteSubitem(subitem.id)
                    item != null -> viewModel.deleteItem(item.id)
                    else -> viewModel.reportSelectionRequired()
                }
            }
            else -> Unit
        }
    }
    BoxWithConstraints(modifier.fillMaxSize()) {
        val narrow = maxWidth < 860.dp
        PageScaffold(loading = state.loading, scrollState = if (narrow) scrollState else null, menu = listOf(PageAction("Refresh") { viewModel.refresh() }), toolbar = {
            TextButton(onClick = { viewModel.refresh() }) { LText("Refresh") }
        }) {
            LedgeraCard(Modifier.fillMaxWidth()) {
                Row(Modifier.fillMaxWidth().padding(LedgeraSpacing.card), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
                    LedgerTextField(state.startMonth, viewModel::updateStartMonth, label = { LText("From") }, singleLine = true, modifier = Modifier.weight(1f).shortcutTextInput())
                    LedgerTextField(state.endMonth, viewModel::updateEndMonth, label = { LText("To") }, singleLine = true, modifier = Modifier.weight(1f).shortcutTextInput())
                }
            }
            if (state.loading && state.items.isEmpty() && state.history.isEmpty()) CircularProgressIndicator()
            if (narrow) {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.section)) {
                    // On a phone the structure is as tall as its rows, and the months of the table are cards of the page.
                    val phone = LocalPhoneLayout.current
                    StructurePane(state, viewModel, { dialog = it }, if (phone) Modifier.fillMaxWidth().heightIn(max = 520.dp) else Modifier.fillMaxWidth().height(520.dp))
                    ResultsPane(state, viewModel, if (phone) Modifier.fillMaxWidth() else Modifier.fillMaxWidth().height(650.dp))
                }
            } else Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.section)) {
                StructurePane(state, viewModel, { dialog = it }, Modifier.weight(0.45f).fillMaxHeight())
                ResultsPane(state, viewModel, Modifier.weight(0.55f).fillMaxHeight())
            }
        }
    }
    dialog?.let { DistributionDialogHost(it, viewModel) { dialog = null } }
}

internal sealed class DistributionDialog {
    data object NewItem : DistributionDialog()
    data class NewSubitem(val parentItemId: Long) : DistributionDialog()
    data class EditNode(val id: Long, val subitem: Boolean, val initialName: String, val initialPct: String) : DistributionDialog()
}

private val DistributionDialogSaver = Saver<DistributionDialog?, List<Any>>(
    save = { dialog ->
        when (dialog) {
            null -> null
            DistributionDialog.NewItem -> emptyList()
            is DistributionDialog.NewSubitem -> listOf(dialog.parentItemId)
            is DistributionDialog.EditNode -> listOf(dialog.id, dialog.subitem, dialog.initialName, dialog.initialPct)
        }
    },
    restore = { kept ->
        when (kept.size) {
            0 -> DistributionDialog.NewItem
            1 -> DistributionDialog.NewSubitem(kept[0] as Long)
            else -> DistributionDialog.EditNode(kept[0] as Long, kept[1] as Boolean, kept[2] as String, kept[3] as String)
        }
    },
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun StructurePane(state: DistributionUiState, viewModel: DistributionViewModel, openDialog: (DistributionDialog) -> Unit, modifier: Modifier) {
    val phone = LocalPhoneLayout.current
    LedgeraCard(modifier) {
        Column((if (phone) Modifier.fillMaxWidth() else Modifier.fillMaxSize()).padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            LText("Distribution structure", style = MaterialTheme.typography.titleMedium)
            // Nothing to divide is not a mistake.
            val validation = if (state.items.isEmpty()) emptyList() else state.validation
            if (validation.isEmpty() && state.items.isNotEmpty()) LText("Structure is valid", color = Ledgera.colors.success, style = MaterialTheme.typography.bodySmall)
            validation.forEach { LText(it.message, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
            val groupedItems = state.items
                .groupBy { it.groupKey() }
                .toSortedMap()
            val scroll = rememberScrollState()
            val selectedRow = remember { SelectedRow() }
            LaunchedEffect(state.selectedItemId, state.selectedSubitemId) { selectedRow.show(scroll) }
            Column(Modifier.fillMaxWidth().weight(1f, fill = !phone).onPlaced { selectedRow.viewport = it }.verticalScroll(scroll)) {
                groupedItems.forEach { (group, groupItems) ->
                    key(group) {
                        val open = group !in state.collapsedGroups
                        TextButton(onClick = { viewModel.toggleGroup(group) }) {
                            ExpandArrow(open)
                            // A name given by the person is not translated.
                            Text(if (group == UNGROUPED) LocalAppLocalization.current.text(group) else group, Modifier.padding(start = LedgeraSpacing.xs))
                        }
                        Expanding(open, Modifier.fillMaxWidth(), followsContent = false) {
                            Column { groupItems.forEach { key(it.id) { DistributionItemRows(it, state, viewModel, selectedRow) } } }
                        }
                    }
                }
            }
            val selectedItem = state.items.firstOrNull { it.id == state.selectedItemId }
            val selectedSubitem = selectedItem?.subitems?.firstOrNull { it.id == state.selectedSubitemId }
            WhenEditable {
                FlowRow(
                    Modifier.fillMaxWidth().animateContentSize(expanding()),
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                ) {
                    Button(onClick = { openDialog(DistributionDialog.NewItem) }) { LText("+ Item", maxLines = 1) }
                    // Without a selected row they do nothing, and a phone has no room for that.
                    if (phone && selectedItem == null) return@FlowRow
                    OutlinedButton(
                        onClick = { state.selectedItemId?.let { openDialog(DistributionDialog.NewSubitem(it)) } },
                        enabled = state.selectedItemId != null,
                    ) { LText("+ Subitem", maxLines = 1) }
                    OutlinedButton(
                        onClick = {
                            selectedSubitem?.let { openDialog(DistributionDialog.EditNode(it.id, true, it.name, it.pct.inputText())) }
                                ?: selectedItem?.let { openDialog(DistributionDialog.EditNode(it.id, false, it.name, it.pct.inputText())) }
                        },
                        enabled = selectedItem != null,
                    ) { LText("Edit", maxLines = 1) }
                    DestructiveOutlinedButton(
                        onClick = {
                            if (selectedSubitem != null) {
                                viewModel.deleteSubitem(selectedSubitem.id)
                            } else if (selectedItem != null) {
                                viewModel.deleteItem(selectedItem.id)
                            }
                        },
                        label = "Delete",
                        enabled = selectedItem != null,
                    )
                }
            }
        }
    }
}

/** An item and, under it, its subitems. The gaps are inside of what opens, so they open with it. */
@Composable
private fun DistributionItemRows(item: DistributionItem, state: DistributionUiState, viewModel: DistributionViewModel, selectedRow: SelectedRow) {
    val expanded = "item-${item.id}" in state.expandedIds
    val itemSelected = item.id == state.selectedItemId
    Column {
        val selected = itemSelected && state.selectedSubitemId == null
        Box(Modifier.padding(top = RowGap).then(if (selected) selectedRow.place else Modifier)) {
            DistributionItemRow(item, selected, expanded, viewModel)
        }
        Expanding(expanded && item.subitems.isNotEmpty(), Modifier.fillMaxWidth()) {
            Column {
                item.subitems.forEach { subitem ->
                    key(subitem.id) {
                        val subitemSelected = itemSelected && subitem.id == state.selectedSubitemId
                        Box(Modifier.padding(top = RowGap).then(if (subitemSelected) selectedRow.place else Modifier)) {
                            DistributionSubitemRow(item.id, subitem, subitemSelected, viewModel)
                        }
                    }
                }
            }
        }
    }
}

private val RowGap = 2.dp

/** Scrolls the structure, and not the page around it, to the row the keyboard selects. */
private class SelectedRow {
    var viewport: LayoutCoordinates? = null
    private var row: LayoutCoordinates? = null
    val place = Modifier.onPlaced { row = it }

    suspend fun show(scroll: ScrollState) {
        withFrameNanos { }
        val view = viewport?.takeIf { it.isAttached } ?: return
        val row = row?.takeIf { it.isAttached } ?: return
        val top = view.localPositionOf(row).y
        val below = top + row.size.height - view.size.height
        if (top < 0f) scroll.animateScrollBy(top) else if (below > 0f) scroll.animateScrollBy(below)
    }
}

@Composable
private fun DistributionItemRow(
    item: DistributionItem,
    selected: Boolean,
    expanded: Boolean,
    viewModel: DistributionViewModel,
) {
    val id = "item-${item.id}"
    Row(
        Modifier.fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .background(if (selected) Ledgera.colors.rowMarked else MaterialTheme.colorScheme.surfaceVariant)
            .then(if (selected) Modifier.border(2.dp, MaterialTheme.colorScheme.primary, MaterialTheme.shapes.small) else Modifier)
            .clickable { viewModel.selectItem(item.id) }
            .touchRowHeight()
            .padding(horizontal = LedgeraSpacing.sm, vertical = LedgeraSpacing.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (item.subitems.isNotEmpty()) {
            Box(
                Modifier.width(32.dp).clip(MaterialTheme.shapes.small).clickable { viewModel.toggleExpanded(id) }.touchRowHeight(),
                contentAlignment = Alignment.Center,
            ) { ExpandArrow(expanded) }
        } else {
            Spacer(Modifier.width(32.dp))
        }
        Text(item.name, Modifier.weight(1f))
        Text("${item.pct.regionDecimal()}%")
    }
}

@Composable
private fun DistributionSubitemRow(
    itemId: Long,
    subitem: DistributionSubitem,
    selected: Boolean,
    viewModel: DistributionViewModel,
) {
    Row(
        Modifier.fillMaxWidth().padding(start = 32.dp).clip(MaterialTheme.shapes.small)
            .background(if (selected) Ledgera.colors.rowMarked else MaterialTheme.colorScheme.surfaceVariant.copy(alpha = .55f))
            .then(if (selected) Modifier.border(2.dp, MaterialTheme.colorScheme.primary, MaterialTheme.shapes.small) else Modifier)
            .clickable { viewModel.selectSubitem(itemId, subitem.id) }
            .touchRowHeight()
            .padding(horizontal = LedgeraSpacing.sm, vertical = LedgeraSpacing.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(subitem.name, Modifier.weight(1f))
        Text("${subitem.pct.regionDecimal()}%")
    }
}

@Composable
private fun ResultsPane(state: DistributionUiState, viewModel: DistributionViewModel, modifier: Modifier) {
    val frozen = state.frozenRows.associateBy { it.month }
    val frozenColumns = frozen.mapValues { (_, row) -> row.columnsFor(state.items) }
    val live = state.history.associateBy { it.month }
    val months = (frozen.keys + live.keys).sorted()
    val phone = LocalPhoneLayout.current
    LedgeraCard(modifier) {
        val height = if (phone) Modifier else Modifier.fillMaxHeight()
        Column(height.fillMaxWidth().padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            LText("Distribution table", style = MaterialTheme.typography.titleMedium)
            if (months.isEmpty()) EmptyState("No distribution data for the selected period")
            else {
                val columns = buildList {
                    val columnKeys = mutableSetOf<String>()
                    fun addColumn(column: DistributionColumn) {
                        if (columnKeys.add(column.key)) add(column)
                    }
                    addColumn(DistributionColumn("net_income", "Net income", ""))
                    state.items.forEach { item ->
                        addColumn(DistributionColumn("item_${item.id}", item.name, ""))
                        item.subitems.forEach { addColumn(DistributionColumn("sub_${it.id}", "  ${it.name}", "")) }
                    }
                    months.flatMap { frozenColumns[it].orEmpty() }
                        .filter { it.key != "month" && it.key != "fixed" && it.key != "net_income" }
                        .forEach(::addColumn)
                }
                val cellWidth = 145.dp
                val statusWidth = 150.dp
                val tableWidth = 90.dp + statusWidth + cellWidth * columns.size.toFloat()
                val tableScrollState = rememberScrollState()
                if (!phone) Row(Modifier.fillMaxWidth().horizontalScroll(tableScrollState).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.width(tableWidth), verticalAlignment = Alignment.CenterVertically) {
                        LText("Month", Modifier.width(90.dp))
                        LText("Status", Modifier.width(statusWidth), maxLines = 1, softWrap = false)
                        columns.forEach { column ->
                            if (column.key == "net_income") {
                                LText(column.label, Modifier.width(cellWidth))
                            } else {
                                Text(column.label, Modifier.width(cellWidth))
                            }
                        }
                    }
                }
                val monthRow: @Composable (String) -> Unit = { month ->
                    val frozenRow = frozen[month]
                    val result = live[month]
                    val negative = frozenRow?.isNegative ?: result?.isNegative ?: false
                    val isAuto = frozenRow?.autoFixed == true
                    val rowColor = (if (negative) ledgerExpenseColor() else ledgerIncomeColor()).copy(alpha = .30f)
                    val frozenValues = frozenColumns[month]?.associate { it.key to it.value }
                    val liveValues = buildMap {
                        result?.items?.forEach { item ->
                            put("item_${item.id}", item.amountBase.toDecimalText())
                            item.subitems.forEach { put("sub_${it.id}", it.amountBase.toDecimalText()) }
                        }
                        put("net_income", result?.netIncomeBase?.toDecimalText() ?: "-")
                    }
                    val rowShape = MaterialTheme.shapes.small
                    val status = if (isAuto) "Auto-fixed" else if (frozenRow != null) "Fixed" else "Live"
                    val selection = if (month == state.selectedMonth) Modifier.border(2.dp, MaterialTheme.colorScheme.primary, rowShape) else Modifier
                    val value = { column: DistributionColumn -> ((frozenValues ?: liveValues)[column.key] ?: "-").regionNumber() }
                    if (phone) {
                        Column(
                            Modifier.fillMaxWidth().clip(rowShape).background(rowColor).then(selection)
                                .clickable { viewModel.selectMonth(month) }
                                .padding(LedgeraSpacing.md),
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            SplitRow {
                                Text(
                                    DateValidation.formatYearMonthForDisplay(month),
                                    Modifier.padding(end = LedgeraSpacing.md),
                                    style = MaterialTheme.typography.titleSmall,
                                )
                                LText(status, style = MaterialTheme.typography.bodySmall)
                            }
                            columns.forEach { column ->
                                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
                                    val label = Modifier.weight(1f)
                                    if (column.key == "net_income") LText(column.label, label) else Text(column.label, label)
                                    Text(value(column))
                                }
                            }
                        }
                    } else {
                        Row(
                            Modifier.width(tableWidth).clip(rowShape)
                                .background(rowColor)
                                .then(selection)
                                .clickable { viewModel.selectMonth(month) }
                                .heightIn(min = 44.dp)
                                .padding(horizontal = 8.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(DateValidation.formatYearMonthForDisplay(month), Modifier.width(90.dp))
                            LText(
                                status,
                                Modifier.width(statusWidth).padding(end = LedgeraSpacing.md),
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            columns.forEach { column -> Text(value(column), Modifier.width(cellWidth)) }
                        }
                    }
                }
                if (phone) {
                    months.forEach { month -> monthRow(month) }
                } else {
                    LazyColumn(
                        Modifier
                            .fillMaxWidth()
                            .weight(1f)
                            .horizontalScroll(tableScrollState),
                        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
                    ) {
                        items(months, key = { it }) { month -> monthRow(month) }
                    }
                }
                if (!phone && tableScrollState.maxValue > 0) {
                    Caption("Scroll sideways to see more columns")
                }
                val selectedMonth = state.selectedMonth ?: months.lastOrNull()
                val selectedFrozen = selectedMonth?.let { frozen[it] }
                val selectedAuto = selectedFrozen?.autoFixed == true
                SplitRow(Modifier.padding(top = 4.dp)) {
                    LText(selectedMonth?.let { "Selected month: ${DateValidation.formatYearMonthForDisplay(it)}" } ?: "Select a month")
                    WhenEditable {
                        Button(
                            onClick = { selectedMonth?.let(viewModel::toggleFixed) },
                            enabled = selectedMonth != null && !selectedAuto,
                        ) { LText(if (selectedFrozen == null) "Fix row" else "Unfix row") }
                    }
                }
            }
        }
    }
}

/**
 * The columns of a fixed month under the items of today, found by name: the ids in the stored
 * keys belong to the device that fixed the month. What has no item now keeps a column of its own.
 */
internal fun DistributionFrozenRow.columnsFor(items: List<DistributionItem>): List<DistributionColumn> {
    var parent: DistributionItem? = null
    var parentName = ""
    return columns.map { column ->
        val name = column.label.trim()
        when {
            column.key.startsWith("item_") -> {
                parentName = name
                parent = items.firstOrNull { it.name.trim() == name }
                column.copy(key = parent?.let { "item_${it.id}" } ?: "fixed-item:$name")
            }
            column.key.startsWith("sub_") -> {
                val subitem = parent?.subitems?.firstOrNull { it.name.trim() == name }
                column.copy(key = subitem?.let { "sub_${it.id}" } ?: "fixed-sub:$parentName/$name")
            }
            else -> column
        }
    }
}

private data class DistributionDraft(val name: String, val group: String, val pct: String)

private val DistributionDraftSaver = listSaver<DistributionDraft, String>(
    save = { listOf(it.name, it.group, it.pct) },
    restore = { DistributionDraft(it[0], it[1], it[2]) },
)

private val distributionFields = arrayOf(
    FormField<DistributionDraft>({ it.name }, { into, from -> into.copy(name = from.name) }),
    FormField({ it.group }, { into, from -> into.copy(group = from.group) }),
    FormField({ it.pct }, { into, from -> into.copy(pct = from.pct) }),
)

/** The item or subitem as it is now; null when it is gone. */
private fun DistributionDialog.EditNode.now(state: DistributionUiState): DistributionDraft? =
    if (subitem) {
        state.items.firstNotNullOfOrNull { item -> item.subitems.firstOrNull { it.id == id } }
            ?.let { DistributionDraft(it.name, "", it.pct.inputText()) }
    } else {
        state.items.firstOrNull { it.id == id }?.let { DistributionDraft(it.name, "", it.pct.inputText()) }
    }

@Composable
internal fun DistributionDialogHost(dialog: DistributionDialog, viewModel: DistributionViewModel, close: () -> Unit) {
    val initialFocus = remember(dialog) { FocusRequester() }
    val dialogFocus = remember(dialog) { FocusRequester() }
    val state by viewModel.state.collectAsState()
    DisposableEffect(dialog) { onDispose(viewModel::clearFormError) }
    fun cancel() {
        if (!state.saving) close()
    }
    val edited = dialog as? DistributionDialog.EditNode
    val now = edited?.now(state)
    val form = rememberOpenForm(
        dialog,
        now ?: DistributionDraft(edited?.initialName.orEmpty(), "", edited?.initialPct ?: "0"),
        DistributionDraftSaver,
        *distributionFields,
    )
    val (name, group, pct) = form.draft
    // An empty list is one not read yet; the last item of all goes with its window's save.
    LaunchedEffect(dialog, state.items) {
        if (edited != null && now == null && state.items.isNotEmpty()) {
            close()
            viewModel.reportEntryGone()
        }
    }
    val parsedPct = MoneyValidation.parseFiniteDecimal(pct)
    val percentageOverLimit = parsedPct != null && parsedPct > 100.0
    val percentageInvalid = parsedPct == null || parsedPct < 0.0
    val title = when (dialog) { DistributionDialog.NewItem -> "New item"; is DistributionDialog.NewSubitem -> "New subitem"; is DistributionDialog.EditNode -> "Edit distribution item" }

    fun submit() {
        val safePct = parsedPct ?: return
        if (name.isBlank() || percentageInvalid || percentageOverLimit) return
        when (dialog) {
            DistributionDialog.NewItem -> viewModel.addItem(name, group, safePct, close)
            is DistributionDialog.NewSubitem -> viewModel.addSubitem(dialog.parentItemId, name, safePct, close)
            is DistributionDialog.EditNode -> if (dialog.subitem) {
                viewModel.updateSubitem(dialog.id, name, safePct, close)
            } else {
                viewModel.updateItem(dialog.id, name, safePct, close)
            }
        }
    }

    FormDialog(onDismissRequest = ::cancel, properties = openFormProperties(form.touched), title = { LText(title) }, text = {
        val focusTracker = LocalShortcutFocusTracker.current
        val phone = LocalPhoneLayout.current
        LaunchedEffect(dialog, initialFocus, dialogFocus, focusTracker) {
            if (phone) return@LaunchedEffect
            repeat(40) {
                if (focusTracker.inputKind == ShortcutInputKind.TEXT) return@LaunchedEffect
                runCatching { initialFocus.requestFocus() }
                delay(50)
            }
            runCatching { dialogFocus.requestFocus() }
        }
        Column(
            modifier = Modifier
                .dialogWidth()
                .focusRequester(dialogFocus)
                .focusable()
                .formKeyboardNavigation(onCancel = ::cancel, onConfirm = { submit() }),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (form.changedElsewhere) ChangedElsewhereNotice(form::takeChangedVersion)
            LedgerTextField(
                name,
                { form.draft = form.draft.copy(name = it) },
                label = { LText("Name") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().focusRequester(initialFocus).shortcutTextInput(),
            )
            if (dialog is DistributionDialog.NewItem) {
                LedgerTextField(
                    group,
                    { form.draft = form.draft.copy(group = it) },
                    label = { LText("Group") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().shortcutTextInput(),
                )
            }
            if (dialog is DistributionDialog.NewItem || dialog is DistributionDialog.NewSubitem || dialog is DistributionDialog.EditNode) {
                LedgerTextField(
                    value = pct,
                    onValueChange = { form.draft = form.draft.copy(pct = it) },
                    label = { LText("Percent") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().shortcutTextInput(),
                )
            }
            if (name.isBlank()) {
                FormProblem("Name is required")
            }
            when {
                percentageOverLimit -> LText("Percent cannot be greater than 100", color = MaterialTheme.colorScheme.error)
                pct.isBlank() -> FormProblem("Percent is required")
                percentageInvalid -> LText("Enter a number from 0 to 100", color = MaterialTheme.colorScheme.error)
            }
            FormRefusal(state.formError, form.draft, viewModel::clearFormError)
        }
    }, confirmButton = {
        Button(
            onClick = { submit() },
            enabled = !percentageInvalid && !percentageOverLimit && name.isNotBlank() && !state.saving,
        ) { LText("Save") }
    }, dismissButton = { TextButton(onClick = ::cancel, enabled = !state.saving) { LText("Cancel") } })
}

/** A percent to edit in a field: every digit it has, without the ".0" of a whole one. */
private fun Double.inputText(): String = toString().removeSuffix(".0").regionNumber()
