package app.ledgera.budget

import app.ledgera.localization.regionNumber

import app.ledgera.localization.regionDecimal

import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.validation.DateValidation
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FloatingActionButton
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.unit.dp
import app.ledgera.model.BudgetResultItem
import app.ledgera.ui.AutocompleteTextField
import app.ledgera.ui.LedgerDateField
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester

@Composable
fun BudgetScreen(viewModel: BudgetViewModel, modifier: Modifier = Modifier) {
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
    Box(modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            LText("Budget", style = MaterialTheme.typography.headlineLarge)
            state.error?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
            BudgetList(state, viewModel)
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(onClick = viewModel::openEditLimit, enabled = state.selectedBudgetId != null) { LText("Edit limit") }
                OutlinedButton(onClick = viewModel::requestDelete, enabled = state.selectedBudgetId != null) { LText("Delete") }
                TextButton(onClick = viewModel::refresh) { LText("Refresh") }
            }
        }
        FloatingActionButton(onClick = viewModel::openCreateDialog, modifier = Modifier.align(androidx.compose.ui.Alignment.BottomEnd).padding(28.dp)) { LText("+") }
    }
    state.createDraft?.let { draft ->
        BudgetCreateDialog(state, draft, viewModel)
    }
    state.editLimitBudgetId?.let {
        val initialFocus = rememberInitialFocusRequester()
        AlertDialog(
            onDismissRequest = viewModel::closeEditLimit,
            title = { LText("Edit budget limit") },
            text = {
                Column(
                    modifier = Modifier.formKeyboardNavigation(viewModel::closeEditLimit, viewModel::saveEditLimit),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        state.editLimit,
                        viewModel::updateEditLimit,
                        label = { LText("Limit") },
                        singleLine = true,
                        modifier = Modifier.focusRequester(initialFocus),
                    )
                    state.error?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
                }
            },
            confirmButton = { Button(onClick = viewModel::saveEditLimit) { LText("Save") } },
            dismissButton = { TextButton(onClick = viewModel::closeEditLimit) { LText("Cancel") } },
        )
    }
    state.deleteBudgetId?.let { id ->
        AlertDialog(
            onDismissRequest = viewModel::closeDelete,
            title = { LText("Delete budget?") },
            text = { Column(Modifier.formKeyboardNavigation(viewModel::closeDelete, viewModel::deleteBudget)) { LText("The selected budget and its tracking result will be removed.") } },
            confirmButton = { Button(onClick = viewModel::deleteBudget) { LText("Delete") } },
            dismissButton = { TextButton(onClick = viewModel::closeDelete) { LText("Cancel") } },
        )
    }
}

@Composable
private fun BudgetList(state: BudgetUiState, viewModel: BudgetViewModel) {
    Card(Modifier.fillMaxWidth().heightIn(min = 160.dp, max = 560.dp)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            LText("Budgets", style = MaterialTheme.typography.titleMedium)
            if (state.loading && state.results.isEmpty()) CircularProgressIndicator()
            else if (state.results.isEmpty()) LText("No budgets found.")
            else LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(state.results, key = { it.budget.id }) { result ->
                    BudgetRow(result, state.selectedBudgetId == result.budget.id) { viewModel.selectBudget(result.budget.id) }
                }
            }
        }
    }
}

@Composable
private fun BudgetRow(result: BudgetResultItem, selected: Boolean, onClick: () -> Unit) {
    val localization = LocalAppLocalization.current
    val visualState = budgetVisualState(result.status, result.paceStatus)
    val tone = when (visualState) {
        "overspent" -> MaterialTheme.colorScheme.error
        "overpace" -> MaterialTheme.colorScheme.secondary
        "future", "expired" -> MaterialTheme.colorScheme.onSurfaceVariant
        else -> MaterialTheme.colorScheme.primary
    }
    Card(
        Modifier.fillMaxWidth().clickable(onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surface),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                LText("${localization.text(result.budget.scopeType)}: ${result.budget.scopeValue}", style = MaterialTheme.typography.titleMedium)
                Text(result.budget.limitBase.regionNumber(), style = MaterialTheme.typography.titleMedium)
            }
            LText("${DateValidation.formatForDisplay(result.budget.startDate)} -> ${DateValidation.formatForDisplay(result.budget.endDate)} · ${localization.text(result.status)}")
            LText("Spent ${result.spentBase} · Remaining ${result.remainingBase}")
            LinearProgressIndicator({ (result.usagePct / 100.0).coerceIn(0.0, 1.0).toFloat() }, Modifier.fillMaxWidth(), color = tone)
            LText("${result.usagePct.formatOne()}% used · ${localization.text(visualState)}", color = tone)
            result.forecastStatusKey?.let { key -> LText(forecastText(key, result), style = MaterialTheme.typography.bodySmall) }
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
    else -> "Forecast remaining: ${result.forecastRemainingBase ?: "-"}"
}

private fun Double.formatOne(): String = this.regionDecimal(1)

@Composable
private fun BudgetCreateDialog(state: BudgetUiState, draft: BudgetDraft, viewModel: BudgetViewModel) {
    val initialFocus = rememberInitialFocusRequester()
    AlertDialog(
        onDismissRequest = viewModel::closeCreateDialog,
        title = { LText("New budget") },
        text = {
            Column(
                modifier = Modifier.formKeyboardNavigation(viewModel::closeCreateDialog, viewModel::createBudget),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(draft.scopeType == "category", { viewModel.updateDraft(draft.copy(scopeType = "category", scopeValue = "")) }, label = { LText("Category") })
                    FilterChip(draft.scopeType == "tag", { viewModel.updateDraft(draft.copy(scopeType = "tag", scopeValue = "")) }, label = { LText("Tag") })
                }
                AutocompleteTextField(
                    draft.scopeValue,
                    { viewModel.updateDraft(draft.copy(scopeValue = it)) },
                    if (draft.scopeType == "tag") "Tag" else "Category",
                    state.suggestions,
                    Modifier.fillMaxWidth(),
                    textFieldModifier = Modifier.focusRequester(initialFocus),
                    showSuggestionsOnBlank = false,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    LedgerDateField(draft.startDate, { viewModel.updateDraft(draft.copy(startDate = it)) }, "From", Modifier.weight(1f), required = true, allowFuture = true, showErrorOutline = false, showErrorText = false)
                    LedgerDateField(draft.endDate, { viewModel.updateDraft(draft.copy(endDate = it)) }, "To", Modifier.weight(1f), required = true, allowFuture = true, showErrorOutline = false, showErrorText = false)
                }
                OutlinedTextField(draft.limitBase, { viewModel.updateDraft(draft.copy(limitBase = it)) }, label = { LText("Limit") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(draft.includeMandatory, { viewModel.updateDraft(draft.copy(includeMandatory = !draft.includeMandatory)) }, label = { LText("Include mandatory") })
                }
                state.error?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = { Button(onClick = viewModel::createBudget) { LText("Create") } },
        dismissButton = { TextButton(onClick = viewModel::closeCreateDialog) { LText("Cancel") } },
    )
}
