package app.ledgera.operations

import app.ledgera.ui.ChipRow
import app.ledgera.ui.LocalTouchHints
import app.ledgera.ui.chosenFileLabel
import app.ledgera.ui.SaveTarget
import app.ledgera.ui.formMaxHeight
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.localization.regionAmount
import app.ledgera.localization.RegionFormatRuntime

import app.ledgera.localization.LText
import app.ledgera.localization.regionNumber
import app.ledgera.localization.systemDisplayName
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.LImportRowError
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.Caption
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.DestructiveButton
import app.ledgera.ui.EmptyState
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.formProperties
import app.ledgera.ui.openFormProperties
import app.ledgera.ui.ledgerExpenseColor
import app.ledgera.ui.ledgerIncomeColor
import app.ledgera.ui.MoreActionsButton
import app.ledgera.ui.OverdraftWarning
import app.ledgera.ui.LinkText
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.createButtonPadding
import app.ledgera.ui.SectionCard
import app.ledgera.ui.dialogWidth
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.material3.CardDefaults
import androidx.compose.runtime.produceState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.CurrencyTransferRequest
import app.ledgera.model.CurrencyTransferQuote
import app.ledgera.model.OperationDraft
import app.ledgera.model.OperationImportResult
import app.ledgera.model.TransferDraft
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.ui.AutocompleteTextField
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.TagAutocompleteField
import app.ledgera.ui.WalletBadge
import app.ledgera.ui.WalletSparkline
import app.ledgera.ui.tagContentColorFor
import app.ledgera.ui.toComposeTagColor
import app.ledgera.shell.PlaceScroll
import app.ledgera.shell.rememberPlaceListState
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.InitialFocusRequester

interface OperationsFileActions {
    /** Asks for a file; without one [onChosen] is not called. On Android the answer comes later. */
    fun openImportPath(onChosen: (path: String) -> Unit)
    fun saveExportPath(onChosen: (SaveTarget) -> Unit)
}

/** Below this width the journal moves under the wallets instead of beside them. */
private val OperationsNarrowWidth = 760.dp
private val OperationsNarrowWalletsMaxHeight = 480.dp
private val OperationsNarrowJournalHeight = 640.dp

/** On a phone the wallets and the filters are rows of the same list as the journal. */
private const val PHONE_ITEMS_BEFORE_JOURNAL = 2

