package app.ledgera.budget

import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.shortWhen
import app.ledgera.ui.LedgerTextField
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.ExpandingCard
import app.ledgera.ui.followExpanding
import app.ledgera.ui.FormProblem
import app.ledgera.ui.FieldPair
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.ui.AdaptiveRow
import app.ledgera.localization.regionAmount

import app.ledgera.localization.regionDecimal

import app.ledgera.localization.LText
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.formProperties
import app.ledgera.ui.openFormProperties
import app.ledgera.validation.DateValidation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.OperationFilter
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.AutocompleteTextField
import app.ledgera.ui.Caption
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.DestructiveOutlinedButton
import app.ledgera.ui.EmptyState
import app.ledgera.ui.FigureText
import app.ledgera.ui.FormErrors
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.createButtonPadding
import app.ledgera.ui.SectionCard
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.LedgerDateField
import app.ledgera.operations.ScrollToRow
import app.ledgera.operations.interruptibleScroll
import app.ledgera.shell.PlaceScroll
import app.ledgera.shell.rememberPlaceListState
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen

@Composable
fun BudgetScreen(
    viewModel: BudgetViewModel,
    scroll: PlaceScroll,
    onOpenRecords: (OperationFilter) -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val pendingShortcut by shortcutController.pendingCommand
    val dialogOpen = state.createDraft != null || state.editLimitBudgetId != null || state.deleteBudgetId != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    LaunchedEffect(pendingShortcut) {
        when (pendingShortcut) {
            ShortcutCommand.BudgetCreate -> { shortcutController.consume(ShortcutCommand.BudgetCreate); viewModel.openCreateDialog() }
            ShortcutCommand.BudgetEdit -> { shortcutController.consume(ShortcutCommand.BudgetEdit); viewModel.openEditLimit() }
            ShortcutCommand.BudgetDelete -> { shortcutController.consume(ShortcutCommand.BudgetDelete); viewModel.requestDelete() }
            else -> Unit
        }
    }
    val viewOnly = LocalViewOnly.current
    val chosen = state.selectedBudgetId != null
    val phone = LocalPhoneLayout.current
    PageScaffold(
        modifier = modifier,
        loading = state.loading,
        create = if (viewOnly) emptyList() else listOf(PageAction("New budget", onClick = viewModel::openCreateDialog)),
        menu = listOfNotNull(
            // A phone has them under the budget itself.
            PageAction("Edit limit", enabled = chosen, onClick = viewModel::openEditLimit).takeUnless { viewOnly || phone },
            PageAction("Delete", enabled = chosen, onClick = viewModel::requestDelete).takeUnless { viewOnly || phone },
            PageAction("Refresh", onClick = viewModel::refresh),
        ),
        toolbar = {
            WhenEditable {
                Button(onClick = viewModel::openCreateDialog) { LText("New budget") }
                OutlinedButton(onClick = viewModel::openEditLimit, enabled = chosen) { LText("Edit limit") }
                DestructiveOutlinedButton(onClick = viewModel::requestDelete, label = "Delete", enabled = chosen)
            }
            TextButton(onClick = viewModel::refresh) { LText("Refresh") }
        },
    ) {
        BudgetList(state, viewModel, scroll, onOpenRecords, Modifier.weight(1f))
    }
    state.createDraft?.let { draft ->
        BudgetCreateDialog(state, draft, viewModel)
    }
    state.editLimitBudgetId?.let {
        val initialFocus = rememberInitialFocusRequester()
        AlertDialog(
            onDismissRequest = viewModel::closeEditLimit,
            properties = openFormProperties(state.formTouched),
            title = { LText("Edit budget limit") },
            text = {
                Column(
                    modifier = Modifier.dialogWidth(LedgeraDialogWidth.confirm).verticalScroll(rememberScrollState()).formKeyboardNavigation(viewModel::closeEditLimit, viewModel::saveEditLimit),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
                ) {
                    if (state.changedElsewhere) ChangedElsewhereNotice(viewModel::takeChangedLimit)
                    LedgerTextField(
                        state.editLimit,
                        viewModel::updateEditLimit,
                        label = { LText("Limit") },
                        keyboardOptions = AmountKeyboard,
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                    )
                    FormErrors(state.error)
                }
            },
            confirmButton = { Button(onClick = viewModel::saveEditLimit) { LText("Save") } },
            dismissButton = { TextButton(onClick = viewModel::closeEditLimit) { LText("Cancel") } },
        )
    }
    state.deleteBudgetId?.let {
        ConfirmDeleteDialog(
            title = "Delete budget?",
            message = "The selected budget and its tracking result will be removed.",
            onConfirm = viewModel::deleteBudget,
            onDismiss = viewModel::closeDelete,
        )
    }
}

