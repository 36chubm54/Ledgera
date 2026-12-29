package app.ledgera.mandatory

import app.ledgera.ui.ChipRow
import app.ledgera.ui.chosenFileLabel
import app.ledgera.ui.SaveTarget
import androidx.compose.foundation.text.KeyboardOptions
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.ui.LImportRowError
import app.ledgera.ui.AdaptiveRow
import app.ledgera.localization.regionAmount

import app.ledgera.localization.LText
import app.ledgera.localization.systemDisplayName
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.EmptyState
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.MoreActionsButton
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.createButtonPadding
import app.ledgera.ui.SectionCard
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.formProperties
import app.ledgera.ui.openFormProperties
import app.ledgera.ui.wideDialogWidth
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryAddToRecordsDraft
import app.ledgera.model.MandatoryTemplateDraft
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.OperationFilter
import app.ledgera.model.WalletOption
import app.ledgera.operations.ScrollToRow
import app.ledgera.operations.interruptibleScroll
import app.ledgera.operations.revealCentered
import app.ledgera.operations.RowHighlight
import app.ledgera.operations.flashedColor
import app.ledgera.operations.rememberRowFlash
import app.ledgera.ui.LinkText
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.AutocompleteTextField
import app.ledgera.shell.PlaceScroll
import app.ledgera.shell.rememberPlaceListState
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.ui.WalletBadge
import app.ledgera.validation.DateValidation

interface MandatoryFileActions {
    /** Asks for a file; without one [onChosen] is not called. On Android the answer comes later. */
    fun openImportPath(onChosen: (path: String) -> Unit)
    fun saveExportPath(onChosen: (SaveTarget) -> Unit)
}

object NoMandatoryFileActions : MandatoryFileActions {
    override fun openImportPath(onChosen: (path: String) -> Unit) = Unit
    override fun saveExportPath(onChosen: (SaveTarget) -> Unit) = Unit
}

