package app.ledgera.mandatory

import app.ledgera.localization.inputText
import app.ledgera.bridge.LedgerVersion
import app.ledgera.bridge.PendingPaymentsEngine
import app.ledgera.model.ConfirmPaymentRequest
import app.ledgera.model.Money
import app.ledgera.model.PaymentPreview
import app.ledgera.model.PaymentState
import app.ledgera.model.PendingPayment
import app.ledgera.model.SimilarRecord
import app.ledgera.model.SkipPaymentRequest
import app.ledgera.model.WalletOption
import app.ledgera.model.sum
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.validation.currentLedgerDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * One line of the list: a planned payment, or all waiting days of a daily one. What the
 * user edits here goes into the records only; the template stays as it is.
 */
data class PendingPaymentRow(
    val key: String,
    val payments: List<PendingPayment>,
    val checked: Boolean,
    val walletId: Long,
    /** In the template's currency, as typed. */
    val amount: String,
    /** As typed; a row of several days keeps each day's own date. */
    val date: String,
    /** What booking the row would do, one entry per payment; empty while unchecked. */
    val previews: List<PaymentPreview> = emptyList(),
) {
    val first: PendingPayment get() = payments.first()
    val isGroup: Boolean get() = payments.size > 1
    val similar: SimilarRecord? get() = if (isGroup) null else first.similarRecord

    /** How many of the row's payments can be booked now. */
    val readyCount: Int get() = previews.count { it.state == PaymentState.Ready }

    /** Why the row, or a part of it, cannot be booked. */
    val problem: PaymentState? get() = previews.firstOrNull { it.state != PaymentState.Ready }?.state

    /** The wallet's balance once the row is booked, or what it has when nothing fits. */
    val balanceAfter: Money?
        get() = (previews.lastOrNull { it.state == PaymentState.Ready } ?: previews.firstOrNull())?.balanceAfter
}

data class PendingPaymentsUiState(
    val open: Boolean = false,
    val rows: List<PendingPaymentRow> = emptyList(),
    val wallets: List<WalletOption> = emptyList(),
    val baseCurrency: String = "KZT",
    /** The row whose fields are open for editing. */
    val editedKey: String? = null,
    /** The row that asks whether to skip it for good. */
    val skipKey: String? = null,
    val inProgress: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    /** The day the list was last shown by itself or opened, on this device. */
    val remindedOn: String = "",
) {
    /** Planned dates that wait for a decision. */
    val waitingCount: Int get() = rows.sumOf { it.payments.size }
    val readyCount: Int get() = rows.sumOf { it.readyCount }
    val readyTotal: Money
        get() = rows.flatMap { it.previews }
            .filter { it.state == PaymentState.Ready }
            .map { it.amountBase }
            .sum(baseCurrency)
}

/**
 * Auto-payments that wait for the user: nothing is booked until it is confirmed here.
 */
