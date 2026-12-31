package app.ledgera.debts

import kotlinx.coroutines.flow.first
import app.ledgera.shell.keptRow
import app.ledgera.shell.KeptForm
import app.ledgera.shell.KeepsForms
import app.ledgera.localization.inputText
import app.ledgera.bridge.DebtsEngine
import app.ledgera.bridge.KeyedRow
import app.ledgera.bridge.currentVersion
import app.ledgera.bridge.overdraftWarnings
import app.ledgera.model.CreateDebtRequest
import app.ledgera.model.DebtActionDraft
import app.ledgera.model.DebtDraft
import app.ledgera.model.DebtEditDraft
import app.ledgera.model.DebtItem
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.RegisterDebtPaymentRequest
import app.ledgera.model.UpdateDebtRequest
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
import app.ledgera.operations.CreatedRow
import app.ledgera.operations.RowHighlight
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.shell.PlaceRow
import app.ledgera.shell.PlaceRows
import app.ledgera.shell.findIn
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.shell.FollowedRows
import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.ui.FormField
import app.ledgera.ui.LEDGER_CHANGED_ERROR
import app.ledgera.ui.OpenForm
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class DebtsUiState(
    val loading: Boolean = false,
    val debts: List<DebtItem> = emptyList(),
    val selectedDebtId: Long? = null,
    val selectedHistory: List<DebtPaymentItem> = emptyList(),
    /** The debt a link has just opened, until the list has scrolled to it. */
    val scrollToDebtId: Long? = null,
    /** The debt just created, to bring into view and flash once. */
    val highlight: RowHighlight<Long>? = null,
    val wallets: List<WalletOption> = emptyList(),
    val baseCurrency: String = "KZT",
    val createDraft: DebtDraft? = null,
    val createInProgress: Boolean = false,
    val editDraft: DebtEditDraft? = null,
    val editInProgress: Boolean = false,
    val actionDraft: DebtActionDraft? = null,
    val actionInProgress: Boolean = false,
    val deleteDebtId: Long? = null,
    val deletePayment: DebtPaymentItem? = null,
    val deleteLinkedRecord: Boolean = false,
    val deleteInProgress: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    /** The debt open in the edit dialog changed on another device since the dialog opened. */
    val changedElsewhere: Boolean = false,
    /** Something is typed in the edit dialog. */
    val formTouched: Boolean = false,
)

private fun DebtItem.toEditDraft(): DebtEditDraft = DebtEditDraft(
    debtId = id,
    kind = kind,
    contactName = contactName,
    amount = totalAmount.inputText(),
    createdAt = DateValidation.formatForDisplay(createdAt),
    closed = status == "closed",
)

private fun DebtEditDraft.kept(): List<Any?> = listOf(debtId, kind, contactName, amount, createdAt, closed)

private fun keptEditDraft(kept: Any?): DebtEditDraft = (kept as List<*>).let {
    DebtEditDraft(it[0] as Long, it[1] as String, it[2] as String, it[3] as String, it[4] as String, it[5] as Boolean)
}

/** A payment elsewhere changes none of it. */
private val debtFields = arrayOf(
    FormField<DebtEditDraft>({ it.contactName }, { into, from -> into.copy(contactName = from.contactName) }),
    // A closed debt keeps its amount.
    FormField({ it.amount to it.closed }, { into, from -> into.copy(amount = from.amount) }),
    FormField({ it.createdAt }, { into, from -> into.copy(createdAt = from.createdAt) }),
)

internal const val DEBT_CHANGED_ELSEWHERE_GONE_NOTICE = "Another device deleted this debt or loan"