@Composable
fun MandatoryScreen(
    viewModel: MandatoryViewModel,
    scroll: PlaceScroll,
    onOpenRecords: (OperationFilter) -> Unit,
    modifier: Modifier = Modifier,
    fileActions: MandatoryFileActions = NoMandatoryFileActions,
) {
    val state by viewModel.state.collectAsState()
    val pendingState by viewModel.pendingPayments.state.collectAsState()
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
        // The data is LedgerRefresh's business; a message from the last visit is not shown again.
        viewModel.clearFeedback()
    }

    Box(modifier = modifier.fillMaxSize()) {
        val viewOnly = LocalViewOnly.current
        val menu = listOfNotNull(
            PageAction("Import", enabled = !state.inProgress) { fileActions.openImportPath(viewModel::previewImportMandatory) }
                .takeUnless { viewOnly },
            PageAction("Export", enabled = !state.inProgress) { confirmExport = true },
            PageAction("Delete all", enabled = !state.inProgress, onClick = viewModel::requestDeleteAllTemplates)
                .takeUnless { viewOnly },
        )
        val waiting: @Composable () -> Unit = {
            OutlinedButton(onClick = viewModel.pendingPayments::open, enabled = !state.inProgress) {
                LText("Waiting auto-payments: ${pendingState.waitingCount}")
            }
        }
        PageScaffold(
            loading = state.loading,
            create = if (viewOnly) emptyList() else listOf(PageAction("Add template", onClick = viewModel::openCreateDialog)),
            menu = menu,
            // Without waiting payments it only takes a line of a phone.
            phoneToolbar = { if (!viewOnly && pendingState.waitingCount > 0) waiting() },
            toolbar = {
                WhenEditable {
                    Button(onClick = viewModel::openCreateDialog) { LText("Add mandatory template") }
                    waiting()
                }
                MoreActionsButton(menu, enabled = !state.inProgress)
            },
        ) {
            MandatoryListCard(
                scroll = scroll,
                templates = state.templates,
                wallets = state.wallets,
                selectedTemplateId = state.selectedTemplateId,
                loading = state.loading,
                scrollToTemplateId = state.scrollToTemplateId,
                onScrolled = viewModel::templateShown,
                highlight = state.highlight,
                onHighlightShown = viewModel::highlightShown,
                onSelect = viewModel::selectTemplate,
                onOpenRecords = onOpenRecords,
                onCreate = viewModel::openCreateDialog,
                modifier = Modifier.weight(1f),
            )
        }

        state.editDraft?.let { draft ->
            MandatoryTemplateDialog(
                draft = draft,
                wallets = state.wallets,
                baseCurrency = state.baseCurrency,
                categorySuggestions = state.categorySuggestions,
                touched = state.formTouched,
                changedElsewhere = state.changedElsewhere,
                onTakeChangedVersion = viewModel::takeChangedVersion,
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

        if (state.deleteTemplateId != null) {
            DeleteMandatoryTemplateDialog(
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
                    fileActions.saveExportPath(viewModel::exportMandatory)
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
    scroll: PlaceScroll,
    templates: List<MandatoryTemplateItem>,
    wallets: List<WalletOption>,
    selectedTemplateId: Long?,
    loading: Boolean,
    scrollToTemplateId: Long?,
    onScrolled: () -> Unit,
    highlight: RowHighlight<Long>?,
    onHighlightShown: (RowHighlight<Long>) -> Unit,
    onSelect: (Long) -> Unit,
    onOpenRecords: (OperationFilter) -> Unit,
    onCreate: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val listState = rememberPlaceListState(scroll, ready = templates.isNotEmpty())
    ScrollToRow(scrollToTemplateId, listState, scroll, { id -> templates.indexOfFirst { it.id == id } }, onScrolled)
    val flash = rememberRowFlash(highlight, onHighlightShown) { id ->
        val index = templates.indexOfFirst { it.id == id }
        if (index < 0) return@rememberRowFlash
        scroll.awaitRestored()
        interruptibleScroll { listState.revealCentered(index) }
    }
    SectionCard("Mandatory templates", modifier) {
            if (loading && templates.isEmpty()) {
                CircularProgressIndicator()
            } else if (templates.isEmpty()) {
                EmptyState("No mandatory templates found in the selected database")
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    contentPadding = createButtonPadding(),
                ) {
                    items(templates, key = { it.id }) { template ->
                        MandatoryTemplateRow(
                            template = template,
                            wallet = wallets.firstOrNull { it.id == template.walletId },
                            selected = selectedTemplateId == template.id,
                            flash = flash.of(template.id),
                            onClick = { onSelect(template.id) },
                            onOpenRecords = onOpenRecords,
                        )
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
    flash: Float,
    onClick: () -> Unit,
    onOpenRecords: (OperationFilter) -> Unit,
) {
    val localization = LocalAppLocalization.current
    Card(
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick),
        colors = CardDefaults.cardColors(
            containerColor = flashedColor(
                if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surface,
                flash,
            ),
        ),
    ) {
        AdaptiveRow(
            Modifier.fillMaxWidth().padding(LedgeraSpacing.md),
            spacing = LedgeraSpacing.md,
            leading = {
                Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
                    Text(template.note, style = MaterialTheme.typography.titleSmall)
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        wallet?.let { WalletBadge(it, 24.dp) }
                        Text("${template.category} · ${localization.text(template.period)} · ${wallet?.name ?: localization.text("Unknown wallet")}")
                    }
                    Caption(if (template.autoPay) "Auto-pay anchor ${DateValidation.formatForDisplay(template.date)}" else "Manual template")
                    template.paymentsFilter?.let { filter ->
                        LinkText(localization.text("Show payments"), onClick = { onOpenRecords(filter) })
                    }
                }
            },
            trailing = {
                Text("${template.amountBase.regionAmount()} ${template.amountBase.currency}", style = MaterialTheme.typography.titleSmall, maxLines = 1)
            },
        )
    }
}

@Composable
internal fun MandatoryTemplateDialog(
    draft: MandatoryTemplateDraft,
    wallets: List<WalletOption>,
    baseCurrency: String,
    categorySuggestions: List<String>,
    touched: Boolean = false,
    changedElsewhere: Boolean = false,
    onTakeChangedVersion: () -> Unit = {},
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
        MandatoryValidation.validateUpdateDraft(draft, baseCurrency)
    }
    FormDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        properties = if (draft.id == null) formProperties(draft.typed) else openFormProperties(touched),
        title = {
            LText(
                when {
                    LocalViewOnly.current -> "View only"
                    draft.id == null -> "Add mandatory template"
                    else -> "Edit mandatory template"
                },
            )
        },
        text = {
            Column(
                Modifier.wideDialogWidth()
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (changedElsewhere) ChangedElsewhereNotice(onTakeChangedVersion)
                WalletChips(
                    title = "Wallet",
                    wallets = wallets,
                    selectedWalletId = draft.walletId,
                    onSelected = { onDraftChange(draft.copy(walletId = it)) },
                )
                val showOriginal = draft.id == null || draft.isForeign(baseCurrency)
                if (showOriginal) {
                    SingleLineField(
                        value = draft.amountOriginal,
                        onValueChange = { onDraftChange(draft.copy(amountOriginal = it)) },
                        label = "Amount",
                        keyboardOptions = AmountKeyboard,
                        modifier = Modifier.focusOnOpen(initialFocus),
                    )
                    SingleLineField(
                        value = draft.currency,
                        onValueChange = { onDraftChange(draft.copy(currency = MandatoryValidation.normalizeCurrency(it))) },
                        label = "Currency",
                        enabled = draft.id == null,
                    )
                }
                SingleLineField(
                    value = draft.amountBase,
                    onValueChange = { if (draft.id != null) onDraftChange(draft.copy(amountBase = it)) },
                    label = if (showOriginal) "Amount in base currency" else "Amount",
                    keyboardOptions = AmountKeyboard,
                    enabled = draft.id != null,
                    modifier = if (showOriginal) Modifier else Modifier.focusOnOpen(initialFocus),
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
                    modifier = Modifier.fillMaxWidth(),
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
                FormErrors(validationError, engineError)
            }
        },
        confirmButton = {
            WhenEditable {
                Button(onClick = onSubmit, enabled = !submitting && validationError == null) {
                    LText(if (draft.id == null) "Create" else "Save")
                }
            }
        },
        dismissButton = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                WhenEditable {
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
                }
                TextButton(onClick = onCancel, enabled = !submitting) {
                    LText("Cancel")
                }
            }
        },
    )
}

@Composable
internal fun AddMandatoryToRecordsDialog(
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
    FormDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        properties = formProperties(draft),
        title = { LText("Add mandatory template to records") },
        text = {
            Column(
                Modifier.wideDialogWidth()
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                WalletChips(
                    title = "Wallet",
                    wallets = wallets,
                    selectedWalletId = draft.walletId,
                    onSelected = { onDraftChange(draft.copy(walletId = it)) },
                )
                LedgerDateField(
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                    value = draft.date,
                    onValueChange = { onDraftChange(draft.copy(date = it)) },
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                FormErrors(validationError, engineError)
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
    engineError: String?,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete mandatory template?",
        message = "Delete selected mandatory template? Existing operation rows are kept.",
        onConfirm = onConfirm,
        onDismiss = onCancel,
        submitting = submitting,
        error = engineError,
    )
}

@Composable
private fun DeleteAllMandatoryTemplatesDialog(
    engineError: String?,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete all mandatory templates?",
        message = "Delete all mandatory templates? Existing operation rows are kept.",
        confirmLabel = "Delete all",
        onConfirm = onConfirm,
        onDismiss = onCancel,
        submitting = submitting,
        error = engineError,
    )
}

@Composable
private fun ExportMandatoryConfirmDialog(onConfirm: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { LText("Export mandatory templates") },
        text = {
            Column(Modifier.dialogWidth(LedgeraDialogWidth.confirm).formKeyboardNavigation(onCancel, onConfirm)) {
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
                Modifier.wideDialogWidth().verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, onConfirm),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                Text(chosenFileLabel(path), style = MaterialTheme.typography.bodySmall)
                LText("Templates to import: ${preview.imported}")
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
                Caption("Current mandatory templates will be replaced. Generated operation rows are kept.")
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
internal fun WalletChips(
    title: String,
    wallets: List<WalletOption>,
    selectedWalletId: Long,
    onSelected: (Long) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field)) {
        LText(title, style = MaterialTheme.typography.labelLarge)
        ChipRow(Modifier.fillMaxWidth()) {
            wallets.forEach { wallet ->
                val selected = wallet.id == selectedWalletId
                if (selected) {
                    Button(onClick = { onSelected(wallet.id) }) {
                        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
                            WalletBadge(wallet, 20.dp)
                            Text("${wallet.name.systemDisplayName()} · ${wallet.currency}")
                        }
                    }
                } else {
                    OutlinedButton(onClick = { onSelected(wallet.id) }) {
                        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm), verticalAlignment = Alignment.CenterVertically) {
                            WalletBadge(wallet, 20.dp)
                            Text("${wallet.name.systemDisplayName()} · ${wallet.currency}")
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
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field)) {
        LText("Period", style = MaterialTheme.typography.labelLarge)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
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
internal fun SingleLineField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
) {
    OutlinedTextField(
        value = value,
        onValueChange = { onValueChange(it.lineSequence().firstOrNull().orEmpty()) },
        label = { LText(label) },
        keyboardOptions = keyboardOptions,
        singleLine = true,
        enabled = enabled,
        modifier = modifier.fillMaxWidth().shortcutTextInput(),
    )
}