class PendingPaymentsViewModel(
    private val engine: PendingPaymentsEngine,
    private val scope: CoroutineScope,
    private val today: () -> String = { DateValidation.formatYmd(currentLedgerDate()) },
) : LedgerScreen {
    private val mutableState = MutableStateFlow(PendingPaymentsUiState())
    val state: StateFlow<PendingPaymentsUiState> = mutableState.asStateFlow()
    private val loads = LatestLoad(scope) { LedgerVersion(engine.ledgerRevision.value, today()) }
    override val ledgerLoads get() = loads
    private val previewLoads = LatestLoad(scope)

    /** The day the list was last checked on its own; the next day it is checked again. */
    private var checkedDay: String? = null

    /** The day whose check waits for the list to be read, by whichever load finishes first. */
    private var dueDay: String? = null

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        mutableState.value = mutableState.value.copy(
            rows = mutableState.value.rows.map { row ->
                row.copy(date = DateValidation.reformatDisplayDate(row.date, previousRegion))
            },
        )
    }

    /**
     * Called every minute, so a new day is noticed after midnight and after sleep: opens the
     * list by itself, at most once a day, and never over another dialog ([canOpen]).
     */
    fun check(canOpen: Boolean) {
        val day = today()
        if (checkedDay == day) return
        if (mutableState.value.open) {
            // Left open overnight: the new day's payments join the list on screen.
            checkedDay = day
            load { markReminded() }
            return
        }
        if (!canOpen) return
        dueDay = day
        load {}
    }

    private suspend fun openWhenDue(remindedOn: String) {
        val day = dueDay ?: return
        dueDay = null
        checkedDay = day
        val current = mutableState.value
        if (!current.open && current.rows.isNotEmpty() && remindedOn != day) show()
    }

    /** Rereads the list; what the user changed in it stays. */
    override fun refresh() = load {}

    /** The ledger changed or a new day began; nothing opens because of it. */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        // The booking under way reads the list again when it is done.
        if (mutableState.value.inProgress) return false
        load(reportFailure) {}
        return true
    }

    /** The button on the Mandatory tab: opens the list whenever there is something in it. */
    fun open() {
        load {
            if (mutableState.value.rows.isEmpty()) {
                mutableState.value = mutableState.value.copy(notice = "No auto-payments are waiting")
            } else {
                show()
            }
        }
    }

    private suspend fun show() {
        mutableState.value = mutableState.value.copy(open = true, editedKey = null, skipKey = null, error = null)
        updatePreviews()
        markReminded()
    }

    /** A failure here only means that the list may open by itself once more today. */
    private suspend fun markReminded() {
        val day = today()
        runCatching { engine.markPaymentsReminded(day) }
            .onSuccess { mutableState.value = mutableState.value.copy(remindedOn = day) }
    }

    /** "Later": everything undecided keeps waiting. */
    fun close() {
        if (mutableState.value.inProgress) return
        previewLoads.cancel()
        // Opened again, the list starts from the templates: nothing half-edited is kept.
        mutableState.value = mutableState.value.copy(
            open = false,
            rows = buildRows(mutableState.value.rows.flatMap { it.payments }, emptyList()),
            editedKey = null,
            skipKey = null,
            error = null,
        )
    }

    fun clearFeedback() {
        mutableState.value = mutableState.value.copy(notice = null)
    }

    fun setChecked(key: String, checked: Boolean) = updateRow(key) { it.copy(checked = checked) }

    fun setWallet(key: String, walletId: Long) = updateRow(key) { it.copy(walletId = walletId) }

    fun setAmount(key: String, amount: String) = updateRow(key) { it.copy(amount = amount) }

    fun setDate(key: String, date: String) = updateRow(key) { it.copy(date = date) }

    fun edit(key: String?) {
        mutableState.value = mutableState.value.copy(editedKey = key, skipKey = null)
    }

    private fun updateRow(key: String, change: (PendingPaymentRow) -> PendingPaymentRow) {
        val current = mutableState.value
        if (current.inProgress) return
        mutableState.value = current.copy(
            rows = current.rows.map { if (it.key == key) change(it) else it },
            error = null,
        )
        updatePreviews()
    }

    fun requestSkip(key: String?) {
        mutableState.value = mutableState.value.copy(skipKey = key, editedKey = null)
    }

    /** The row's dates are never offered again, on any device. */
    fun confirmSkip() {
        val current = mutableState.value
        val row = current.rows.firstOrNull { it.key == current.skipKey } ?: return
        if (current.inProgress) return
        submit {
            engine.skipPayments(row.payments.map { SkipPaymentRequest(it.templateId, it.plannedDate) })
            mutableState.value = mutableState.value.copy(skipKey = null)
        }
    }

    /** Books the checked payments; the ones that cannot be booked keep waiting. */
    fun book() {
        val current = mutableState.value
        if (current.inProgress || current.readyCount == 0) return
        submit {
            val booked = engine.confirmPayments(current.rows.filter { it.checked }.flatMap { it.requests() })
            mutableState.value = mutableState.value.copy(
                open = false,
                notice = "Auto-payments booked: $booked",
            )
        }
    }

    private fun submit(action: suspend () -> Unit) {
        previewLoads.cancel()
        mutableState.value = mutableState.value.copy(inProgress = true, error = null)
        loads.launch(onFailure = ::fail) { isCurrent ->
            action()
            read()
            if (!isCurrent()) return@launch
            mutableState.value = mutableState.value.copy(inProgress = false)
        }
    }

    private fun load(reportFailure: Boolean = true, then: suspend () -> Unit) {
        // The booking under way reads the list again when it is done.
        if (mutableState.value.inProgress) return
        loads.launch(onFailure = ::fail, reportFailure = reportFailure) { isCurrent ->
            val reminded = read()
            if (!isCurrent()) return@launch
            openWhenDue(reminded)
            then()
        }
    }

    private fun fail(error: Throwable) {
        mutableState.value = mutableState.value.copy(
            inProgress = false,
            error = error.message ?: error::class.simpleName ?: "Unknown error",
        )
    }

    private suspend fun read(): String {
        val baseCurrency = engine.baseCurrency()
        val wallets = engine.listWallets()
        val day = today()
        val list = engine.pendingPayments(day)
        val current = mutableState.value
        val rows = buildRows(list.payments, if (current.open) current.rows else emptyList())
        mutableState.value = current.copy(
            // Decided on another device meanwhile: nothing left to ask.
            open = current.open && rows.isNotEmpty(),
            rows = rows,
            wallets = wallets,
            baseCurrency = baseCurrency,
            remindedOn = list.remindedOn,
            editedKey = current.editedKey?.takeIf { key -> rows.any { it.key == key } },
            skipKey = current.skipKey?.takeIf { key -> rows.any { it.key == key } },
        )
        if (mutableState.value.open) updatePreviews()
        return list.remindedOn
    }

    private fun updatePreviews() {
        val requested = mutableState.value.rows.filter { it.checked }
        val requests = requested.map { it.requests() }
        previewLoads.launch(onFailure = ::fail) { isCurrent ->
            val previews = if (requests.isEmpty()) emptyList() else engine.previewPayments(requests.flatten())
            if (!isCurrent()) return@launch
            val byKey = buildMap {
                var offset = 0
                requested.forEachIndexed { index, row ->
                    val count = requests[index].size
                    put(row.key, previews.subList(offset, offset + count))
                    offset += count
                }
            }
            val current = mutableState.value
            mutableState.value = current.copy(
                rows = current.rows.map { it.copy(previews = byKey[it.key].orEmpty()) },
            )
        }
    }
}

