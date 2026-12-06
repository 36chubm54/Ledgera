package app.ledgera.mandatory

import app.ledgera.localization.regionNumber

import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FloatingActionButton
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
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryAddToRecordsDraft
import app.ledgera.model.MandatoryTemplateDraft
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.WalletOption
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.AutocompleteTextField
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.ui.WalletBadge
import app.ledgera.validation.DateValidation

interface MandatoryFileActions {
    fun openImportPath(): String?
    fun saveExportPath(): String?
}

object NoMandatoryFileActions : MandatoryFileActions {
    override fun openImportPath(): String? = null
    override fun saveExportPath(): String? = null
}

@Composable
fun MandatoryScreen(
    viewModel: MandatoryViewModel,
    modifier: Modifier = Modifier,
    fileActions: MandatoryFileActions = NoMandatoryFileActions,
) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val pendingShortcut by shortcutController.pendingCommand
    val dialogOpen = state.editDraft != null || state.addToRecordsDraft != null || state.deleteTemplateId != null || state.confirmDeleteAll || state.importPreview != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    LaunchedEffect(pendingShortcut) {
        when (pendingShortcut) {
            ShortcutCommand.MandatoryCreate -> { shortcutController.consume(ShortcutCommand.MandatoryCreate); viewModel.openCreateDialog() }
            ShortcutCommand.MandatoryEdit -> { shortcutController.consume(ShortcutCommand.MandatoryEdit); state.selectedTemplateId?.let(viewModel::selectTemplate) }
            ShortcutCommand.MandatoryDelete -> { shortcutController.consume(ShortcutCommand.MandatoryDelete); viewModel.requestDeleteSelectedTemplate() }
            ShortcutCommand.MandatoryAddToRecords -> { shortcutController.consume(ShortcutCommand.MandatoryAddToRecords); viewModel.openAddToRecordsDialog() }
            else -> Unit
        }
    }
    var confirmExport by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        viewModel.refresh()
    }

    Box(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        LText("Mandatory", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.Bold)

        MandatoryListCard(
            templates = state.templates,
                wallets = state.wallets,
                selectedTemplateId = state.selectedTemplateId,
                loading = state.loading,
                onSelect = viewModel::selectTemplate,
                modifier = Modifier.weight(0.66f),
            )
            MandatoryActionsCard(
                selected = state.templates.firstOrNull { it.id == state.selectedTemplateId },
                inProgress = state.inProgress,
                onApplyAutoPay = viewModel::applyAutoPayments,
                onImport = { viewModel.previewImportMandatory(fileActions.openImportPath()) },
                onExport = { confirmExport = true },
                onDeleteAll = viewModel::requestDeleteAllTemplates,
                modifier = Modifier.weight(0.34f),
            )
        }

        FloatingActionButton(
            modifier = Modifier.align(Alignment.BottomEnd).padding(32.dp),
            onClick = viewModel::openCreateDialog,
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary,
        ) {
            LText("+", style = MaterialTheme.typography.headlineMedium)
        }

        state.editDraft?.let { draft ->
            MandatoryTemplateDialog(
                draft = draft,
                wallets = state.wallets,
                baseCurrency = state.baseCurrency,
                categorySuggestions = state.categorySuggestions,
                engineError = state.error,
                submitting = state.inProgress,
                onDraftChange = viewModel::updateDraft,
                onSubmit = viewModel::saveTemplate,
                onAddToRecords = if (draft.id != null) viewModel::openAddToRecordsDialog else null,
                onDelete = if (draft.id != null) viewModel::requestDeleteSelectedTemplate else null,
                onCancel = viewModel::closeEditDialog,
            )
        }

        state.addToRecordsDraft?.let { draft ->
            AddMandatoryToRecordsDialog(
                draft = draft,
                wallets = state.wallets,
                engineError = state.error,
                submitting = state.inProgress,
                onDraftChange = viewModel::updateAddToRecordsDraft,
                onSubmit = viewModel::addToRecords,
                onCancel = viewModel::closeAddToRecordsDialog,
            )
        }

        state.deleteTemplateId?.let { templateId ->
            DeleteMandatoryTemplateDialog(
                templateId = templateId,
                engineError = state.error,
                submitting = state.inProgress,
                onConfirm = viewModel::deleteSelectedTemplate,
                onCancel = viewModel::closeDeleteTemplateDialog,
            )
        }

        if (state.confirmDeleteAll) {
            DeleteAllMandatoryTemplatesDialog(
                engineError = state.error,
                submitting = state.inProgress,
                onConfirm = viewModel::deleteAllTemplates,
                onCancel = viewModel::closeDeleteAllDialog,
            )
        }

        if (confirmExport) {
            ExportMandatoryConfirmDialog(
                onConfirm = {
                    confirmExport = false
                    viewModel.exportMandatory(fileActions.saveExportPath())
                },
                onCancel = { confirmExport = false },
            )
        }

        state.importPreview?.let { preview ->
            ImportMandatoryPreviewDialog(
                preview = preview,
                path = state.importPath.orEmpty(),
                submitting = state.loading,
                engineError = state.error,
                onConfirm = viewModel::confirmImportMandatory,
                onCancel = viewModel::cancelImportPreview,
            )
        }
    }
}

