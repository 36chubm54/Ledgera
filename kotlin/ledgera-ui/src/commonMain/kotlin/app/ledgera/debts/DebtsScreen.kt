package app.ledgera.debts

import app.ledgera.ui.Expanding
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.followExpanding
import app.ledgera.ui.ExpandingCard
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.draw.clip
import androidx.compose.material3.FilterChip
import app.ledgera.ui.shortWhen
import app.ledgera.ui.LedgerTextField
import app.ledgera.ui.CheckRow
import app.ledgera.ui.FormProblem
import app.ledgera.ui.WalletSelector
import app.ledgera.ui.formMaxHeight
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.localization.regionAmount

import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.formProperties
import app.ledgera.ui.openFormProperties
import app.ledgera.validation.DateValidation
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.AdaptiveRow
import app.ledgera.ui.MoreActionsButton
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.Caption
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.DestructiveOutlinedButton
import app.ledgera.ui.EmptyState
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LinkText
import app.ledgera.operations.ScrollToRow
import app.ledgera.operations.interruptibleScroll
import app.ledgera.operations.revealCentered
import app.ledgera.operations.RowHighlight
import app.ledgera.operations.rememberRowFlash
import app.ledgera.ui.OverdraftWarning
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.createButtonPadding
import app.ledgera.ui.SectionCard
import app.ledgera.ui.wideDialogWidth
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.shell.PlaceScroll
import app.ledgera.shell.rememberPlaceListState
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.model.DebtActionDraft
import app.ledgera.model.DebtDraft
import app.ledgera.model.DebtEditDraft
import app.ledgera.model.DebtItem
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
import app.ledgera.ui.LedgerDateField
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DebtsScreen(viewModel: DebtsViewModel, scroll: PlaceScroll, onOpenRecord: (String) -> Unit, modifier: Modifier = Modifier) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val pendingShortcut by shortcutController.pendingCommand
    val dialogOpen = state.createDraft != null || state.editDraft != null || state.actionDraft != null || state.deleteDebtId != null || state.deletePayment != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    LaunchedEffect(pendingShortcut) {
        when (pendingShortcut) {
            ShortcutCommand.DebtCreate -> { shortcutController.consume(ShortcutCommand.DebtCreate); viewModel.openCreateDialog("debt") }
            ShortcutCommand.DebtPay -> { shortcutController.consume(ShortcutCommand.DebtPay); viewModel.openDebtAction("payment") }
            ShortcutCommand.DebtWriteOff -> { shortcutController.consume(ShortcutCommand.DebtWriteOff); viewModel.openDebtAction("write_off") }
            ShortcutCommand.DebtDelete -> { shortcutController.consume(ShortcutCommand.DebtDelete); viewModel.requestDeleteSelectedDebt() }
            else -> Unit
        }
    }
    LaunchedEffect(Unit) {
        // The data is LedgerRefresh's business; a message from the last visit is not shown again.
        viewModel.clearFeedback()
    }

    Box(modifier = modifier.fillMaxSize()) {
        PageScaffold(
            loading = state.loading,
            create = if (LocalViewOnly.current) emptyList() else listOf(
                PageAction("Add debt") { viewModel.openCreateDialog("debt") },
                PageAction("Add loan") { viewModel.openCreateDialog("loan") },
            ),
            toolbar = {
                WhenEditable {
                    Button(onClick = { viewModel.openCreateDialog("debt") }) { LText("Add debt") }
                    OutlinedButton(onClick = { viewModel.openCreateDialog("loan") }) { LText("Add loan") }
                }
            },
        ) {
            val phone = LocalPhoneLayout.current
            val selectedDebt = state.debts.firstOrNull { it.id == state.selectedDebtId }
            // A phone shows the payments under the debt itself, once it is tapped or a link opens it.
            var openDebtId by rememberSaveable { mutableStateOf<Long?>(null) }
            LaunchedEffect(state.scrollToDebtId) { state.scrollToDebtId?.let { openDebtId = it } }
            val actions: @Composable (DebtItem?) -> Unit = { debt ->
                DebtActions(
                    selectedDebt = debt,
                    onPay = { viewModel.openDebtAction("payment") },
                    onWriteOff = { viewModel.openDebtAction("write_off") },
                    onClose = { viewModel.openDebtAction("close") },
                    onEdit = viewModel::openEditDialog,
                    onDeleteDebt = viewModel::requestDeleteSelectedDebt,
                )
            }
            val list: @Composable (Modifier) -> Unit = { paneModifier ->
                DebtsListCard(
                    scroll = scroll,
                    debts = state.debts,
                    selectedDebtId = state.selectedDebtId,
                    loading = state.loading,
                    scrollToDebtId = state.scrollToDebtId,
                    onScrolled = viewModel::debtShown,
                    highlight = state.highlight,
                    onHighlightShown = viewModel::highlightShown,
                    onSelectDebt = { id ->
                        val opened = phone && openDebtId == id && state.selectedDebtId == id
                        openDebtId = id.takeUnless { opened }
                        if (!opened && !(phone && state.selectedDebtId == id)) viewModel.selectDebt(id)
                    },
                    modifier = paneModifier,
                    openDebtId = openDebtId?.takeIf { phone && it == state.selectedDebtId },
                    details = { debt, open ->
                        // While it closes, the debt keeps its payments: the state already has those of the next one.
                        val kept = remember { arrayOf(state.selectedHistory) }
                        if (open) kept[0] = state.selectedHistory
                        val history = kept[0]
                        val inset = Modifier.padding(horizontal = PaymentInset)
                        FlowRow(inset, horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action)) { actions(debt) }
                        if (history.isEmpty()) {
                            Box(inset) { Caption("No payments registered for ${debt.contactName}") }
                        }
                        history.forEach { payment ->
                            PaymentRow(payment, debt.currency, onOpenRecord, onDelete = { viewModel.requestDeletePayment(payment) }, inDebt = true)
                        }
                    },
                )
            }
            if (phone) {
                list(Modifier.weight(1f))
            } else {
                Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.section)) {
                    list(Modifier.weight(1f).fillMaxHeight())
                    DebtHistoryCard(
                        selectedDebt = selectedDebt,
                        history = state.selectedHistory,
                        actions = { actions(selectedDebt) },
                        onDeletePayment = viewModel::requestDeletePayment,
                        onOpenRecord = onOpenRecord,
                        modifier = Modifier.weight(1f).fillMaxHeight().shortWhen(state.debts.isEmpty()),
                    )
                }
            }
        }

        state.createDraft?.let { draft ->
            CreateDebtDialog(
                draft = draft,
                wallets = state.wallets,
                baseCurrency = state.baseCurrency,
                engineError = state.error,
                submitting = state.createInProgress,
                onDraftChange = viewModel::updateDraft,
                onSubmit = viewModel::createDebt,
                onCancel = viewModel::closeCreateDialog,
            )
        }

        state.editDraft?.let { draft ->
            EditDebtDialog(
                draft = draft,
                engineError = state.error,
                submitting = state.editInProgress,
                touched = state.formTouched,
                changedElsewhere = state.changedElsewhere,
                onTakeChangedVersion = viewModel::takeChangedVersion,
                onDraftChange = viewModel::updateEditDraft,
                onSubmit = viewModel::saveDebtEdit,
                onCancel = viewModel::closeEditDialog,
            )
        }

        state.actionDraft?.let { draft ->
            DebtActionDialog(
                draft = draft,
                wallets = state.wallets,
                selectedDebt = state.debts.firstOrNull { it.id == draft.debtId },
                engineError = state.error,
                submitting = state.actionInProgress,
                onDraftChange = viewModel::updateActionDraft,
                onSubmit = viewModel::submitDebtAction,
                onCancel = viewModel::closeActionDialog,
            )
        }

        state.deleteDebtId?.let { debtId ->
            state.debts.firstOrNull { it.id == debtId }?.let { debt ->
                DeleteDebtConfirmDialog(
                    debt = debt,
                    engineError = state.error,
                    submitting = state.deleteInProgress,
                    onConfirm = viewModel::deleteSelectedDebt,
                    onCancel = viewModel::closeDeleteDebtDialog,
                )
            }
        }

        state.deletePayment?.let { payment ->
            val deletedRecordId = payment.recordId.takeIf { state.deleteLinkedRecord }
            val overdrafts by produceState(emptyList<WalletOverdraft>(), deletedRecordId) {
                value = deletedRecordId?.let { viewModel.overdraftsAfterDelete(it) }.orEmpty()
            }
            DeletePaymentConfirmDialog(
                payment = payment,
                overdrafts = overdrafts,
                deleteLinkedRecord = state.deleteLinkedRecord,
                overpaid = state.debts.any { it.id == payment.debtId && it.overpaidAmount != null },
                engineError = state.error,
                submitting = state.deleteInProgress,
                onDeleteLinkedRecordChange = viewModel::updateDeleteLinkedRecord,
                onConfirm = viewModel::deleteSelectedPayment,
                onCancel = viewModel::closeDeletePaymentDialog,
            )
        }
    }
}