object NoOperationsFileActions : OperationsFileActions {
    override fun openImportPath(onChosen: (path: String) -> Unit) = Unit
    override fun saveExportPath(onChosen: (SaveTarget) -> Unit) = Unit
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun OperationsScreen(
    viewModel: OperationsViewModel,
    scroll: PlaceScroll,
    /** The key of the debt and the operation whose link was followed. */
    onOpenDebt: (String, Long?) -> Unit,
    onOpenTemplate: (String, Long?) -> Unit,
    modifier: Modifier = Modifier,
    fileActions: OperationsFileActions = NoOperationsFileActions,
) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val pendingShortcut by shortcutController.pendingCommand
    val pageScrollState = rememberScrollState(scroll.wanted?.page ?: 0)
    val journalListState = rememberPlaceListState(scroll, ready = state.records.isNotEmpty(), page = pageScrollState)
    var showCreateDialog by remember { mutableStateOf(false) }
    var createOperationType by remember { mutableStateOf("income") }
    var showTransferDialog by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    var confirmTransferDelete by remember { mutableStateOf(false) }
    var confirmDeleteAll by remember { mutableStateOf(false) }
    var confirmSelectiveDelete by remember { mutableStateOf(false) }
    var confirmExport by remember { mutableStateOf(false) }
    val dialogOpen = showCreateDialog || showTransferDialog || confirmDelete || confirmTransferDelete ||
        confirmDeleteAll || confirmSelectiveDelete || confirmExport || state.editDraft != null ||
        state.transferDraft != null || state.importPreview != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    LaunchedEffect(Unit) {
        // The data is LedgerRefresh's business; a message from the last visit is not shown again.
        viewModel.clearFeedback()
    }
    LaunchedEffect(pendingShortcut) {
        when (pendingShortcut) {
            ShortcutCommand.OperationIncome -> {
                shortcutController.consume(ShortcutCommand.OperationIncome)
                viewModel.clearFeedback()
                createOperationType = "income"
                showCreateDialog = true
            }
            ShortcutCommand.OperationExpense -> {
                shortcutController.consume(ShortcutCommand.OperationExpense)
                viewModel.clearFeedback()
                createOperationType = "expense"
                showCreateDialog = true
            }
            ShortcutCommand.OperationTransfer -> {
                shortcutController.consume(ShortcutCommand.OperationTransfer)
                viewModel.clearFeedback()
                showTransferDialog = true
            }
            ShortcutCommand.OperationEdit -> {
                shortcutController.consume(ShortcutCommand.OperationEdit)
                state.selectedRecordId?.let(viewModel::select)
            }
            ShortcutCommand.OperationDelete -> {
                shortcutController.consume(ShortcutCommand.OperationDelete)
                when {
                    state.selectedRecordId != null -> confirmDelete = true
                    state.transferDraft != null -> confirmTransferDelete = true
                }
            }
            ShortcutCommand.OperationDeleteAll -> {
                shortcutController.consume(ShortcutCommand.OperationDeleteAll)
                // A filtered journal is not deleted whole: the view model says why.
                if (state.filterActive) viewModel.deleteAllOperations() else confirmDeleteAll = true
            }
            else -> Unit
        }
    }
    LaunchedEffect(showCreateDialog, state.notice) {
        if (showCreateDialog && (state.notice == OPERATION_ADDED_NOTICE || state.notice == OPERATION_ADDED_HIDDEN_NOTICE)) {
            showCreateDialog = false
        }
    }
    val bulkSelectedCount = state.selectedBulkRecordIds.size + state.selectedBulkTransferIds.size
    // Built by the view model with the records, off the UI thread; selection is read per row.
    val journalItems = state.journal
    val journalBringIntoView = remember { BringIntoViewRequester() }
    BoxWithConstraints(modifier.fillMaxSize()) {
        // Too narrow for wallets and journal side by side: stack the journal under the wallets
        // and let the whole page scroll.
        val phone = LocalPhoneLayout.current
        val narrow = !phone && maxWidth < OperationsNarrowWidth
        val journalFlash = rememberRowFlash(state.journalHighlight, viewModel::journalHighlightShown) { key ->
            val index = journalItems.indexOfFirst { it.key == key }
            if (index < 0) return@rememberRowFlash
            scroll.awaitRestored()
            if (narrow) interruptibleScroll { journalBringIntoView.bringIntoView() }
            interruptibleScroll { journalListState.revealCentered(if (phone) index + PHONE_ITEMS_BEFORE_JOURNAL else index) }
        }
        val viewOnly = LocalViewOnly.current
        val openTransfer = {
            viewModel.clearFeedback()
            showTransferDialog = true
        }
        val openCreate = {
            viewModel.clearFeedback()
            showCreateDialog = true
        }
        val menu = listOfNotNull(
            PageAction("Import") { fileActions.openImportPath(viewModel::previewImportRecords) }.takeUnless { viewOnly },
            PageAction("Export") { confirmExport = true },
            PageAction("Selective delete", onClick = viewModel::startSelectiveDelete)
                .takeIf { !viewOnly && state.hasBulkDeleteCandidates },
            PageAction("Delete all") { confirmDeleteAll = true }
                .takeIf { !viewOnly && state.hasBulkDeleteCandidates && !state.filterActive },
        )
        val selection: @Composable RowScope.() -> Unit = {
            LText("$bulkSelectedCount selected", style = MaterialTheme.typography.titleSmall)
            DestructiveButton(
                onClick = { confirmSelectiveDelete = true },
                label = "Delete selected",
                enabled = bulkSelectedCount > 0,
            )
            TextButton(onClick = viewModel::cancelSelectiveDelete) { LText("Cancel") }
        }
        PageScaffold(
            loading = state.loading,
            scrollState = if (narrow) pageScrollState else null,
            create = if (viewOnly || state.selectiveDeleteMode) emptyList() else listOf(
                PageAction("Add operation", enabled = state.wallets.isNotEmpty(), onClick = openCreate),
                PageAction("Add transfer", enabled = state.wallets.size >= 2, onClick = openTransfer),
            ),
            menu = if (state.selectiveDeleteMode) emptyList() else menu,
            phoneToolbar = selection.takeIf { state.selectiveDeleteMode },
            toolbar = {
                if (state.selectiveDeleteMode) {
                    selection()
                } else {
                    WhenEditable {
                        Button(onClick = openCreate, enabled = state.wallets.isNotEmpty()) { LText("Add operation") }
                        OutlinedButton(onClick = openTransfer, enabled = state.wallets.size >= 2) { LText("Add transfer") }
                    }
                    MoreActionsButton(menu)
                }
            },
        ) {
            val filters: @Composable (Boolean) -> Unit = { collapsible ->
            OperationFilters(
                filter = state.filter,
                inEffect = state.filterInEffect,
                wallets = state.wallets,
                categories = state.categories,
                tags = state.tags,
                totals = state.totals,
                templateName = state.filterTemplateName,
                collapsible = collapsible,
                onFilterChanged = { filter -> viewModel.changeFilter(filter) },
            )
            }
            val journalRow: @Composable (OperationJournalItem) -> Unit = { item ->
                OperationRow(
                    item = item,
                    selected = item.isSelected(
                        state.selectedRecordId,
                        state.selectedBulkRecordIds,
                        state.selectedBulkTransferIds,
                    ),
                    selectiveDeleteMode = state.selectiveDeleteMode,
                    onOpenDebt = onOpenDebt,
                    onOpenTemplate = onOpenTemplate,
                    flash = journalFlash.of(item.key),
                    onClick = {
                        if (state.selectiveDeleteMode) {
                            if (item.transferId != null) {
                                viewModel.toggleBulkTransfer(item.transferId)
                            } else {
                                item.selectableRecordId?.let(viewModel::toggleBulkRecord)
                            }
                        } else if (item.transferId != null) {
                            viewModel.selectTransfer(item.transferId)
                        } else {
                            item.selectableRecordId?.let(viewModel::select)
                        }
                    },
                )
            }
            val journal: @Composable (Modifier) -> Unit = { journalModifier ->
                Column(
                    modifier = journalModifier,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (state.records.isEmpty()) {
                        if (state.loading) {
                            CircularProgressIndicator()
                        } else {
                            EmptyState("No operations for the selected filter")
                        }
                    } else {
                        Box(Modifier.fillMaxSize()) {
                            LazyColumn(
                                modifier = Modifier.fillMaxSize(),
                                state = journalListState,
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                items(journalItems, key = { it.key }) { item ->
                                    journalRow(item)
                                }
                            }
                        }
                    }
                }
            }

            if (phone) {
                // The whole page is one list, so that a finger on the journal moves the page.
                LazyColumn(
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    state = journalListState,
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    contentPadding = createButtonPadding(),
                ) {
                    // The items before the journal: PHONE_ITEMS_BEFORE_JOURNAL.
                    item(key = "wallets") {
                        WalletBalancesCard(state.wallets, state.walletSeries, Modifier.fillMaxWidth())
                    }
                    item(key = "filters") { filters(true) }
                    if (state.records.isEmpty()) {
                        item(key = "empty") {
                            if (state.loading) CircularProgressIndicator() else EmptyState("No operations for the selected filter")
                        }
                    }
                    items(journalItems, key = { it.key }) { item -> journalRow(item) }
                }
                return@PageScaffold
            }
            SectionCard(null) { filters(false) }

            if (narrow) {
                WalletBalancesCard(
                    wallets = state.wallets,
                    walletSeries = state.walletSeries,
                    modifier = Modifier.fillMaxWidth().heightIn(max = OperationsNarrowWalletsMaxHeight),
                )
                // The page scrolls here, so the journal's LazyColumn needs a bounded height of its own.
                journal(
                    Modifier
                        .fillMaxWidth()
                        .height(OperationsNarrowJournalHeight)
                        .bringIntoViewRequester(journalBringIntoView),
                )
            } else {
                Row(
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.section),
                ) {
                    WalletBalancesCard(
                        wallets = state.wallets,
                        walletSeries = state.walletSeries,
                        modifier = Modifier.widthIn(min = 300.dp, max = 380.dp).fillMaxHeight(),
                    )
                    journal(Modifier.weight(1f).fillMaxHeight())
                }
            }
        }
    }

    if (showCreateDialog) {
        CreateOperationDialog(
            wallets = state.wallets,
            initialType = createOperationType,
            baseCurrency = state.baseCurrency,
            incomeCategorySuggestions = state.incomeCategories,
            expenseCategorySuggestions = state.expenseCategories,
            incomeNoteSuggestions = state.incomeNoteSuggestions,
            expenseNoteSuggestions = state.expenseNoteSuggestions,
            tagSuggestions = state.tags,
            tagColors = state.tagColors,
            tagPalette = state.tagPalette,
            engineError = state.error,
            submitting = state.loading,
            onSubmit = { request ->
                viewModel.create(request)
            },
            onCancel = { showCreateDialog = false },
        )
    }
    if (showTransferDialog) {
        CreateTransferDialog(
            wallets = state.wallets,
            baseCurrency = state.baseCurrency,
            noteSuggestions = state.noteSuggestions,
            engineError = state.error,
            submitting = state.loading,
            onCurrencySubmit = { request ->
                viewModel.createCurrencyTransfer(request) { showTransferDialog = false }
            },
            onQuote = viewModel::quoteCurrencyTransfer,
            quote = state.currencyTransferQuote,
            onCancel = { showTransferDialog = false },
        )
    }
    state.editDraft?.let { draft ->
        EditOperationDialog(
            draft = draft,
            wallets = state.wallets,
            baseCurrency = state.baseCurrency,
            incomeCategorySuggestions = state.incomeCategories,
            expenseCategorySuggestions = state.expenseCategories,
            incomeNoteSuggestions = state.incomeNoteSuggestions,
            expenseNoteSuggestions = state.expenseNoteSuggestions,
            tagSuggestions = state.tags,
            tagColors = state.tagColors,
            tagPalette = state.tagPalette,
            touched = state.formTouched,
            changedElsewhere = state.changedElsewhere,
            onTakeChangedVersion = viewModel::takeChangedVersion,
            onDraftChanged = viewModel::updateDraft,
            onSave = viewModel::updateSelected,
            onCancel = {
                confirmDelete = false
                viewModel.closeEditDialog()
            },
            onDelete = { confirmDelete = true },
        )
    }
    state.transferDraft?.let { draft ->
        EditTransferDialog(
            draft = draft,
            wallets = state.wallets,
            baseCurrency = state.baseCurrency,
            noteSuggestions = state.noteSuggestions,
            engineError = state.error,
            submitting = state.loading,
            touched = state.formTouched,
            changedElsewhere = state.changedElsewhere,
            onTakeChangedVersion = viewModel::takeChangedVersion,
            onDraftChanged = viewModel::updateTransferDraft,
            onSave = viewModel::updateSelectedTransfer,
            onCancel = {
                confirmTransferDelete = false
                viewModel.clearSelection()
            },
            onDelete = { confirmTransferDelete = true },
        )
    }
    // Another device can take the entry away under the question whether to delete it.
    LaunchedEffect(state.transferDraft == null) { if (state.transferDraft == null) confirmTransferDelete = false }
    LaunchedEffect(state.selectedRecordId == null) { if (state.selectedRecordId == null) confirmDelete = false }
    if (confirmTransferDelete && state.transferDraft != null) {
        DeleteTransferConfirmDialog(
            items = journalItems.filter { it.transferId == state.transferDraft?.id },
            overdrafts = overdraftsAfterDelete(viewModel, transferIds = listOfNotNull(state.transferDraft?.id)),
            onConfirm = {
                confirmTransferDelete = false
                viewModel.deleteSelectedTransfer()
            },
            onCancel = { confirmTransferDelete = false },
        )
    }
    if (confirmDelete && state.selectedRecordId != null) {
        DeleteConfirmDialog(
            items = journalItems.filter { it.selectableRecordId == state.selectedRecordId && it.transferId == null },
            overdrafts = overdraftsAfterDelete(viewModel, recordIds = listOfNotNull(state.selectedRecordId)),
            onConfirm = {
                confirmDelete = false
                viewModel.deleteSelected()
            },
            onCancel = { confirmDelete = false },
        )
    }
    if (confirmDeleteAll) {
        DeleteAllConfirmDialog(
            onConfirm = {
                confirmDeleteAll = false
                viewModel.deleteAllOperations()
            },
            onCancel = { confirmDeleteAll = false },
        )
    }
    if (confirmSelectiveDelete) {
        DeleteSelectedOperationsConfirmDialog(
            items = journalItems.filter { it.isSelected(null, state.selectedBulkRecordIds, state.selectedBulkTransferIds) },
            selectedCount = state.selectedBulkRecordIds.size + state.selectedBulkTransferIds.size,
            overdrafts = overdraftsAfterDelete(
                viewModel,
                recordIds = state.selectedBulkRecordIds.toList(),
                transferIds = state.selectedBulkTransferIds.toList(),
            ),
            onConfirm = {
                confirmSelectiveDelete = false
                viewModel.deleteSelectedOperations()
            },
            onCancel = { confirmSelectiveDelete = false },
        )
    }
    if (confirmExport) {
        ExportOperationsConfirmDialog(
            onConfirm = {
                confirmExport = false
                fileActions.saveExportPath(viewModel::exportRecords)
            },
            onCancel = { confirmExport = false },
        )
    }
    state.importPreview?.let { preview ->
        ImportPreviewDialog(
            preview = preview,
            path = state.importPath.orEmpty(),
            submitting = state.loading,
            engineError = state.error,
            onConfirm = viewModel::confirmImportRecords,
            onCancel = viewModel::cancelImportPreview,
        )
    }
}