private fun PendingPaymentRow.requests(): List<ConfirmPaymentRequest> {
    val normalizedAmount = MoneyValidation.normalizeDecimalText(amount)
        .takeIf(MoneyValidation::isPositiveMoneyAmount).orEmpty()
    return payments.map { payment ->
        ConfirmPaymentRequest(
            templateId = payment.templateId,
            plannedDate = payment.plannedDate,
            // Text that is not a date goes empty: the engine answers "invalid date".
            date = if (isGroup) payment.plannedDate else DateValidation.formatGuiDateToYmd(date).orEmpty(),
            walletId = walletId,
            amountOriginal = normalizedAmount,
        )
    }
}

/**
 * Lines of the list in date order. Days of a daily payment share one line, except those
 * that look already entered: each of them is shown with its record and starts unchecked.
 * Lines already on screen ([previous]) keep what the user changed.
 */
internal fun buildRows(
    payments: List<PendingPayment>,
    previous: List<PendingPaymentRow>,
): List<PendingPaymentRow> {
    val byKey = previous.associateBy { it.key }
    return payments
        .groupBy { payment ->
            val together = payment.period == "daily" && payment.similarRecord == null
            "${payment.templateId}:${if (together) payment.period else payment.plannedDate}"
        }
        .map { (key, group) ->
            val first = group.first()
            val fresh = PendingPaymentRow(
                key = key,
                payments = group,
                checked = first.similarRecord == null,
                walletId = first.walletId,
                amount = first.amountOriginal.inputText(),
                date = DateValidation.formatForDisplay(first.plannedDate),
            )
            val old = byKey[key] ?: return@map fresh
            // Changed by the user, or else as the template has it now.
            val before = old.first
            fresh.copy(
                checked = if (old.similar == fresh.similar) old.checked else fresh.checked,
                walletId = if (old.walletId == before.walletId) fresh.walletId else old.walletId,
                amount = if (old.amount == before.amountOriginal.inputText()) fresh.amount else old.amount,
                date = if (old.isGroup != fresh.isGroup || before.plannedDate != first.plannedDate) fresh.date else old.date,
                previews = if (old.payments.size == group.size) old.previews else emptyList(),
            )
        }
}