@Composable
private fun DebtsListCard(
    scroll: PlaceScroll,
    debts: List<DebtItem>,
    selectedDebtId: Long?,
    loading: Boolean,
    scrollToDebtId: Long?,
    onScrolled: () -> Unit,
    highlight: RowHighlight<Long>?,
    onHighlightShown: (RowHighlight<Long>) -> Unit,
    onSelectDebt: (Long) -> Unit,
    modifier: Modifier = Modifier,
    /** The debt that shows its [details] under itself, on a phone. */
    openDebtId: Long? = null,
    details: @Composable ColumnScope.(DebtItem, open: Boolean) -> Unit = { _, _ -> },
) {
    val listState = rememberPlaceListState(scroll, ready = debts.isNotEmpty())
    ScrollToRow(scrollToDebtId, listState, scroll, { id -> debts.indexOfFirst { it.id == id } }, onScrolled)
    val flash = rememberRowFlash(highlight, onHighlightShown) { id ->
        val index = debts.indexOfFirst { it.id == id }
        if (index < 0) return@rememberRowFlash
        scroll.awaitRestored()
        interruptibleScroll { listState.revealCentered(index) }
    }
    // One debt closes at the moment the next one opens, in its whole height: the rows under them move once.
    var expandedDebtId by remember { mutableStateOf(openDebtId.takeUnless { loading }) }
    LaunchedEffect(openDebtId, loading) {
        if (openDebtId == null || !loading) expandedDebtId = openDebtId
        if (openDebtId == null || loading || scrollToDebtId != null) return@LaunchedEffect
        interruptibleScroll { listState.followExpanding(debts.indexOfFirst { it.id == openDebtId }) }
    }
    val phone = LocalPhoneLayout.current
    SectionCard("Open and closed debts", modifier.shortWhen(debts.isEmpty())) {
            if (loading && debts.isEmpty()) {
                CircularProgressIndicator()
            } else if (debts.isEmpty()) {
                EmptyState("No debts or loans found in the selected database")
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    contentPadding = createButtonPadding(),
                ) {
                    items(debts, key = { it.id }) { debt ->
                        DebtRow(
                            debt = debt,
                            selected = debt.id == if (phone) openDebtId else selectedDebtId,
                            flash = flash.of(debt.id),
                            onClick = { onSelectDebt(debt.id) },
                            open = debt.id == openDebtId,
                            expanded = debt.id == expandedDebtId,
                            details = details,
                        )
                    }
                }
            }
    }
}