@Composable
private fun BudgetList(
    state: BudgetUiState,
    viewModel: BudgetViewModel,
    scroll: PlaceScroll,
    onOpenRecords: (OperationFilter) -> Unit,
    modifier: Modifier = Modifier,
) {
    val listState = rememberPlaceListState(scroll, ready = state.results.isNotEmpty())
    ScrollToRow(state.scrollToBudgetId, listState, scroll, { id -> state.results.indexOfFirst { it.budget.id == id } }, viewModel::budgetShown)
    // On a computer the actions are in the toolbar.
    val openBudgetId = state.selectedBudgetId.takeIf { LocalPhoneLayout.current && !LocalViewOnly.current }
    LaunchedEffect(openBudgetId) {
        if (openBudgetId == null || state.scrollToBudgetId != null) return@LaunchedEffect
        interruptibleScroll { listState.followExpanding(state.results.indexOfFirst { it.budget.id == openBudgetId }) }
    }
    SectionCard("Budgets", modifier.shortWhen(state.results.isEmpty())) {
        if (state.loading && state.results.isEmpty()) CircularProgressIndicator()
        else if (state.results.isEmpty()) EmptyState("No budgets found")
        else LazyColumn(
            state = listState,
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            contentPadding = createButtonPadding(),
        ) {
            items(state.results, key = { it.budget.id }) { result ->
                val open = openBudgetId == result.budget.id
                BudgetRow(
                    result,
                    open = open,
                    marked = state.selectedBudgetId == result.budget.id,
                    onOpenRecords,
                    onClick = { if (open) viewModel.clearSelection() else viewModel.selectBudget(result.budget.id) },
                    actions = {
                        OutlinedButton(onClick = viewModel::openEditLimit) { LText("Edit limit") }
                        DestructiveOutlinedButton(onClick = viewModel::requestDelete, label = "Delete")
                    },
                )
            }
        }
    }
}

@Composable
private fun BudgetRow(
    result: BudgetResultItem,
    open: Boolean,
    marked: Boolean,
    onOpenRecords: (OperationFilter) -> Unit,
    onClick: () -> Unit,
    /** The buttons under the open budget. */
    actions: @Composable () -> Unit,
) {
    val localization = LocalAppLocalization.current
    val visualState = budgetVisualState(result.status, result.paceStatus)
    val tone = when (visualState) {
        "overspent" -> MaterialTheme.colorScheme.error
        "overpace" -> Ledgera.colors.warning
        "future", "expired" -> Ledgera.colors.muted
        else -> MaterialTheme.colorScheme.primary
    }
    ExpandingCard(
        open = open,
        marked = marked,
        flash = 0f,
        onClick = onClick,
        details = {
            FlowRow(
                Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.md, vertical = LedgeraSpacing.sm),
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
            ) { actions() }
        },
    ) {
        Column(Modifier.padding(LedgeraSpacing.md), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
            AdaptiveRow(
                Modifier.fillMaxWidth(),
                minLeadingWidth = 120.dp,
                leading = { LText("${localization.text(result.budget.scopeType)}: ${result.budget.shownScope(localization)}", style = MaterialTheme.typography.titleSmall) },
                trailing = { Text(result.budget.limitBase.regionAmount(), style = MaterialTheme.typography.titleSmall, maxLines = 1) },
            )
            Text(
                "${DateValidation.formatForDisplay(result.budget.startDate)} → ${DateValidation.formatForDisplay(result.budget.endDate)}",
                color = Ledgera.colors.muted,
                style = MaterialTheme.typography.bodySmall,
            )
            FlowRow {
                FigureText(
                    localization.text("Spent ${result.spentBase.regionAmount()}"),
                    result.spentFilter,
                    onOpenRecords,
                    oneLine = false,
                )
                Text(" · ${localization.text("Remaining ${result.remainingBase.regionAmount()}")}")
            }
            LinearProgressIndicator(
                { (result.usagePct / 100.0).coerceIn(0.0, 1.0).toFloat() },
                Modifier.fillMaxWidth(),
                color = tone,
                trackColor = MaterialTheme.colorScheme.outlineVariant,
            )
            LText("${result.usagePct.formatOne()}% used · ${localization.text(visualState)}", color = tone, style = MaterialTheme.typography.labelLarge)
            result.forecastStatusKey?.let { key -> Caption(forecastText(key, result)) }
        }
    }
}