class DebtsViewModel(
    private val engine: DebtsEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
) : LedgerScreen, PlaceRows, KeepsForms {
    private val mutableState = MutableStateFlow(DebtsUiState(loading = true))
    val state: StateFlow<DebtsUiState> = mutableState.asStateFlow()

    private val editForm = OpenForm(*debtFields)

    /** The ledger revision the debts on screen were read at: their ids are the ones of then. */
    private var listedRevision = 0L
    private val listLoads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = listLoads
    private val historyLoads = LatestLoad(scope)

    /** Finds the debt a link or Back leads to in the next load: ids may have changed since. */
    private var pendingDebt: ((List<DebtItem>) -> DebtItem?)? = null

    /** The debt just created, until the reloaded list has it. */
    private val createdDebt = CreatedRow<Long>()

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        editForm.restate { it.copy(createdAt = it.createdAt.reformat()) }
        val current = mutableState.value
        mutableState.value = current.copy(
            createDraft = current.createDraft?.let { it.copy(createdAt = it.createdAt.reformat()) },
            editDraft = current.editDraft?.let { it.copy(createdAt = it.createdAt.reformat()) },
            actionDraft = current.actionDraft?.let { it.copy(paymentDate = it.paymentDate.reformat()) },
        )
    }

    override fun refresh() {
        refresh(notice = null)
    }

    /**
     * The ledger changed: open dialogs, drafts and the message on screen stay as they are.
     */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        load(quiet = true, reportFailure = reportFailure)
        return true
    }

    private fun refresh(notice: String?) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = notice)
        load()
    }

    private fun load(quiet: Boolean = false, reportFailure: Boolean = true) {
        listLoads.launch(
            quiet = quiet,
            reportFailure = reportFailure,
            onFailure = { error -> showLoadError(error, listLoads.loadingAfter(mutableState.value.loading)) },
        ) { isCurrent ->
            val revision = engine.ledgerRevision.value
            val baseCurrency = engine.baseCurrency()
            val wallets = engine.listWallets()
            val debts = engine.listDebts()
            val link = pendingDebt
            val linked = link?.invoke(debts)?.id
            // A debt that is gone by now is not replaced by another one.
            val wanted = if (link != null) linked else mutableState.value.selectedDebtId?.takeIf { selectedId ->
                debts.any { it.id == selectedId }
            } ?: debts.firstOrNull()?.id
            val history = wanted?.let { engine.listDebtPayments(it) }.orEmpty()
            if (!isCurrent()) return@launch
            // Merge into the state as it is now: a dialog opened or a debt picked during
            // the load stays as the user left it.
            val current = mutableState.value
            val followsLink = link != null && pendingDebt === link
            if (followsLink) pendingDebt = null
            val selectedDebtId = if (followsLink) wanted else current.selectedDebtId?.takeIf { selectedId ->
                debts.any { it.id == selectedId }
            } ?: wanted
            val selectedHistory = if (selectedDebtId == wanted) history else current.selectedHistory
            val follow = FollowedRows(
                current.debts, listedRevision, debts, engine, KeyedRow.Debt, { it.id }, { it.key }, { it.looks() },
            )
            listedRevision = revision
            val editDraft = current.editDraft?.let { draft ->
                follow.latest(draft.debtId)?.let { editForm.follow(draft, it.toEditDraft()) }
            }
            val actionDraft = current.actionDraft?.let { draft ->
                follow.same(draft.debtId)?.let { draft.copy(debtId = it.id) }
            }
            val deleteDebtId = current.deleteDebtId?.let { follow.same(it)?.id }
            val deletePayment = current.deletePayment?.let { payment -> selectedHistory.firstOrNull { it.id == payment.id } }
            val debtGone = (current.editDraft != null && editDraft == null) ||
                (current.actionDraft != null && actionDraft == null) ||
                (current.deleteDebtId != null && deleteDebtId == null)
            val highlight = createdDebt.take { id -> debts.any { it.id == id } }
            mutableState.value = current.copy(
                loading = listLoads.loadingAfter(current.loading),
                error = listLoads.errorAfter(current.error),
                debts = debts,
                selectedDebtId = selectedDebtId,
                selectedHistory = selectedHistory,
                scrollToDebtId = if (followsLink) linked else current.scrollToDebtId,
                highlight = highlight ?: current.highlight,
                wallets = wallets,
                baseCurrency = baseCurrency,
                actionDraft = actionDraft,
                deleteDebtId = deleteDebtId,
                deletePayment = deletePayment,
                notice = when {
                    debtGone -> DEBT_CHANGED_ELSEWHERE_GONE_NOTICE
                    current.deletePayment != null && deletePayment == null -> ENTRY_GONE_NOTICE
                    else -> current.notice
                },
            ).withForm(editDraft)
            // Asked for while the payments were being read.
            showPendingDebt()
        }
    }

    /** Selects the debt a link leads to and brings it into view. */
    fun reveal(key: String) {
        pendingDebt = { debts -> debts.firstOrNull { it.key == key } }
        historyLoads.cancel()
        refresh()
    }

    override fun markedRow(): PlaceRow? {
        if (!listLoads.settled) return null
        val debt = mutableState.value.debts.firstOrNull { it.id == mutableState.value.selectedDebtId } ?: return null
        return debt.key?.let { PlaceRow(it, debt.looks(), engine.ledgerRevision.value) }
    }

    override fun returnTo(row: PlaceRow) {
        pendingDebt = { debts -> row.findIn(debts, engine, KeyedRow.Debt, { it.key }, { it.looks() }) }
        if (listLoads.settled) showPendingDebt()
    }

    private fun showPendingDebt() {
        val debt = (pendingDebt ?: return)(mutableState.value.debts)
        pendingDebt = null
        if (debt == null) {
            historyLoads.cancel()
            mutableState.value = mutableState.value.copy(selectedDebtId = null, selectedHistory = emptyList())
            return
        }
        if (debt.id != mutableState.value.selectedDebtId) selectDebt(debt.id)
        mutableState.value = mutableState.value.copy(scrollToDebtId = debt.id)
    }

    private fun DebtItem.looks(): List<Any?> = listOf(kind, contactName, createdAt)

    /** The list has scrolled to the debt a link opened. */
    fun debtShown() {
        mutableState.value = mutableState.value.copy(scrollToDebtId = null)
    }

    /** The screen has started showing [highlight]; it is not shown again on recomposition. */
    fun highlightShown(highlight: RowHighlight<Long>) =
        mutableState.update { if (it.highlight == highlight) it.copy(highlight = null) else it }

    fun selectDebt(debtId: Long) {
        pendingDebt = null
        val debt = mutableState.value.debts.firstOrNull { it.id == debtId }
        if (debt == null) {
            mutableState.value = mutableState.value.copy(error = "Debt not found", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(
            selectedDebtId = debtId,
            selectedHistory = emptyList(),
            loading = true,
            error = null,
            notice = null,
        )
        // Fast clicks cancel older history loads, so a slow answer for the previous
        // debt can never bring its selection (and its payment actions) back.
        historyLoads.launch(onFailure = { error -> showLoadError(error) }) { isCurrent ->
            val history = engine.listDebtPayments(debtId)
            if (!isCurrent() || mutableState.value.selectedDebtId != debtId) return@launch
            mutableState.value = mutableState.value.copy(
                loading = false,
                selectedHistory = history,
            )
        }
    }

    private fun showLoadError(error: Throwable, loading: Boolean = false) {
        mutableState.value = mutableState.value.copy(
            loading = loading,
            error = error.message ?: error::class.simpleName ?: "Unknown error",
            notice = null,
        )
    }

    fun openCreateDialog(kind: String) {
        val state = mutableState.value
        mutableState.value = state.copy(
            createDraft = DebtDraft(
                kind = kind,
                walletId = state.wallets.firstOrNull()?.id ?: 0,
                currency = state.baseCurrency,
                createdAt = todayDisplayText(),
            ),
            error = null,
            notice = null,
        )
    }

    fun closeCreateDialog() {
        mutableState.value = mutableState.value.copy(createDraft = null, createInProgress = false, error = null)
    }

    fun updateDraft(draft: DebtDraft) {
        mutableState.value = mutableState.value.copy(createDraft = draft, error = null, notice = null)
    }

    fun createDebt() {
        val draft = mutableState.value.createDraft ?: return
        DebtsValidation.validateCreateDraft(draft, mutableState.value.baseCurrency)?.let { validationError ->
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(createInProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val created = engine.createDebt(
                    CreateDebtRequest(
                        kind = draft.kind.trim().lowercase(),
                        contactName = draft.contactName.trim(),
                        walletId = draft.walletId,
                        amount = MoneyValidation.normalizeDecimalText(draft.amount),
                        currency = draft.currency.trim().uppercase(),
                        createdAt = draft.createdAt.toStorageDate(),
                        note = draft.note.trim(),
                    )
                )
                mutableState.value = mutableState.value.copy(
                    createDraft = null,
                    createInProgress = false,
                    selectedDebtId = created.id,
                )
                createdDebt.remember(created.id)
                refresh(
                    notice = if (created.kind == "loan") {
                        "Loan created"
                    } else {
                        "Debt created"
                    }
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    createInProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun openEditDialog() {
        val state = mutableState.value
        val debt = selectedDebt(state)
        if (debt == null) {
            mutableState.value = state.copy(error = "Select a debt or loan first", notice = null)
            return
        }
        val draft = debt.toEditDraft()
        editForm.open(draft)
        mutableState.value = state.withForm(draft).copy(
            error = null,
            notice = null,
        )
    }

    fun closeEditDialog() {
        mutableState.value = mutableState.value.copy(
            editDraft = null,
            editInProgress = false,
            changedElsewhere = false,
            error = null,
        )
    }

    /** The open dialog drops what was typed and shows the debt as another device changed it. */
    fun takeChangedVersion() {
        val current = mutableState.value
        if (current.editDraft != null) mutableState.value = current.withForm(editForm.takeEntry())
    }

    private fun DebtsUiState.withForm(draft: DebtEditDraft?) = copy(
        editDraft = draft,
        formTouched = draft != null && editForm.touched(draft),
        changedElsewhere = draft != null && editForm.disputed(draft),
    )

    fun updateEditDraft(draft: DebtEditDraft) {
        mutableState.value = mutableState.value.withForm(draft).copy(error = null, notice = null)
    }

    fun saveDebtEdit() {
        DebtsValidation.validateEditDraft(mutableState.value.editDraft ?: return)?.let { validationError ->
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(editInProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val known = mutableState.value.changedElsewhere
                catchUp()
                val draft = mutableState.value.editDraft
                if (draft == null || (mutableState.value.changedElsewhere && !known)) {
                    mutableState.value = mutableState.value.copy(editInProgress = false)
                    return@launchSafely
                }
                val updated = engine.updateDebt(
                    UpdateDebtRequest(
                        debtId = draft.debtId,
                        contactName = draft.contactName.trim(),
                        amount = MoneyValidation.normalizeDecimalText(draft.amount),
                        createdAt = draft.createdAt.toStorageDate(),
                    )
                )
                mutableState.value = mutableState.value.copy(
                    editDraft = null,
                    editInProgress = false,
                    // A new date can renumber the cards: follow the edited one.
                    selectedDebtId = updated.id,
                )
                refresh(
                    notice = if (updated.kind == "loan") {
                        "Loan updated"
                    } else {
                        "Debt updated"
                    }
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    editInProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    /** A change that arrived just now may have given the debt another id, or taken it away. */
    private suspend fun catchUp() = check(listLoads.catchUp { load(quiet = true) }) { LEDGER_CHANGED_ERROR }

    fun openDebtAction(action: String) {
        val state = mutableState.value
        val debt = selectedDebt(state)
        if (debt == null) {
            mutableState.value = state.copy(error = "Select a debt or loan first", notice = null)
            return
        }
        if (debt.status == "closed") {
            mutableState.value = state.copy(error = "Debt is already closed", notice = null)
            return
        }
        mutableState.value = state.copy(
            actionDraft = DebtActionDraft(
                action = action,
                debtId = debt.id,
                walletId = state.wallets.firstOrNull()?.id ?: 0,
                amount = if (action == "close") debt.remainingAmount.inputText() else "",
                paymentDate = todayDisplayText(),
            ),
            error = null,
            notice = null,
        )
    }

    fun closeActionDialog() {
        mutableState.value = mutableState.value.copy(actionDraft = null, actionInProgress = false, error = null)
    }

    fun updateActionDraft(draft: DebtActionDraft) {
        mutableState.value = mutableState.value.copy(actionDraft = draft, error = null, notice = null)
    }

    override fun keptForms(): List<KeptForm> {
        val current = mutableState.value
        fun keyOf(debtId: Long) = current.debts.firstOrNull { it.id == debtId }
        return listOfNotNull(
            current.createDraft?.run { listOf("create", kind, contactName, walletId, amount, currency, createdAt, note) },
            current.editDraft?.let { listOf("edit", keyOf(it.debtId)?.key, editForm.entry?.kept(), it.kept()) },
            current.actionDraft?.let { draft ->
                val debt = keyOf(draft.debtId)
                listOf(
                    "action", debt?.key, debt?.toEditDraft()?.kept(),
                    draft.action, draft.walletId, draft.amount, draft.paymentDate, draft.note,
                )
            },
        )
    }

    override suspend fun awaitEntries(): Boolean = state.first { !it.loading }.error == null

    override fun reopen(form: KeptForm) {
        if (form[0] == "create") {
            updateDraft(
                DebtDraft(
                    form[1] as String, form[2] as String, form[3] as Long, form[4] as String, form[5] as String, form[6] as String, form[7] as String,
                ),
            )
            return
        }
        val entry = keptEditDraft(form[2])
        val debt = mutableState.value.debts.keptRow(form[1] as String?, entry, { it.id == entry.debtId }, { it.key }) { it.toEditDraft() }
        if (debt == null) {
            mutableState.value = mutableState.value.copy(notice = DEBT_CHANGED_ELSEWHERE_GONE_NOTICE)
            return
        }
        if (debt.id != mutableState.value.selectedDebtId) selectDebt(debt.id)
        if (form[0] == "edit") {
            mutableState.value = mutableState.value.withForm(editForm.reopen(entry, keptEditDraft(form[3]), debt.toEditDraft()))
        } else {
            updateActionDraft(
                DebtActionDraft(form[3] as String, debt.id, form[4] as Long, form[5] as String, form[6] as String, form[7] as String),
            )
        }
    }

    fun submitDebtAction() {
        val typed = mutableState.value.actionDraft ?: return
        val requiresWallet = typed.action != "write_off"
        DebtsValidation.validateActionDraft(typed, requiresWallet)?.let { validationError ->
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(actionInProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                val draft = mutableState.value.actionDraft
                if (draft == null) {
                    mutableState.value = mutableState.value.copy(actionInProgress = false)
                    return@launchSafely
                }
                val request = RegisterDebtPaymentRequest(
                    debtId = draft.debtId,
                    walletId = if (requiresWallet) draft.walletId else null,
                    amount = MoneyValidation.normalizeDecimalText(draft.amount),
                    paymentDate = draft.paymentDate.toStorageDate(),
                    note = draft.note.trim(),
                )
                val notice = when (draft.action) {
                    "write_off" -> {
                        engine.registerDebtWriteOff(request)
                        "Write-off registered"
                    }
                    "close" -> {
                        val closed = engine.closeDebt(request)
                        if (closed.kind == "loan") {
                            "Loan closed"
                        } else {
                            "Debt closed"
                        }
                    }
                    else -> {
                        engine.registerDebtPayment(request)
                        "Payment registered"
                    }
                }
                mutableState.value = mutableState.value.copy(
                    actionDraft = null,
                    actionInProgress = false,
                    selectedDebtId = draft.debtId,
                )
                refresh(notice = notice)
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    actionInProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun requestDeleteSelectedDebt() {
        val state = mutableState.value
        val debt = selectedDebt(state)
        if (debt == null) {
            mutableState.value = state.copy(error = "Select a debt or loan first", notice = null)
            return
        }
        mutableState.value = state.copy(
            deleteDebtId = debt.id,
            deletePayment = null,
            deleteInProgress = false,
            error = null,
            notice = null,
        )
    }

    fun closeDeleteDebtDialog() {
        mutableState.value = mutableState.value.copy(deleteDebtId = null, deleteInProgress = false, error = null)
    }

    fun deleteSelectedDebt() {
        val state = mutableState.value
        if (state.deleteDebtId == null) return
        mutableState.value = state.copy(deleteInProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                val debt = mutableState.value.let { now -> now.debts.firstOrNull { it.id == now.deleteDebtId } }
                if (debt == null) {
                    mutableState.value = mutableState.value.copy(deleteInProgress = false)
                    return@launchSafely
                }
                engine.deleteDebt(debt.id)
                val notice = if (debt.kind == "loan") {
                    "Loan deleted"
                } else {
                    "Debt deleted"
                }
                mutableState.value = mutableState.value.copy(
                    deleteDebtId = null,
                    deleteInProgress = false,
                    selectedDebtId = null,
                    selectedHistory = emptyList(),
                )
                refresh(notice = notice)
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    deleteInProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun requestDeletePayment(payment: DebtPaymentItem) {
        mutableState.value = mutableState.value.copy(
            deleteDebtId = null,
            deletePayment = payment,
            deleteLinkedRecord = false,
            deleteInProgress = false,
            error = null,
            notice = null,
        )
    }

    fun updateDeleteLinkedRecord(deleteLinkedRecord: Boolean) {
        mutableState.value = mutableState.value.copy(deleteLinkedRecord = deleteLinkedRecord, error = null)
    }

    /** The wallets to warn about when a payment is deleted together with its [recordId] operation. */
    suspend fun overdraftsAfterDelete(recordId: Long): List<WalletOverdraft> =
        engine.overdraftWarnings(listOf(recordId))

    fun closeDeletePaymentDialog() {
        mutableState.value = mutableState.value.copy(
            deletePayment = null,
            deleteLinkedRecord = false,
            deleteInProgress = false,
            error = null,
        )
    }

    fun deleteSelectedPayment() {
        val state = mutableState.value
        val payment = state.deletePayment ?: return
        mutableState.value = state.copy(deleteInProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val updated = engine.deleteDebtPayment(payment.id, state.deleteLinkedRecord && payment.recordId != null)
                mutableState.value = mutableState.value.copy(
                    deletePayment = null,
                    deleteLinkedRecord = false,
                    deleteInProgress = false,
                    selectedDebtId = updated.id,
                )
                refresh(notice = "Payment deleted")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    deleteInProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun clearNotice() {
        mutableState.value = mutableState.value.copy(notice = null)
    }

    fun clearFeedback() {
        mutableState.value = mutableState.value.copy(error = null, notice = null)
    }

    private fun launchSafely(block: suspend () -> Unit) {
        scope.launch { block() }
    }

    private fun todayDisplayText(): String = DateValidation.todayForDisplay()

    private fun String.toStorageDate(): String =
        DateValidation.formatGuiDateToYmd(this) ?: trim()

    private fun selectedDebt(state: DebtsUiState): DebtItem? =
        state.debts.firstOrNull { it.id == state.selectedDebtId }
}