@Composable
private fun DebtRow(
    debt: DebtItem,
    selected: Boolean,
    flash: Float,
    onClick: () -> Unit,
    /** The one the person has chosen; it is [expanded] when its payments are read. */
    open: Boolean,
    expanded: Boolean,
    details: @Composable ColumnScope.(DebtItem, open: Boolean) -> Unit,
) {
    val localization = LocalAppLocalization.current
    ExpandingCard(
        open = expanded,
        marked = selected,
        flash = flash,
        onClick = onClick,
        details = {
            Column(
                // The rest of the inset is inside of the payments, for the shape that darkens under a finger.
                Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.md - PaymentInset, vertical = LedgeraSpacing.md),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            ) { details(debt, open) }
        },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(LedgeraSpacing.md),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
        ) {
            AdaptiveRow(
                Modifier.fillMaxWidth(),
                // Beside a long amount a phone broke the names in the middle of a word.
                minLeadingWidth = if (LocalPhoneLayout.current) 120.dp else 96.dp,
                leading = { Text(debt.contactName, style = MaterialTheme.typography.titleSmall) },
                trailing = {
                    Text(
                        "${debt.remainingAmount.regionAmount()} / ${debt.totalAmount.regionAmount()} ${debt.currency}",
                        style = MaterialTheme.typography.titleSmall,
                    )
                },
            )
            LText("${localization.text(debt.kindLabel())} · ${localization.text(debt.status)} · created ${DateValidation.formatForDisplay(debt.createdAt)}")
            debt.closedAt?.let {
                LText("closed ${DateValidation.formatForDisplay(it)}", color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
            }
            debt.overpaidAmount?.let { excess ->
                LText(
                    "Overpaid by ${excess.regionAmount()} ${debt.currency}: payments were probably recorded on two devices. Check the history and delete the extra one.",
                    color = Ledgera.colors.warning,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

/** What can be done with the selected debt. */
@Composable
private fun DebtActions(
    selectedDebt: DebtItem?,
    onPay: () -> Unit,
    onWriteOff: () -> Unit,
    onClose: () -> Unit,
    onEdit: () -> Unit,
    onDeleteDebt: () -> Unit,
) {
    val actionsEnabled = selectedDebt != null && selectedDebt.status != "closed"
    WhenEditable {
        Button(onClick = onPay, enabled = actionsEnabled) { LText("Pay") }
        OutlinedButton(onClick = onWriteOff, enabled = actionsEnabled) { LText("Write off") }
        if (LocalPhoneLayout.current) {
            MoreActionsButton(
                listOfNotNull(
                    PageAction("Close", onClick = onClose).takeIf { actionsEnabled },
                    PageAction("Edit", onClick = onEdit),
                    PageAction("Delete debt", onClick = onDeleteDebt),
                ),
                enabled = selectedDebt != null,
            )
        } else {
            OutlinedButton(onClick = onClose, enabled = actionsEnabled) { LText("Close") }
            OutlinedButton(onClick = onEdit, enabled = selectedDebt != null) { LText("Edit") }
            DestructiveOutlinedButton(onClick = onDeleteDebt, label = "Delete debt", enabled = selectedDebt != null)
        }
    }
}

@Composable
private fun DebtHistoryCard(
    selectedDebt: DebtItem?,
    history: List<DebtPaymentItem>,
    actions: @Composable RowScope.() -> Unit,
    onDeletePayment: (DebtPaymentItem) -> Unit,
    onOpenRecord: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    SectionCard("History", modifier, actions = actions) {
        if (selectedDebt == null) {
            EmptyState("Select a debt or loan to view history", Modifier.verticalScroll(rememberScrollState()))
        } else if (history.isEmpty()) {
            EmptyState("No payments registered for ${selectedDebt.contactName}", Modifier.verticalScroll(rememberScrollState()))
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            ) {
                items(history, key = { it.id }) { payment ->
                    PaymentRow(payment, selectedDebt.currency, onOpenRecord, onDelete = { onDeletePayment(payment) })
                }
            }
        }
    }
}

private val PaymentInset = LedgeraSpacing.sm

@Composable
internal fun PaymentRow(
    payment: DebtPaymentItem,
    currency: String,
    onOpenRecord: (String) -> Unit,
    onDelete: () -> Unit,
    /** Under its debt on a phone, which already gives it a card. All of it opens the operation: a finger misses the link. */
    inDebt: Boolean = false,
) {
    val localization = LocalAppLocalization.current
    val showOperation = localization.text("Show operation")
    val open = payment.recordKey?.takeIf { inDebt }?.let { key ->
        Modifier.clip(MaterialTheme.shapes.small).clickable(onClickLabel = showOperation, role = Role.Button) { onOpenRecord(key) }
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = Ledgera.colors.row),
    ) {
        AdaptiveRow(
            Modifier.fillMaxWidth().then(open ?: Modifier)
                .then(if (inDebt) Modifier.padding(horizontal = PaymentInset, vertical = LedgeraSpacing.xs) else Modifier.padding(LedgeraSpacing.md)),
            spacing = LedgeraSpacing.md,
            minLeadingWidth = 96.dp,
            leading = {
                Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxs)) {
                    LText(payment.operationType)
                    Text(
                        if (payment.isWriteOff) {
                            "${DateValidation.formatForDisplay(payment.paymentDate)} · ${localization.text("Write-off")}"
                        } else {
                            DateValidation.formatForDisplay(payment.paymentDate)
                        },
                        color = Ledgera.colors.muted,
                        style = MaterialTheme.typography.bodySmall,
                    )
                    payment.recordKey?.let { key ->
                        LinkText(showOperation, onClick = { onOpenRecord(key) })
                    }
                }
            },
            trailing = {
                Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md), verticalAlignment = Alignment.CenterVertically) {
                    Text("${payment.principalPaid.regionAmount()} $currency", style = MaterialTheme.typography.titleSmall, maxLines = 1)
                    WhenEditable {
                        TextButton(
                            onClick = onDelete,
                            contentPadding = if (inDebt) PaddingValues(horizontal = LedgeraSpacing.sm) else ButtonDefaults.TextButtonContentPadding,
                            colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                        ) {
                            LText("Delete", maxLines = 1)
                        }
                    }
                }
            },
        )
    }
}