/** The amount under the name: next to it, a phone leaves the name five letters. */
@Composable
private fun PhoneWalletRow(wallet: WalletOption, series: WalletBalanceSeries?) {
    Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
    ) {
        WalletBadge(wallet, 36.dp)
        Column(Modifier.weight(1f)) {
            Text(
                wallet.name.systemDisplayName(),
                color = Ledgera.colors.muted,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                "${wallet.balance.regionAmount()} ${wallet.balance.currency}",
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                softWrap = false,
            )
        }
        WalletSparkline(series = series)
    }
}

@Composable
private fun WalletBalancesCard(
    wallets: List<WalletOption>,
    walletSeries: Map<Long, WalletBalanceSeries>,
    modifier: Modifier = Modifier,
) {
    SectionCard("Wallets", modifier) {
        if (wallets.isEmpty()) {
            EmptyState("No wallets found in the selected database")
        } else {
            if (LocalPhoneLayout.current) {
                Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
                    wallets.forEach { wallet -> PhoneWalletRow(wallet, walletSeries[wallet.id]) }
                    val hints = LocalTouchHints.current
                    if (hints?.sparklineOpened == false && wallets.any { (walletSeries[it.id]?.balances?.size ?: 0) > 1 }) {
                        LText(
                            "Tap a wallet's chart to see how much changed over 30 days. Underlined amounts open their operations.",
                            style = MaterialTheme.typography.bodySmall,
                            color = Ledgera.colors.muted,
                        )
                    }
                }
                return@SectionCard
            }
            Column(
                modifier = Modifier.weight(1f, fill = false).fillMaxWidth().verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            ) {
                wallets.forEach { wallet ->
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
                    ) {
                        Row(
                            Modifier.weight(1f),
                            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                            verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
                        ) {
                            WalletBadge(wallet, 28.dp)
                            Text(
                                wallet.name.systemDisplayName(),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        // Amount before the sparkline: sparklines line up in one right-hand column,
                        // and the unweighted amount squeezes the name into an ellipsis instead.
                        if (wallet.missingRates.isEmpty()) {
                            Text(
                                "${wallet.balance.regionAmount()} ${wallet.balance.currency}",
                                modifier = Modifier.padding(start = LedgeraSpacing.sm),
                                style = MaterialTheme.typography.titleSmall,
                                maxLines = 1,
                                softWrap = false,
                            )
                        } else {
                            LText(
                                "No rate: ${wallet.missingRates.joinToString(", ")}",
                                Modifier.padding(start = LedgeraSpacing.sm),
                                color = MaterialTheme.colorScheme.error,
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                        WalletSparkline(
                            series = walletSeries[wallet.id],
                            modifier = Modifier.padding(start = LedgeraSpacing.sm),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CreateTransferDialog(
    wallets: List<WalletOption>,
    baseCurrency: String,
    noteSuggestions: List<String>,
    engineError: String?,
    submitting: Boolean,
    onCurrencySubmit: (CurrencyTransferRequest) -> Unit,
    onQuote: (CurrencyTransferRequest) -> Unit,
    quote: CurrencyTransferQuote?,
    onCancel: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    var fromWalletId by remember { mutableStateOf(wallets.firstOrNull()?.id ?: 0L) }
    var toWalletId by remember { mutableStateOf(wallets.drop(1).firstOrNull()?.id ?: 0L) }
    var date by remember { mutableStateOf(todayText()) }
    var amount by remember { mutableStateOf("") }
    var currency by remember { mutableStateOf(baseCurrency) }
    var commissionAmount by remember { mutableStateOf("0") }
    var commissionCurrency by remember { mutableStateOf(baseCurrency) }
    var note by remember { mutableStateOf("") }

    LaunchedEffect(wallets, baseCurrency) {
        if (wallets.none { it.id == fromWalletId }) {
            fromWalletId = wallets.firstOrNull()?.id ?: 0L
        }
        if (wallets.none { it.id == toWalletId } || toWalletId == fromWalletId) {
            toWalletId = wallets.firstOrNull { it.id != fromWalletId }?.id ?: 0L
        }
        if (currency.isBlank()) {
            currency = baseCurrency
        }
        if (commissionCurrency.isBlank()) {
            commissionCurrency = baseCurrency
        }
    }

    val sourceWallet = wallets.firstOrNull { it.id == fromWalletId }
    val targetWallet = wallets.firstOrNull { it.id == toWalletId }
    val sourceCurrency = sourceWallet?.currency?.trim()?.uppercase()
    val targetCurrency = targetWallet?.currency?.trim()?.uppercase()
    val crossCurrency = sourceCurrency != null && targetCurrency != null && sourceCurrency != targetCurrency
    val amountCurrencies = listOfNotNull(sourceCurrency, targetCurrency).distinct()
    val normalizedCurrency = currency.trim().uppercase()
    val commissionValue = commissionAmount.ifBlank { "0" }
    val commissionError = MoneyValidation.validateNonNegativeAmount(commissionValue)
    val commissionCurrencyMatchesSource = sourceCurrency == null || commissionCurrency.trim().uppercase() == sourceCurrency
    LaunchedEffect(sourceWallet?.id, targetWallet?.id) {
        if (currency !in amountCurrencies) currency = amountCurrencies.firstOrNull() ?: baseCurrency
        // The commission is always charged in the source wallet's currency.
        if (sourceCurrency != null && commissionCurrency.trim().uppercase() != sourceCurrency) {
            commissionCurrency = sourceCurrency
        }
    }
    val validationError = when {
        fromWalletId == toWalletId -> "Select different source and target wallets"
        DateValidation.validateDmyNotFuture(date) != null -> DateValidation.validateDmyNotFuture(date)
        MoneyValidation.validatePositiveAmount(amount) != null -> "Transfer amount must be positive"
        normalizedCurrency !in amountCurrencies -> "Amount currency must match the source or target wallet"
        commissionError != null -> "Commission must be zero or a positive number"
        !commissionCurrencyMatchesSource -> "Commission currency must match the source wallet"
        quote == null -> "Calculating transfer"
        else -> null
    }
    LaunchedEffect(fromWalletId, toWalletId, date, amount, currency, commissionAmount, commissionCurrency, crossCurrency) {
        if (MoneyValidation.validatePositiveAmount(amount) == null &&
            DateValidation.validateDmyNotFuture(date) == null &&
            normalizedCurrency in amountCurrencies &&
            commissionError == null &&
            commissionCurrencyMatchesSource &&
            fromWalletId > 0 &&
            toWalletId > 0 &&
            fromWalletId != toWalletId
        ) {
            onQuote(
                CurrencyTransferRequest(
                    fromWalletId = fromWalletId,
                    toWalletId = toWalletId,
                    date = date,
                    amount = amount,
                    amountCurrency = normalizedCurrency,
                    note = note,
                    commissionAmount = commissionValue,
                    commissionCurrency = commissionCurrency.ifBlank { sourceWallet?.currency ?: baseCurrency },
                )
            )
        }
    }

    fun submitTransfer() {
        onCurrencySubmit(
            CurrencyTransferRequest(
                fromWalletId = fromWalletId,
                toWalletId = toWalletId,
                date = date,
                amount = amount,
                amountCurrency = normalizedCurrency,
                note = note,
                commissionAmount = commissionAmount.ifBlank { "0" },
                commissionCurrency = commissionCurrency.ifBlank { sourceWallet?.currency ?: baseCurrency },
            ),
        )
    }

    FormDialog(
        onDismissRequest = onCancel,
        properties = formProperties(fromWalletId, toWalletId, date, amount, commissionAmount, note),
        title = { LText("Add transfer") },
        text = {
            Column(
                modifier = dialogFormModifier().formKeyboardNavigation(onCancel, {
                    if (validationError == null && !submitting) submitTransfer()
                }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (wallets.size < 2) {
                    LErrorText(
                        "At least two active wallets are required to create a transfer.",
                        color = MaterialTheme.colorScheme.error,
                    )
                } else {
                    LText("From wallet", style = MaterialTheme.typography.labelLarge)
                    WalletChips(wallets, fromWalletId) { wallet ->
                        fromWalletId = wallet.id
                        currency = wallet.currency
                        commissionCurrency = wallet.currency
                        if (toWalletId == wallet.id) {
                            toWalletId = wallets.firstOrNull { it.id != wallet.id }?.id ?: 0L
                        }
                    }
                    LText("To wallet", style = MaterialTheme.typography.labelLarge)
                    WalletChips(wallets, toWalletId) { wallet ->
                        toWalletId = wallet.id
                        if (wallet.currency == sourceWallet?.currency) currency = wallet.currency
                    }
                }
                LedgerDateField(
                    modifier = dialogFieldModifier().focusOnOpen(initialFocus),
                    value = date,
                    onValueChange = { date = it },
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                OutlinedTextField(
                    modifier = dialogFieldModifier(),
                    value = amount,
                    onValueChange = { amount = it },
                    label = { LText("Amount") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                )
                if (crossCurrency) {
                    LText("Amount currency", style = MaterialTheme.typography.labelLarge)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        amountCurrencies.forEach { candidate ->
                            FilterChip(
                                selected = currency == candidate,
                                onClick = { currency = candidate },
                                label = { Text(candidate) },
                            )
                        }
                    }
                    quote?.let {
                        LText("Will debit ${it.sourceAmount.regionAmount()} ${it.sourceCurrency} and credit ${it.targetAmount.regionAmount()} ${it.targetCurrency} (rate ${it.conversionRate.regionNumber()})")
                    }
                } else {
                    OutlinedTextField(
                        modifier = dialogFieldModifier(),
                        value = currency,
                        onValueChange = {},
                        label = { LText("Currency") },
                        enabled = false,
                        readOnly = true,
                        singleLine = true,
                    )
                }
                OutlinedTextField(
                    modifier = dialogFieldModifier(),
                    value = commissionAmount,
                    onValueChange = { commissionAmount = it },
                    label = { LText("Commission") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                )
                OutlinedTextField(
                    modifier = dialogFieldModifier(),
                    value = commissionCurrency,
                    onValueChange = {},
                    label = { LText("Commission currency") },
                    enabled = false,
                    readOnly = true,
                    singleLine = true,
                )
                AutocompleteTextField(
                    modifier = dialogFieldModifier(),
                    value = note,
                    onValueChange = { note = it },
                    label = "Note",
                    suggestions = noteSuggestions,
                    menuWidth = DialogContentWidth,
                    showSuggestionsOnBlank = false,
                )
                (engineError ?: validationError)?.let {
                    LErrorText(it, color = MaterialTheme.colorScheme.error)
                }
            }
        },
        confirmButton = {
            Button(
                onClick = ::submitTransfer,
                enabled = validationError == null && !submitting,
            ) {
                LText(if (submitting) "Creating..." else "Create")
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { LText("Cancel") }
        },
    )
}

@Composable
private fun WalletChips(
    wallets: List<WalletOption>,
    selectedWalletId: Long,
    onWalletChanged: (WalletOption) -> Unit,
) {
    ChipRow(Modifier.width(DialogContentWidth)) {
        wallets.forEach { wallet ->
            FilterChip(
                selected = wallet.id == selectedWalletId,
                onClick = { onWalletChanged(wallet) },
                label = {
                    Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                        WalletBadge(wallet, 20.dp)
                        Text("${wallet.name.systemDisplayName()} · ${wallet.currency}")
                    }
                },
            )
        }
    }
}

@Composable
private fun CreateOperationDialog(
    wallets: List<WalletOption>,
    initialType: String,
    baseCurrency: String,
    incomeCategorySuggestions: List<String>,
    expenseCategorySuggestions: List<String>,
    incomeNoteSuggestions: List<String>,
    expenseNoteSuggestions: List<String>,
    tagSuggestions: List<String>,
    tagColors: Map<String, String>,
    tagPalette: List<String>,
    engineError: String?,
    submitting: Boolean,
    onSubmit: (CreateOperationRequest) -> Unit,
    onCancel: () -> Unit,
) {
    var type by remember(initialType) { mutableStateOf(initialType) }
    var date by remember { mutableStateOf(todayText()) }
    var amount by remember { mutableStateOf("") }
    var category by remember { mutableStateOf("") }
    var note by remember { mutableStateOf("") }
    var tags by remember { mutableStateOf("") }
    var selectedTagColors by remember { mutableStateOf(tagColors) }
    var walletId by remember { mutableStateOf(wallets.firstOrNull()?.id ?: 0L) }
    var currency by remember { mutableStateOf(baseCurrency) }

    LaunchedEffect(wallets, baseCurrency) {
        if (wallets.none { it.id == walletId }) {
            walletId = wallets.firstOrNull()?.id ?: 0L
        }
        if (currency.isBlank()) {
            currency = baseCurrency
        }
    }

    val validationError = OperationValidation.validateFields(
        type = type,
        date = date,
        walletId = walletId,
        amountOriginal = amount,
        currency = currency,
        category = category,
        tagsText = tags,
        baseCurrency = baseCurrency,
    )

    val request = CreateOperationRequest(
        type = type,
        date = date,
        walletId = walletId,
        amountOriginal = amount,
        currency = currency,
        rateAtOperation = "1",
        amountBase = amount,
        category = category,
        note = note,
        tags = OperationValidation.parseTags(tags),
        tagColors = selectedTagColors,
    )
    fun submitOperation() = onSubmit(request)

    FormDialog(
        onDismissRequest = onCancel,
        properties = formProperties(request, tags),
        title = { LText("Add operation") },
        text = {
            CreateOperationForm(
                wallets = wallets,
                type = type,
                date = date,
                amount = amount,
                category = category,
                note = note,
                tags = tags,
                walletId = walletId,
                currency = currency,
                categorySuggestions = if (type == "income") incomeCategorySuggestions else expenseCategorySuggestions,
                noteSuggestions = if (type == "income") {
                    incomeNoteSuggestions
                } else {
                    expenseNoteSuggestions
                },
                tagSuggestions = tagSuggestions,
                tagColors = selectedTagColors,
                tagPalette = tagPalette,
                validationError = validationError,
                engineError = engineError,
                onTypeChanged = { type = it },
                onDateChanged = { date = it },
                onAmountChanged = { amount = it },
                onCategoryChanged = { category = it },
                onNoteChanged = { note = it },
                onTagsChanged = { tags = it },
                onTagColorChanged = { name, color ->
                    selectedTagColors = selectedTagColors + (name.lowercase() to color)
                },
                onWalletChanged = { wallet ->
                    walletId = wallet.id
                    if (currency.isBlank()) {
                        currency = baseCurrency
                    }
                },
                onCurrencyChanged = { currency = OperationValidation.normalizeCurrency(it) },
                onCancel = onCancel,
                onSubmit = ::submitOperation,
            )
        },
        confirmButton = {
            Button(
                onClick = ::submitOperation,
                enabled = validationError == null && !submitting,
            ) {
                LText(if (submitting) "Adding..." else "Add")
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { LText("Cancel") }
        },
    )
}

private fun todayText(): String = DateValidation.todayForDisplay()

@Composable
private fun CreateOperationForm(
    wallets: List<WalletOption>,
    type: String,
    date: String,
    amount: String,
    category: String,
    note: String,
    tags: String,
    walletId: Long,
    currency: String,
    categorySuggestions: List<String>,
    noteSuggestions: List<String>,
    tagSuggestions: List<String>,
    tagColors: Map<String, String>,
    tagPalette: List<String>,
    validationError: String?,
    engineError: String?,
    onTypeChanged: (String) -> Unit,
    onDateChanged: (String) -> Unit,
    onAmountChanged: (String) -> Unit,
    onCategoryChanged: (String) -> Unit,
    onNoteChanged: (String) -> Unit,
    onTagsChanged: (String) -> Unit,
    onTagColorChanged: (String, String) -> Unit,
    onWalletChanged: (WalletOption) -> Unit,
    onCurrencyChanged: (String) -> Unit,
    onCancel: () -> Unit,
    onSubmit: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    Column(
        modifier = dialogFormModifier().formKeyboardNavigation(onCancel, {
            if (validationError == null) onSubmit()
        }),
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
    ) {
        if (wallets.isEmpty()) {
            LErrorText(
                "No active wallets found in the selected database. Create or copy a ledger DB with at least one wallet.",
                color = MaterialTheme.colorScheme.error,
            )
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(type == "income", { onTypeChanged("income") }, label = { LText("Income") })
                FilterChip(type == "expense", { onTypeChanged("expense") }, label = { LText("Expense") })
            }
            LText("Wallet", style = MaterialTheme.typography.labelLarge)
            ChipRow(Modifier.width(DialogContentWidth)) {
                wallets.forEach { wallet ->
                    FilterChip(
                        selected = wallet.id == walletId,
                        onClick = { onWalletChanged(wallet) },
                        label = {
                            Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                                WalletBadge(wallet, 20.dp)
                                Text("${wallet.name.systemDisplayName()} · ${wallet.currency}")
                            }
                        },
                    )
                }
            }
        }
        LedgerDateField(
            modifier = dialogFieldModifier().focusOnOpen(initialFocus),
            value = date,
            onValueChange = onDateChanged,
            label = "Date",
            allowFuture = false,
            showErrorOutline = false,
            showErrorText = false,
        )
        OutlinedTextField(
            modifier = dialogFieldModifier(),
            value = amount,
            onValueChange = onAmountChanged,
            label = { LText("Amount") },
            keyboardOptions = AmountKeyboard,
            singleLine = true,
        )
        OutlinedTextField(
            modifier = dialogFieldModifier(),
            value = currency,
            onValueChange = onCurrencyChanged,
            label = { LText("Currency") },
            singleLine = true,
        )
        AutocompleteTextField(
            modifier = dialogFieldModifier(),
            value = category,
            onValueChange = onCategoryChanged,
            label = "Category",
            suggestions = categorySuggestions,
            menuWidth = DialogContentWidth,
        )
        AutocompleteTextField(
            modifier = dialogFieldModifier(),
            value = note,
            onValueChange = onNoteChanged,
            label = "Note",
            suggestions = noteSuggestions,
            menuWidth = DialogContentWidth,
            showSuggestionsOnBlank = false,
        )
        TagAutocompleteField(
            modifier = dialogFieldModifier(),
            value = tags,
            onValueChange = onTagsChanged,
            suggestions = tagSuggestions,
            menuWidth = DialogContentWidth,
            tagColors = tagColors,
            palette = tagPalette,
            onTagColorChanged = onTagColorChanged,
        )
        (validationError ?: engineError)?.let {
            LErrorText(it, color = MaterialTheme.colorScheme.error)
        }
    }
}

@Composable
private fun EditOperationDialog(
    draft: OperationDraft,
    wallets: List<WalletOption>,
    baseCurrency: String,
    incomeCategorySuggestions: List<String>,
    expenseCategorySuggestions: List<String>,
    incomeNoteSuggestions: List<String>,
    expenseNoteSuggestions: List<String>,
    tagSuggestions: List<String>,
    tagColors: Map<String, String>,
    tagPalette: List<String>,
    touched: Boolean,
    changedElsewhere: Boolean,
    onTakeChangedVersion: () -> Unit,
    onDraftChanged: (OperationDraft) -> Unit,
    onSave: () -> Unit,
    onCancel: () -> Unit,
    onDelete: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    val validationError = OperationValidation.validateFields(
        type = draft.type,
        date = draft.date,
        walletId = draft.walletId,
        amountOriginal = draft.amountOriginal,
        currency = draft.currency,
        category = draft.category,
        tagsText = draft.tagsText,
        baseCurrency = baseCurrency,
    )

    FormDialog(
        onDismissRequest = onCancel,
        properties = openFormProperties(touched),
        title = { LText(if (LocalViewOnly.current) "View only" else "Edit operation") },
        text = {
            Column(
                modifier = dialogFormModifier().formKeyboardNavigation(onCancel, {
                    if (validationError == null) onSave()
                }, onDelete),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (changedElsewhere) ChangedElsewhereNotice(onTakeChangedVersion)
                EditOperationFields(
                    draft = draft,
                    wallets = wallets,
                    categorySuggestions = if (draft.type == "income") {
                        incomeCategorySuggestions
                    } else {
                        expenseCategorySuggestions
                    },
                    noteSuggestions = if (draft.type == "income") {
                        incomeNoteSuggestions
                    } else {
                        expenseNoteSuggestions
                    },
                    tagSuggestions = tagSuggestions,
                    tagColors = draft.tagColors.ifEmpty { tagColors },
                    tagPalette = tagPalette,
                    initialFocus = initialFocus,
                    onDraftChanged = onDraftChanged,
                )
                validationError?.let {
                    LErrorText(it, color = MaterialTheme.colorScheme.error)
                }
            }
        },
        confirmButton = {
            WhenEditable {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = onDelete) { LText("Delete") }
                    Button(onClick = onSave, enabled = validationError == null) { LText("Save") }
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { LText("Cancel") }
        },
    )
}

@Composable
private fun EditOperationFields(
    draft: OperationDraft,
    wallets: List<WalletOption>,
    categorySuggestions: List<String>,
    noteSuggestions: List<String>,
    tagSuggestions: List<String>,
    tagColors: Map<String, String>,
    tagPalette: List<String>,
    initialFocus: InitialFocusRequester,
    onDraftChanged: (OperationDraft) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(draft.type == "income", { onDraftChanged(draft.copy(type = "income")) }, label = { LText("Income") })
            FilterChip(draft.type == "expense", { onDraftChanged(draft.copy(type = "expense")) }, label = { LText("Expense") })
        }
        ChipRow(Modifier.width(DialogContentWidth)) {
            wallets.forEach { wallet ->
                FilterChip(
                    selected = wallet.id == draft.walletId,
                    onClick = {
                        onDraftChanged(draft.copy(walletId = wallet.id))
                    },
                    label = {
                        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                            WalletBadge(wallet, 20.dp)
                            Text("${wallet.name.systemDisplayName()} · ${wallet.currency}")
                        }
                    },
                )
            }
        }
        LedgerDateField(
            modifier = dialogFieldModifier().focusOnOpen(initialFocus),
            value = draft.date,
            onValueChange = { onDraftChanged(draft.copy(date = it)) },
            label = "Date",
            allowFuture = false,
            showErrorOutline = false,
            showErrorText = false,
        )
        OutlinedTextField(
            modifier = dialogFieldModifier(),
            value = draft.amountOriginal,
            onValueChange = { onDraftChanged(draft.copy(amountOriginal = it)) },
            label = { LText("Amount") },
            keyboardOptions = AmountKeyboard,
            singleLine = true,
        )
        OutlinedTextField(
            modifier = dialogFieldModifier(),
            value = draft.currency,
            onValueChange = { onDraftChanged(draft.copy(currency = OperationValidation.normalizeCurrency(it))) },
            label = { LText("Currency") },
            singleLine = true,
        )
        AutocompleteTextField(
            modifier = dialogFieldModifier(),
            value = draft.category,
            onValueChange = { onDraftChanged(draft.copy(category = it)) },
            label = "Category",
            suggestions = categorySuggestions,
            menuWidth = DialogContentWidth,
        )
        AutocompleteTextField(
            modifier = dialogFieldModifier(),
            value = draft.note,
            onValueChange = { onDraftChanged(draft.copy(note = it)) },
            label = "Note",
            suggestions = noteSuggestions,
            menuWidth = DialogContentWidth,
            showSuggestionsOnBlank = false,
        )
        TagAutocompleteField(
            modifier = dialogFieldModifier(),
            value = draft.tagsText,
            onValueChange = { onDraftChanged(draft.copy(tagsText = it)) },
            suggestions = tagSuggestions,
            menuWidth = DialogContentWidth,
            tagColors = tagColors,
            palette = tagPalette,
            onTagColorChanged = { name, color ->
                onDraftChanged(draft.copy(tagColors = draft.tagColors + (name.lowercase() to color)))
            },
        )
    }
}

@Composable
private fun EditTransferDialog(
    draft: TransferDraft,
    wallets: List<WalletOption>,
    baseCurrency: String,
    noteSuggestions: List<String>,
    engineError: String?,
    submitting: Boolean,
    touched: Boolean,
    changedElsewhere: Boolean,
    onTakeChangedVersion: () -> Unit,
    onDraftChanged: (TransferDraft) -> Unit,
    onSave: () -> Unit,
    onCancel: () -> Unit,
    onDelete: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    val validationError = OperationValidation.validateTransferFields(
        fromWalletId = draft.fromWalletId,
        toWalletId = draft.toWalletId,
        date = draft.date,
        amount = draft.amount,
        currency = draft.currency,
        commissionAmount = "0",
        commissionCurrency = "",
        baseCurrency = baseCurrency,
        wallets = wallets,
    )

    FormDialog(
        onDismissRequest = onCancel,
        properties = openFormProperties(touched),
        title = { LText(if (LocalViewOnly.current) "View only" else "Edit transfer #${draft.id}") },
        text = {
            Column(
                modifier = dialogFormModifier().formKeyboardNavigation(onCancel, {
                    if (validationError == null && !submitting) onSave()
                }, onDelete),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (changedElsewhere) ChangedElsewhereNotice(onTakeChangedVersion)
                LText("From wallet", style = MaterialTheme.typography.labelLarge)
                WalletChips(wallets, draft.fromWalletId) { wallet ->
                    val nextToWallet = if (draft.toWalletId == wallet.id) {
                        wallets.firstOrNull { it.id != wallet.id }?.id ?: 0L
                    } else {
                        draft.toWalletId
                    }
                    onDraftChanged(draft.copy(fromWalletId = wallet.id, toWalletId = nextToWallet))
                }
                LText("To wallet", style = MaterialTheme.typography.labelLarge)
                WalletChips(wallets, draft.toWalletId) { wallet ->
                    onDraftChanged(draft.copy(toWalletId = wallet.id))
                }
                LedgerDateField(
                    modifier = dialogFieldModifier().focusOnOpen(initialFocus),
                    value = draft.date,
                    onValueChange = { onDraftChanged(draft.copy(date = it)) },
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                OutlinedTextField(
                    modifier = dialogFieldModifier(),
                    value = draft.amount,
                    onValueChange = { onDraftChanged(draft.copy(amount = it)) },
                    label = { LText("Amount") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                )
                OutlinedTextField(
                    modifier = dialogFieldModifier(),
                    value = draft.currency,
                    onValueChange = {
                        onDraftChanged(draft.copy(currency = OperationValidation.normalizeCurrency(it)))
                    },
                    label = { LText("Currency") },
                    singleLine = true,
                )
                AutocompleteTextField(
                    modifier = dialogFieldModifier(),
                    value = draft.note,
                    onValueChange = { onDraftChanged(draft.copy(note = it)) },
                    label = "Note",
                    suggestions = noteSuggestions,
                    menuWidth = DialogContentWidth,
                    showSuggestionsOnBlank = false,
                )
                LText(
                    "Transfer commission is edited as a standalone operation and deleted with the transfer.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                (validationError ?: engineError)?.let {
                    LErrorText(it, color = MaterialTheme.colorScheme.error)
                }
            }
        },
        confirmButton = {
            WhenEditable {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = onDelete, enabled = !submitting) { LText("Delete") }
                    Button(onClick = onSave, enabled = validationError == null && !submitting) {
                        LText(if (submitting) "Saving..." else "Save")
                    }
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { LText("Cancel") }
        },
    )
}

private val DialogContentWidth = LedgeraDialogWidth.form

private fun dialogFieldModifier(): Modifier = Modifier.fillMaxWidth()

@Composable
private fun dialogFormModifier(): Modifier =
    Modifier
        .width(DialogContentWidth)
        .formMaxHeight(560.dp)
        .verticalScroll(rememberScrollState())

@Composable
private fun overdraftsAfterDelete(
    viewModel: OperationsViewModel,
    recordIds: List<Long> = emptyList(),
    transferIds: List<Long> = emptyList(),
): List<WalletOverdraft> {
    val overdrafts by produceState(emptyList<WalletOverdraft>(), viewModel, recordIds, transferIds) {
        value = viewModel.overdraftsAfterDelete(recordIds, transferIds)
    }
    return overdrafts
}

private const val DELETED_ROWS_SHOWN = 5

/** Which operations a confirmation is about, and the wallets they leave below zero. */
@Composable
private fun DeletedOperations(items: List<OperationJournalItem>, overdrafts: List<WalletOverdraft>) {
    items.take(DELETED_ROWS_SHOWN).forEach { item ->
        // A transfer is known by its wallets, an operation by its category.
        val name = if (item.transferId != null) item.metaWallet else item.title
        Text(
            "${DateValidation.formatForDisplay(item.metaDate)} · ${name.systemDisplayName()} · " +
                // A wrapped line keeps the amount and its currency together.
                RegionFormatRuntime.localizeNumbersIn(journalAmountText(item)).replace(' ', '\u00A0'),
        )
    }
    if (items.size > DELETED_ROWS_SHOWN) Caption("And ${items.size - DELETED_ROWS_SHOWN} more")
    OverdraftWarning(overdrafts)
}

@Composable
internal fun DeleteConfirmDialog(
    items: List<OperationJournalItem>,
    overdrafts: List<WalletOverdraft>,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete operation",
        message = "Delete selected standalone operation?",
        extraContent = { DeletedOperations(items, overdrafts) },
        onConfirm = onConfirm,
        onDismiss = onCancel,
    )
}

@Composable
private fun DeleteTransferConfirmDialog(
    items: List<OperationJournalItem>,
    overdrafts: List<WalletOverdraft>,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete transfer",
        message = "Delete selected transfer and linked operation rows?",
        extraContent = { DeletedOperations(items, overdrafts) },
        onConfirm = onConfirm,
        onDismiss = onCancel,
    )
}

@Composable
private fun DeleteAllConfirmDialog(onConfirm: () -> Unit, onCancel: () -> Unit) {
    ConfirmDeleteDialog(
        title = "Delete all operations",
        message = "Delete all standalone operations, generated mandatory rows, transfers, and debt-linked operation rows? Matching debt payment history rows will be removed too. Unsupported rows will be kept.",
        confirmLabel = "Delete all",
        onConfirm = onConfirm,
        onDismiss = onCancel,
    )
}

@Composable
internal fun DeleteSelectedOperationsConfirmDialog(
    items: List<OperationJournalItem>,
    selectedCount: Int,
    overdrafts: List<WalletOverdraft>,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete selected operations",
        message = "Delete $selectedCount selected operations and transfers?",
        extraContent = { DeletedOperations(items, overdrafts) },
        confirmLabel = "Delete selected",
        confirmEnabled = selectedCount > 0,
        onConfirm = onConfirm,
        onDismiss = onCancel,
    )
}

@Composable
private fun ExportOperationsConfirmDialog(onConfirm: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { LText("Export operations") },
        text = {
            Column(Modifier.dialogWidth(LedgeraDialogWidth.confirm).formKeyboardNavigation(onCancel, onConfirm)) {
                LText(
                "Export creates a readable file with financial data. Save it only to a trusted location."
                )
            }
        },
        confirmButton = {
            Button(onClick = onConfirm) { LText("Export") }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { LText("Cancel") }
        },
    )
}

@Composable
private fun ImportPreviewDialog(
    preview: OperationImportResult,
    path: String,
    submitting: Boolean,
    engineError: String?,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { LText("Import preview") },
        text = {
            Column(
                Modifier.width(DialogContentWidth).heightIn(max = 420.dp).verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, onConfirm),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(chosenFileLabel(path), style = MaterialTheme.typography.bodySmall)
                LText("Rows to import: ${preview.imported}")
                LText("Rows skipped: ${preview.skipped}")
                if (preview.errors.isNotEmpty()) {
                    LText("First errors", fontWeight = FontWeight.Medium)
                    preview.errors.take(5).forEach { error ->
                        LImportRowError(error)
                    }
                }
                if (preview.blockingErrors) {
                    LErrorText(
                        "This preview has blocking validation errors. Fix the file and run preview again.",
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                FormErrors(engineError)
                Caption("Current standalone operations and transfers will be replaced. Verified debt-linked rows replace their source operation rows; unsupported linked rows are kept.")
            }
        },
        confirmButton = {
            Button(onClick = onConfirm, enabled = !submitting && preview.imported > 0 && !preview.blockingErrors) {
                LText("Import")
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel, enabled = !submitting) { LText("Cancel") }
        },
    )
}

@Composable
private fun OperationRow(
    item: OperationJournalItem,
    selected: Boolean,
    selectiveDeleteMode: Boolean,
    onClick: () -> Unit,
    onOpenDebt: (String, Long?) -> Unit,
    onOpenTemplate: (String, Long?) -> Unit,
    /** 0..1: how strongly the row flashes after it was saved from a dialog. */
    flash: Float = 0f,
) {
    val localization = LocalAppLocalization.current
    val containerColor = CardDefaults.cardColors().containerColor
    Card(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = !selectiveDeleteMode || item.bulkSelectable, onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = flashedColor(containerColor, flash)),
    ) {
        Row(Modifier.padding(LedgeraSpacing.md), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            if (selectiveDeleteMode) {
                Checkbox(
                    checked = selected,
                    onCheckedChange = { onClick() },
                    enabled = item.bulkSelectable,
                )
            }
            Column(Modifier.weight(1f)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    // The title takes what is left and ellipsizes; the amount always stays on one line.
                    Row(
                        Modifier.weight(1f),
                        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
                    ) {
                        item.wallet?.let { WalletBadge(it, 24.dp) }
                        if (item.transferId != null) {
                            LText(
                                item.title,
                                modifier = Modifier.weight(1f, fill = false),
                                style = MaterialTheme.typography.titleSmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        } else {
                            Text(
                                item.title.systemDisplayName(),
                                modifier = Modifier.weight(1f, fill = false),
                                style = MaterialTheme.typography.titleSmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        item.targetWallet?.let { WalletBadge(it, 24.dp) }
                    }
                    Text(
                        RegionFormatRuntime.localizeNumbersIn(journalAmountText(item)),
                        modifier = Modifier.padding(start = LedgeraSpacing.sm),
                        maxLines = 1,
                        softWrap = false,
                        color = when (item.amountKind) {
                            "income" -> ledgerIncomeColor()
                            "expense", "mandatory_expense" -> ledgerExpenseColor()
                            "transfer" -> MaterialTheme.colorScheme.primary
                            else -> MaterialTheme.colorScheme.onSurface
                        },
                        style = MaterialTheme.typography.titleSmall,
                    )
                }
                Spacer(Modifier.height(LedgeraSpacing.xs))
                LText(
                    "${DateValidation.formatForDisplay(item.metaDate)} · ${localization.text(item.metaType)} · ${item.metaWallet.systemDisplayName()}",
                    color = Ledgera.colors.muted,
                    style = MaterialTheme.typography.bodySmall,
                )
                if (item.linkedLabel != null) {
                    val label = localization.text(item.linkedLabel)
                    when {
                        // While rows are being ticked a click only ticks.
                        selectiveDeleteMode -> Caption(item.linkedLabel)
                        item.debtKey != null -> LinkText(label, "Show debt", onClick = { onOpenDebt(item.debtKey, item.selectableRecordId) })
                        item.templateKey != null ->
                            LinkText(label, "Show template", onClick = { onOpenTemplate(item.templateKey, item.selectableRecordId) })
                        else -> Caption(item.linkedLabel)
                    }
                }
                if (selectiveDeleteMode && !item.bulkSelectable) {
                    Caption("Linked record is kept")
                }
                if (item.note.isNotBlank()) {
                    Text(item.note)
                }
                if (item.tags.isNotEmpty()) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
                        modifier = Modifier.padding(top = LedgeraSpacing.xxs),
                    ) {
                        item.tags.forEach { tag ->
                            val chipColor = item.tagColors[tag.lowercase()]
                                ?.toComposeTagColor()
                                ?: MaterialTheme.colorScheme.outline
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(percent = 50))
                                    .background(chipColor)
                                    .padding(horizontal = 8.dp, vertical = 4.dp),
                            ) {
                                Text(
                                    "#$tag",
                                    color = tagContentColorFor(chipColor),
                                    style = MaterialTheme.typography.labelMedium,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