internal fun budgetVisualState(status: String, paceStatus: String): String = when (status.lowercase()) {
    "future" -> "future"
    "expired" -> "expired"
    else -> paceStatus
}

private fun forecastText(key: String, result: BudgetResultItem): String = when (key) {
    "budget.forecast.overspend_in_days" -> "Forecast: overspend in ${result.forecastDaysLeft ?: 0} days"
    "budget.forecast.overspend" -> "Forecast: overspend"
    else -> "Forecast remaining: ${result.forecastRemainingBase?.regionAmount() ?: "-"}"
}

private fun BudgetItem.shownScope(localization: AppLocalization): String =
    if (scopeType == "category") localization.systemName(scopeValue) else scopeValue

private fun Double.formatOne(): String = this.regionDecimal(1)

@Composable
internal fun BudgetCreateDialog(state: BudgetUiState, draft: BudgetDraft, viewModel: BudgetViewModel) {
    val problem = viewModel.validateDraft(draft)
    val localization = LocalAppLocalization.current
    val byCategory = draft.scopeType == "category"
    val initialFocus = rememberInitialFocusRequester()
    FormDialog(
        onDismissRequest = viewModel::closeCreateDialog,
        properties = formProperties(draft),
        title = { LText("New budget") },
        text = {
            Column(
                modifier = Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(viewModel::closeCreateDialog, viewModel::createBudget),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    FilterChip(draft.scopeType == "category", { viewModel.updateDraft(draft.copy(scopeType = "category", scopeValue = "")) }, label = { LText("Category") })
                    FilterChip(draft.scopeType == "tag", { viewModel.updateDraft(draft.copy(scopeType = "tag", scopeValue = "")) }, label = { LText("Tag") })
                }
                AutocompleteTextField(
                    // Categories the engine itself names are shown, and may be typed, as in the journal.
                    if (byCategory) localization.systemName(draft.scopeValue) else draft.scopeValue,
                    { viewModel.updateDraft(draft.copy(scopeValue = if (byCategory) localization.storedCategory(it, state.suggestions) else it)) },
                    if (draft.scopeType == "tag") "Tag" else "Category",
                    if (byCategory) state.suggestions.map(localization::systemName).distinct() else state.suggestions,
                    Modifier.fillMaxWidth(),
                    textFieldModifier = Modifier.focusOnOpen(initialFocus),
                    showSuggestionsOnBlank = false,
                )
                FieldPair(
                    { half -> LedgerDateField(draft.startDate, { viewModel.updateDraft(draft.copy(startDate = it)) }, "From", half, required = true, allowFuture = true, showErrorOutline = false, showErrorText = false) },
                    { half -> LedgerDateField(draft.endDate, { viewModel.updateDraft(draft.copy(endDate = it)) }, "To", half, required = true, allowFuture = true, showErrorOutline = false, showErrorText = false) },
                )
                LedgerTextField(draft.limitBase, { viewModel.updateDraft(draft.copy(limitBase = it)) }, label = { LText("Limit") }, keyboardOptions = AmountKeyboard, singleLine = true, modifier = Modifier.fillMaxWidth())
                Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    FilterChip(
                        draft.countsMandatory,
                        { viewModel.updateDraft(draft.copy(includeMandatory = !draft.includeMandatory)) },
                        label = { LText("Include mandatory") },
                        enabled = !draft.onlyMandatory,
                    )
                }
                Caption(if (draft.countsMandatory) "Mandatory payments count in this budget" else "Mandatory payments do not count in this budget")
                if (state.error == null) FormProblem(problem)
                FormErrors(state.error)
            }
        },
        confirmButton = { Button(onClick = viewModel::createBudget, enabled = problem == null && !state.loading) { LText("Create") } },
        dismissButton = { TextButton(onClick = viewModel::closeCreateDialog) { LText("Cancel") } },
    )
}