@Composable
private fun MandatoryListCard(
    templates: List<MandatoryTemplateItem>,
    wallets: List<WalletOption>,
    selectedTemplateId: Long?,
    loading: Boolean,
    onSelect: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            LText("Mandatory templates", style = MaterialTheme.typography.titleMedium)
            if (loading && templates.isEmpty()) {
                CircularProgressIndicator()
            } else if (templates.isEmpty()) {
                LText("No mandatory templates found in the selected database.")
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(templates, key = { it.id }) { template ->
                        MandatoryTemplateRow(
                            template = template,
                            wallet = wallets.firstOrNull { it.id == template.walletId },
                            selected = selectedTemplateId == template.id,
                            onClick = { onSelect(template.id) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun MandatoryTemplateRow(
    template: MandatoryTemplateItem,
    wallet: WalletOption?,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    Card(
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick),
        colors = CardDefaults.cardColors(
            containerColor = if (selected) {
                MaterialTheme.colorScheme.primaryContainer
            } else {
                MaterialTheme.colorScheme.surface
            },
        ),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(16.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(template.note, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    wallet?.let { WalletBadge(it, 26.dp) }
                    Text("${template.category} · ${localization.text(template.period)} · ${wallet?.name ?: localization.text("Unknown wallet")}")
                }
                LText(if (template.autoPay) "Auto-pay anchor ${DateValidation.formatForDisplay(template.date)}" else "Manual template")
            }
            Text("${template.amountBase.regionNumber()} ${template.currency}", style = MaterialTheme.typography.titleMedium)
        }
    }
}

@Composable
private fun MandatoryActionsCard(
    selected: MandatoryTemplateItem?,
    inProgress: Boolean,
    onApplyAutoPay: () -> Unit,
    onImport: () -> Unit,
    onExport: () -> Unit,
    onDeleteAll: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            LText("Actions", style = MaterialTheme.typography.titleMedium)
            LText(
                selected?.let { "Selected: ${it.note}" } ?: "Select a mandatory template to add it.",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                OutlinedButton(onClick = onApplyAutoPay, enabled = !inProgress) {
                    LText("Apply auto-pay")
                }
                OutlinedButton(onClick = onImport, enabled = !inProgress) {
                    LText("Import")
                }
                OutlinedButton(onClick = onExport, enabled = !inProgress) {
                    LText("Export")
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                TextButton(onClick = onDeleteAll, enabled = !inProgress) {
                    LText("Delete all")
                }
            }
        }
    }
}

@Composable
private fun MandatoryTemplateDialog(
    draft: MandatoryTemplateDraft,
    wallets: List<WalletOption>,
    baseCurrency: String,
    categorySuggestions: List<String>,
    engineError: String?,
    submitting: Boolean,
    onDraftChange: (MandatoryTemplateDraft) -> Unit,
    onSubmit: () -> Unit,
    onAddToRecords: (() -> Unit)?,
    onDelete: (() -> Unit)?,
    onCancel: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    val validationError = if (draft.id == null) {
        MandatoryValidation.validateCreateDraft(draft, baseCurrency)
    } else {
        MandatoryValidation.validateUpdateDraft(draft)
    }
    AlertDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        title = { LText(if (draft.id == null) "Add mandatory template" else "Edit mandatory template") },
        text = {
            Column(
                Modifier.widthIn(min = 420.dp, max = 560.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                WalletChips(
                    title = "Wallet",
                    wallets = wallets,
                    selectedWalletId = draft.walletId,
                    onSelected = { onDraftChange(draft.copy(walletId = it)) },
                )
                if (draft.id == null) {
                    SingleLineField(
                        value = draft.amountOriginal,
                        onValueChange = { onDraftChange(draft.copy(amountOriginal = it)) },
                        label = "Amount",
                        modifier = Modifier.focusRequester(initialFocus),
                    )
                    SingleLineField(
                        value = draft.currency,
                        onValueChange = { onDraftChange(draft.copy(currency = MandatoryValidation.normalizeCurrency(it))) },
                        label = "Currency",
                    )
                }
                SingleLineField(
                    value = draft.amountBase,
                    onValueChange = { if (draft.id != null) onDraftChange(draft.copy(amountBase = it)) },
                    label = "Amount in base currency",
                    enabled = draft.id != null,
                    modifier = if (draft.id != null) Modifier.focusRequester(initialFocus) else Modifier,
                )
                AutocompleteTextField(
                    value = draft.category,
                    onValueChange = { onDraftChange(draft.copy(category = it)) },
                    label = "Category",
                    suggestions = categorySuggestions,
                    enabled = draft.id == null,
                )
                SingleLineField(
                    value = draft.note,
                    onValueChange = { onDraftChange(draft.copy(note = it)) },
                    label = "Note",
                    enabled = draft.id == null,
                )
                PeriodChips(draft.period) { onDraftChange(draft.copy(period = it)) }
                LedgerDateField(
                    value = draft.date,
                    onValueChange = { onDraftChange(draft.copy(date = it)) },
                    label = "Auto-pay anchor",
                    required = false,
                    allowFuture = true,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                LText(
                    if (draft.date.isBlank()) {
                        "Auto-pay disabled"
                    } else {
                        "Auto-pay enabled from ${formatDateForInputHint(draft.date)}"
                    },
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                validationError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
                engineError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            Button(onClick = onSubmit, enabled = !submitting && validationError == null) {
                LText(if (draft.id == null) "Create" else "Save")
            }
        },
        dismissButton = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                onAddToRecords?.let { addToRecords ->
                    OutlinedButton(onClick = addToRecords, enabled = !submitting) {
                        LText("Add to records")
                    }
                }
                onDelete?.let { delete ->
                    OutlinedButton(onClick = delete, enabled = !submitting) {
                        LText("Delete")
                    }
                }
                TextButton(onClick = onCancel, enabled = !submitting) {
                    LText("Cancel")
                }
            }
        },
    )
}

@Composable
private fun AddMandatoryToRecordsDialog(
    draft: MandatoryAddToRecordsDraft,
    wallets: List<WalletOption>,
    engineError: String?,
    submitting: Boolean,
    onDraftChange: (MandatoryAddToRecordsDraft) -> Unit,
    onSubmit: () -> Unit,
    onCancel: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    val validationError = MandatoryValidation.validateAddToRecordsDraft(draft)
    AlertDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        title = { LText("Add mandatory template to records") },
        text = {
            Column(
                Modifier.widthIn(min = 420.dp, max = 560.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                WalletChips(
                    title = "Wallet",
                    wallets = wallets,
                    selectedWalletId = draft.walletId,
                    onSelected = { onDraftChange(draft.copy(walletId = it)) },
                )
                LedgerDateField(
                    modifier = Modifier.focusRequester(initialFocus),
                    value = draft.date,
                    onValueChange = { onDraftChange(draft.copy(date = it)) },
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                validationError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
                engineError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            Button(onClick = onSubmit, enabled = !submitting && validationError == null) {
                LText("Add")
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel, enabled = !submitting) {
                LText("Cancel")
            }
        },
    )
}

@Composable
private fun DeleteMandatoryTemplateDialog(
    templateId: Long,
    engineError: String?,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        title = { LText("Delete mandatory template?") },
        text = {
            Column(Modifier.formKeyboardNavigation(onCancel, onConfirm), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                LText("Delete selected mandatory template (id=$templateId)? Existing operation rows are kept.")
                engineError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = { Button(onClick = onConfirm, enabled = !submitting) { LText("Delete") } },
        dismissButton = { TextButton(onClick = onCancel, enabled = !submitting) { LText("Cancel") } },
    )
}

@Composable
private fun DeleteAllMandatoryTemplatesDialog(
    engineError: String?,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        title = { LText("Delete all mandatory templates?") },
        text = {
            Column(Modifier.formKeyboardNavigation(onCancel, onConfirm), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                LText("Delete all mandatory templates? Existing operation rows are kept.")
                engineError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = { Button(onClick = onConfirm, enabled = !submitting) { LText("Delete all") } },
        dismissButton = { TextButton(onClick = onCancel, enabled = !submitting) { LText("Cancel") } },
    )
}

@Composable
private fun ExportMandatoryConfirmDialog(onConfirm: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { LText("Export mandatory templates") },
        text = {
            Column(Modifier.formKeyboardNavigation(onCancel, onConfirm)) {
                LText("Export creates a readable file with financial data. Save it only to a trusted location.")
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
private fun ImportMandatoryPreviewDialog(
    preview: MandatoryImportResult,
    path: String,
    submitting: Boolean,
    engineError: String?,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        title = { LText("Import preview") },
        text = {
            Column(
                Modifier.widthIn(min = 420.dp, max = 560.dp).verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, onConfirm),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(path, style = MaterialTheme.typography.bodySmall)
                LText("Templates to import: ${preview.imported}")
                LText("Rows skipped: ${preview.skipped}")
                if (preview.errors.isNotEmpty()) {
                    LText("First errors", fontWeight = FontWeight.SemiBold)
                    preview.errors.take(5).forEach { error ->
                        LErrorText(error, color = MaterialTheme.colorScheme.error)
                    }
                }
                if (preview.blockingErrors) {
                    LErrorText(
                        "This preview has blocking validation errors. Fix the file and run preview again.",
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                engineError?.let { LErrorText(it, color = MaterialTheme.colorScheme.error) }
                LText(
                    "Current mandatory templates will be replaced. Generated operation rows are kept.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        },
        confirmButton = {
            Button(onClick = onConfirm, enabled = !submitting && !preview.blockingErrors) {
                LText("Import")
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel, enabled = !submitting) {
                LText("Cancel")
            }
        },
    )
}

private fun formatDateForInputHint(value: String): String =
    DateValidation.formatYmdToDmy(value).ifBlank { value }

@Composable
private fun WalletChips(
    title: String,
    wallets: List<WalletOption>,
    selectedWalletId: Long,
    onSelected: (Long) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LText(title, style = MaterialTheme.typography.labelLarge)
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            wallets.forEach { wallet ->
                val selected = wallet.id == selectedWalletId
                if (selected) {
                    Button(onClick = { onSelected(wallet.id) }) {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                            WalletBadge(wallet, 22.dp)
                            Text("${wallet.name} · ${wallet.currency}")
                        }
                    }
                } else {
                    OutlinedButton(onClick = { onSelected(wallet.id) }) {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                            WalletBadge(wallet, 22.dp)
                            Text("${wallet.name} · ${wallet.currency}")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PeriodChips(selectedPeriod: String, onSelected: (String) -> Unit) {
    val periods = listOf("daily", "weekly", "monthly", "yearly")
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LText("Period", style = MaterialTheme.typography.labelLarge)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            periods.forEach { period ->
                if (period == selectedPeriod) {
                    Button(onClick = { onSelected(period) }) { LText(period) }
                } else {
                    OutlinedButton(onClick = { onSelected(period) }) { LText(period) }
                }
            }
        }
    }
}

@Composable
private fun SingleLineField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
) {
    OutlinedTextField(
        value = value,
        onValueChange = { onValueChange(it.lineSequence().firstOrNull().orEmpty()) },
        label = { LText(label) },
        singleLine = true,
        enabled = enabled,
        modifier = modifier.fillMaxWidth().shortcutTextInput(),
    )
}