@Composable
private fun DeleteDebtConfirmDialog(
    debt: DebtItem,
    engineError: String?,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = if (debt.kind == "loan") "Delete loan" else "Delete debt",
        message = "Delete selected debt or loan? Linked operation rows will be kept as standalone records. Payment history will be removed.",
        onConfirm = onConfirm,
        onDismiss = onCancel,
        submitting = submitting,
        error = engineError,
    ) {
        Text("${debt.contactName} · ${debt.remainingAmount.regionAmount()} / ${debt.totalAmount.regionAmount()} ${debt.currency}")
    }
}

@Composable
internal fun DeletePaymentConfirmDialog(
    payment: DebtPaymentItem,
    overdrafts: List<WalletOverdraft>,
    deleteLinkedRecord: Boolean,
    overpaid: Boolean,
    engineError: String?,
    submitting: Boolean,
    onDeleteLinkedRecordChange: (Boolean) -> Unit,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete payment",
        message = "Delete selected payment? The debt or loan remaining amount will be recalculated.",
        onConfirm = onConfirm,
        onDismiss = onCancel,
        submitting = submitting,
        error = engineError,
        input = deleteLinkedRecord,
    ) {
        Text("${DateValidation.formatForDisplay(payment.paymentDate)} · ${payment.principalPaid.regionAmount()}")
        if (payment.recordId != null) {
            Column {
                CheckRow("Delete linked operation row too", deleteLinkedRecord, enabled = !submitting, onChange = onDeleteLinkedRecordChange)
                // The app cannot tell a payment written down twice from a second real one, so the person ticks the box.
                Expanding(overpaid && !deleteLinkedRecord) {
                    LText(
                        "If this payment was recorded twice, delete its operation too. Otherwise the extra amount stays in the journal and in the wallet balance.",
                        Modifier.padding(top = LedgeraSpacing.sm),
                        color = Ledgera.colors.warning,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
            OverdraftWarning(overdrafts)
        } else {
            Caption("This payment has no linked operation row")
        }
    }
}

@Composable
private fun CreateDebtDialog(
    draft: DebtDraft,
    wallets: List<WalletOption>,
    baseCurrency: String,
    engineError: String?,
    submitting: Boolean,
    onDraftChange: (DebtDraft) -> Unit,
    onSubmit: () -> Unit,
    onCancel: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    val validationError = DebtsValidation.validateCreateDraft(draft, baseCurrency)
    FormDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        properties = formProperties(draft),
        title = { LText(if (draft.kind == "loan") "Add loan" else "Add debt") },
        text = {
            Column(
                Modifier.wideDialogWidth()
                    .formMaxHeight(640.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                WalletSelector(wallets, draft.walletId, { onDraftChange(draft.copy(walletId = it.id)) })
                KindSelector(draft, onDraftChange)
                LedgerTextField(
                    value = draft.contactName,
                    onValueChange = { onDraftChange(draft.copy(contactName = it.lineSafe())) },
                    label = { LText("Contact") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                )
                LedgerDateField(
                    value = draft.createdAt,
                    onValueChange = { onDraftChange(draft.copy(createdAt = it.lineSafe())) },
                    modifier = Modifier.fillMaxWidth(),
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                LedgerTextField(
                    value = draft.amount,
                    onValueChange = { onDraftChange(draft.copy(amount = it.lineSafe())) },
                    label = { LText("Amount") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                LedgerTextField(
                    value = draft.currency,
                    onValueChange = { onDraftChange(draft.copy(currency = it.lineSafe().uppercase())) },
                    label = { LText("Currency") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                LedgerTextField(
                    value = draft.note,
                    onValueChange = { onDraftChange(draft.copy(note = it.lineSafe())) },
                    label = { LText("Note") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (engineError != null) FormErrors(engineError) else FormProblem(validationError)
            }
        },
        confirmButton = {
            Button(onClick = onSubmit, enabled = !submitting && validationError == null) {
                LText(if (submitting) "Saving..." else "Create")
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
private fun EditDebtDialog(
    draft: DebtEditDraft,
    engineError: String?,
    submitting: Boolean,
    touched: Boolean,
    changedElsewhere: Boolean,
    onTakeChangedVersion: () -> Unit,
    onDraftChange: (DebtEditDraft) -> Unit,
    onSubmit: () -> Unit,
    onCancel: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    val validationError = DebtsValidation.validateEditDraft(draft)
    FormDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        properties = openFormProperties(touched),
        title = { LText(if (draft.kind == "loan") "Edit loan" else "Edit debt") },
        text = {
            Column(
                Modifier.wideDialogWidth()
                    .formMaxHeight(560.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (changedElsewhere) ChangedElsewhereNotice(onTakeChangedVersion)
                LedgerTextField(
                    value = draft.contactName,
                    onValueChange = { onDraftChange(draft.copy(contactName = it.lineSafe())) },
                    label = { LText("Contact") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                )
                LedgerDateField(
                    value = draft.createdAt,
                    onValueChange = { onDraftChange(draft.copy(createdAt = it.lineSafe())) },
                    modifier = Modifier.fillMaxWidth(),
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                LedgerTextField(
                    value = draft.amount,
                    onValueChange = {
                        if (!draft.closed) {
                            onDraftChange(draft.copy(amount = it.lineSafe()))
                        }
                    },
                    label = { LText("Amount") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                    readOnly = draft.closed,
                    modifier = Modifier.fillMaxWidth(),
                )
                Caption(
                    if (draft.closed) {
                        "The amount of a closed debt can't be changed."
                    } else {
                        "Payments stay as they are: the remaining amount changes by the same difference. The opening operation row is updated too."
                    }
                )
                if (engineError != null) FormErrors(engineError) else FormProblem(validationError)
            }
        },
        confirmButton = {
            Button(onClick = onSubmit, enabled = !submitting && validationError == null) {
                LText(if (submitting) "Saving..." else "Save")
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
private fun DebtActionDialog(
    draft: DebtActionDraft,
    wallets: List<WalletOption>,
    selectedDebt: DebtItem?,
    engineError: String?,
    submitting: Boolean,
    onDraftChange: (DebtActionDraft) -> Unit,
    onSubmit: () -> Unit,
    onCancel: () -> Unit,
) {
    val requiresWallet = draft.action != "write_off"
    val validationError = DebtsValidation.validateActionDraft(draft, requiresWallet)
    val initialFocus = rememberInitialFocusRequester()
    val title = when (draft.action) {
        "write_off" -> "Write off debt"
        "close" -> "Close debt"
        else -> "Register payment"
    }
    FormDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        properties = formProperties(draft),
        title = { LText(title) },
        text = {
            Column(
                Modifier.wideDialogWidth()
                    .formMaxHeight(560.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) onSubmit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                selectedDebt?.let {
                    LText("${it.contactName} · ${it.remainingAmount.regionAmount()} ${it.currency} remaining")
                }
                if (requiresWallet) {
                    WalletSelector(wallets, draft.walletId, { onDraftChange(draft.copy(walletId = it.id)) })
                }
                LedgerDateField(
                    value = draft.paymentDate,
                    onValueChange = { onDraftChange(draft.copy(paymentDate = it.lineSafe())) },
                    modifier = Modifier.fillMaxWidth(),
                    label = "Date",
                    allowFuture = false,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                LedgerTextField(
                    value = draft.amount,
                    onValueChange = {
                        if (draft.action != "close") {
                            onDraftChange(draft.copy(amount = it.lineSafe()))
                        }
                    },
                    label = { LText(if (draft.action == "close") "Remaining amount" else "Amount") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                    readOnly = draft.action == "close",
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                )
                if (draft.action != "write_off") {
                    LedgerTextField(
                        value = draft.note,
                        onValueChange = { onDraftChange(draft.copy(note = it.lineSafe())) },
                        label = { LText("Note") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (engineError != null) FormErrors(engineError) else FormProblem(validationError)
            }
        },
        confirmButton = {
            Button(onClick = onSubmit, enabled = !submitting && validationError == null) {
                LText(if (submitting) "Saving..." else "Save")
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
private fun KindSelector(draft: DebtDraft, onDraftChange: (DebtDraft) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
        FilterChip(draft.kind == "debt", { onDraftChange(draft.copy(kind = "debt")) }, label = { LText("Debt") })
        FilterChip(draft.kind == "loan", { onDraftChange(draft.copy(kind = "loan")) }, label = { LText("Loan") })
    }
}

private fun DebtItem.kindLabel(): String =
    if (kind == "loan") "loan" else "debt"

private fun String.lineSafe(): String =
    lineSequence().firstOrNull().orEmpty()
