package app.ledgera.debts

import app.ledgera.bridge.DebtsEngine
import app.ledgera.model.money
import app.ledgera.model.CreateDebtRequest
import app.ledgera.model.DebtItem
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.RegisterDebtPaymentRequest
import app.ledgera.model.UpdateDebtRequest
import app.ledgera.model.WalletOption
import app.ledgera.shell.PlaceScroll
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class DebtsViewModelTest {
    @Test
    fun refreshLoadsDebtsWalletsAndSelectedHistory() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()

        assertEquals("KZT", viewModel.state.value.baseCurrency)
        assertEquals(listOf("Cash"), viewModel.state.value.wallets.map { it.name })
        assertEquals(listOf("Alice"), viewModel.state.value.debts.map { it.contactName })
        assertEquals(1, viewModel.state.value.selectedHistory.size)
    }

    @Test
    fun selectDebtLoadsHistory() {
        val engine = FakeDebtsEngine(
            debts = listOf(debtItem(id = 1, contactName = "Alice"), debtItem(id = 2, contactName = "Bob")),
            historyByDebt = mapOf(2L to listOf(paymentItem(id = 2, debtId = 2))),
        )
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.selectDebt(2)

        assertEquals(2, viewModel.state.value.selectedDebtId)
        assertEquals(listOf(2L), viewModel.state.value.selectedHistory.map { it.id })
    }

    @Test
    fun slowHistoryOfThePreviousDebtCannotTakeTheSelectionBack() {
        val engine = FakeDebtsEngine(
            debts = listOf(debtItem(id = 1, contactName = "Alice"), debtItem(id = 2, contactName = "Bob")),
            historyByDebt = mapOf(
                1L to listOf(paymentItem(id = 1, debtId = 1)),
                2L to listOf(paymentItem(id = 2, debtId = 2)),
            ),
        )
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        val slowAlice = CompletableDeferred<Unit>()
        engine.historyGates[1L] = slowAlice

        viewModel.selectDebt(1) // waits on Alice's history
        viewModel.selectDebt(2)
        slowAlice.complete(Unit) // Alice's late answer arrives after Bob was picked

        assertEquals(2, viewModel.state.value.selectedDebtId)
        assertEquals(listOf(2L), viewModel.state.value.selectedHistory.map { it.id })
    }

    @Test
    fun dialogOpenedDuringRefreshSurvivesIt() {
        val gate = CompletableDeferred<Unit>()
        val engine = FakeDebtsEngine(listGate = gate)
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()

        viewModel.openCreateDialog("debt")
        gate.complete(Unit)

        assertEquals("debt", viewModel.state.value.createDraft?.kind)
        assertEquals(listOf("Alice"), viewModel.state.value.debts.map { it.contactName })
    }

    @Test
    fun createDebtRejectsInvalidDraftBeforeEngineCall() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog("debt")
        viewModel.updateDraft(viewModel.state.value.createDraft!!.copy(contactName = "", amount = "10"))
        viewModel.createDebt()

        assertEquals("Contact name is required", viewModel.state.value.error)
        assertEquals(0, engine.createCalls)
    }

    @Test
    fun createDebtSuccessRefreshesAndShowsNotice() {
        val engine = FakeDebtsEngine(debts = emptyList())
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog("loan")
        viewModel.updateDraft(
            viewModel.state.value.createDraft!!.copy(
                contactName = "Bob",
                amount = "25.00",
                createdAt = "01.03.2026",
            )
        )
        viewModel.createDebt()

        assertEquals(1, engine.createCalls)
        assertEquals("2026-03-01", engine.lastCreateRequest?.createdAt)
        assertNull(viewModel.state.value.createDraft)
        assertEquals("Loan created", viewModel.state.value.notice)
        assertEquals(listOf("Bob"), viewModel.state.value.debts.map { it.contactName })

        val highlight = viewModel.state.value.highlight!!
        assertEquals(1L, highlight.key)
        viewModel.highlightShown(highlight)
        viewModel.refresh()
        assertNull(viewModel.state.value.highlight)
    }

    @Test
    fun localizedDebtAmountIsCanonicalizedBeforeCreate() {
        val engine = FakeDebtsEngine(debts = emptyList())
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog("loan")
        viewModel.updateDraft(
            viewModel.state.value.createDraft!!.copy(
                contactName = "Bob",
                amount = "25,50",
                createdAt = "01.03.2026",
            )
        )
        viewModel.createDebt()

        assertEquals("25.50", engine.lastCreateRequest?.amount)
    }

    @Test
    fun createDebtEngineErrorKeepsDialogOpen() {
        val engine = FakeDebtsEngine(createError = IllegalStateException("storage failed"))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog("debt")
        viewModel.updateDraft(
            viewModel.state.value.createDraft!!.copy(
                contactName = "Alice",
                amount = "25.00",
                createdAt = "01.03.2026",
            )
        )
        viewModel.createDebt()

        assertEquals("storage failed", viewModel.state.value.error)
        assertEquals("Alice", viewModel.state.value.createDraft?.contactName)
        assertNull(viewModel.state.value.notice)
    }

    @Test
    fun editDialogStartsFromTheSelectedCard() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog()

        val draft = viewModel.state.value.editDraft!!
        assertEquals(1, draft.debtId)
        assertEquals("Alice", draft.contactName)
        assertEquals("50,00", draft.amount)
        assertEquals("01.03.2026", draft.createdAt)
        assertEquals(false, draft.closed)
    }

    @Test
    fun theVersionOfAnotherDeviceIsAnUntouchedForm() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        inFormScene({ DebtsScreen(viewModel, PlaceScroll(), onOpenRecord = {}) }) {
            fun takeAlicia() {
                engine.replaceDebt(debtItem())
                viewModel.reloadQuietly(reportFailure = true)
                viewModel.openEditDialog()
                settle()
                type("Alisa")
                engine.replaceDebt(debtItem(contactName = "Alicia"))
                viewModel.reloadQuietly(reportFailure = true)
                settle()
                click("Show the new version")
                assertEquals("Alicia", viewModel.state.value.editDraft?.contactName)
            }
            takeAlicia()
            clickBeside()
            assertNull(viewModel.state.value.editDraft)

            takeAlicia()
            type("Alice")
            clickBeside()
            assertEquals("Alice", viewModel.state.value.editDraft?.contactName, "typed, though it is the first version")
        }
    }

    @Test
    fun anEditDialogSaysWhenAnotherDeviceChangesItsDebt() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openEditDialog()
        viewModel.updateEditDraft(viewModel.state.value.editDraft!!.copy(contactName = "Alisa"))

        // A payment elsewhere changes what is left, not what the dialog edits.
        engine.replaceDebt(debtItem(remainingAmount = "20.00"))
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(false, viewModel.state.value.changedElsewhere)

        // Another field: it shows its new value, and there is nothing to ask.
        engine.replaceDebt(debtItem(totalAmount = "70.00", remainingAmount = "20.00"))
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals("70,00", viewModel.state.value.editDraft?.amount)
        assertEquals(false, viewModel.state.value.changedElsewhere)

        engine.replaceDebt(debtItem(contactName = "Alicia", totalAmount = "70.00", remainingAmount = "20.00"))
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(true, viewModel.state.value.changedElsewhere)
        assertEquals("Alisa", viewModel.state.value.editDraft?.contactName)
        viewModel.takeChangedVersion()
        assertEquals("Alicia", viewModel.state.value.editDraft?.contactName)
        assertEquals(false, viewModel.state.value.changedElsewhere)

        engine.removeDebt(1)
        viewModel.reloadQuietly(reportFailure = true)
        assertNull(viewModel.state.value.editDraft)
        assertEquals(DEBT_CHANGED_ELSEWHERE_GONE_NOTICE, viewModel.state.value.notice)
    }

    @Test
    fun aPaymentWindowStaysOnItsDebt() {
        val alice = debtItem(id = 1).copy(key = "alice")
        val engine = FakeDebtsEngine(debts = listOf(alice, debtItem(id = 2, contactName = "Bob").copy(key = "bob")))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.selectDebt(1)
        viewModel.openDebtAction("payment")
        viewModel.requestDeleteSelectedDebt()

        // The numbers of the two are swapped.
        engine.replaceDebt(debtItem(id = 1, contactName = "Bob").copy(key = "bob"))
        engine.replaceDebt(debtItem(id = 2).copy(key = "alice"))
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(2, viewModel.state.value.actionDraft?.debtId)
        assertEquals(2, viewModel.state.value.deleteDebtId)

        engine.removeDebt(2)
        viewModel.reloadQuietly(reportFailure = true)
        assertNull(viewModel.state.value.actionDraft)
        assertNull(viewModel.state.value.deleteDebtId)
        assertEquals(DEBT_CHANGED_ELSEWHERE_GONE_NOTICE, viewModel.state.value.notice)
    }

    @Test
    fun editDebtSendsCanonicalRequestAndFollowsRenumberedCard() {
        val engine = FakeDebtsEngine(
            debts = listOf(debtItem(id = 1, contactName = "Alice"), debtItem(id = 2, contactName = "Bob", createdAt = "2026-03-10")),
            historyByDebt = mapOf(1L to emptyList(), 2L to emptyList()),
        )
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.selectDebt(2)

        viewModel.openEditDialog()
        viewModel.updateEditDraft(
            viewModel.state.value.editDraft!!.copy(contactName = "  Bobby ", amount = "75,50", createdAt = "01.02.2026")
        )
        viewModel.saveDebtEdit()

        assertEquals(UpdateDebtRequest(debtId = 2, contactName = "Bobby", amount = "75.50", createdAt = "2026-02-01"), engine.lastUpdateRequest)
        assertNull(viewModel.state.value.editDraft)
        assertEquals("Debt updated", viewModel.state.value.notice)
        // The earlier date moved Bob to id 1; the selection follows the edited card.
        assertEquals(1, viewModel.state.value.selectedDebtId)
        assertEquals("Bobby", viewModel.state.value.debts.first { it.id == 1L }.contactName)
    }

    @Test
    fun editValidationBlocksBeforeEngineCall() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog()
        viewModel.updateEditDraft(viewModel.state.value.editDraft!!.copy(contactName = " "))
        viewModel.saveDebtEdit()

        assertEquals("Contact name is required", viewModel.state.value.error)
        assertEquals(0, engine.updateCalls)
    }

    @Test
    fun editEngineErrorKeepsDialogOpen() {
        val engine = FakeDebtsEngine(actionError = IllegalStateException("Amount must be greater than the amount already paid"))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog()
        viewModel.updateEditDraft(viewModel.state.value.editDraft!!.copy(amount = "10"))
        viewModel.saveDebtEdit()

        assertEquals("Amount must be greater than the amount already paid", viewModel.state.value.error)
        assertEquals("10", viewModel.state.value.editDraft?.amount)
        assertEquals(false, viewModel.state.value.editInProgress)
        assertNull(viewModel.state.value.notice)
    }

    @Test
    fun paymentValidationBlocksBeforeEngineCall() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openDebtAction("payment")
        viewModel.updateActionDraft(viewModel.state.value.actionDraft!!.copy(amount = "0"))
        viewModel.submitDebtAction()

        assertEquals("Amount must be a positive number", viewModel.state.value.error)
        assertEquals(0, engine.paymentCalls)
    }

    @Test
    fun paymentSuccessRefreshesHistoryAndShowsNotice() {
        val engine = FakeDebtsEngine(historyByDebt = mapOf(1L to emptyList()))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openDebtAction("payment")
        viewModel.updateActionDraft(
            viewModel.state.value.actionDraft!!.copy(amount = "10.00", paymentDate = "05.03.2026")
        )
        viewModel.submitDebtAction()

        assertEquals(1, engine.paymentCalls)
        assertEquals("2026-03-05", engine.lastPaymentRequest?.paymentDate)
        assertNull(viewModel.state.value.actionDraft)
        assertEquals("Payment registered", viewModel.state.value.notice)
        assertEquals(listOf(1L), viewModel.state.value.selectedHistory.map { it.id })
    }

    @Test
    fun localizedPaymentAmountIsCanonicalizedBeforeWrite() {
        val engine = FakeDebtsEngine(historyByDebt = mapOf(1L to emptyList()))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openDebtAction("payment")
        viewModel.updateActionDraft(
            viewModel.state.value.actionDraft!!.copy(amount = "10,50", paymentDate = "05.03.2026")
        )
        viewModel.submitDebtAction()

        assertEquals("10.50", engine.lastPaymentRequest?.amount)
    }

    @Test
    fun writeOffEngineErrorKeepsDialogOpen() {
        val engine = FakeDebtsEngine(actionError = IllegalStateException("write-off failed"))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openDebtAction("write_off")
        viewModel.updateActionDraft(
            viewModel.state.value.actionDraft!!.copy(amount = "10.00", paymentDate = "05.03.2026")
        )
        viewModel.submitDebtAction()

        assertEquals("write-off failed", viewModel.state.value.error)
        assertEquals("write_off", viewModel.state.value.actionDraft?.action)
        assertNull(viewModel.state.value.notice)
    }

    @Test
    fun closeSuccessRefreshesDebtAndShowsNotice() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openDebtAction("close")
        viewModel.updateActionDraft(viewModel.state.value.actionDraft!!.copy(paymentDate = "05.03.2026"))
        viewModel.submitDebtAction()

        assertEquals(1, engine.closeCalls)
        assertEquals("2026-03-05", engine.lastCloseRequest?.paymentDate)
        assertNull(viewModel.state.value.actionDraft)
        assertEquals("Debt closed", viewModel.state.value.notice)
        assertEquals("closed", viewModel.state.value.debts.single().status)
    }

    @Test
    fun closeEngineErrorKeepsDialogOpen() {
        val engine = FakeDebtsEngine(actionError = IllegalStateException("close failed"))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openDebtAction("close")
        viewModel.submitDebtAction()

        assertEquals("close failed", viewModel.state.value.error)
        assertEquals("close", viewModel.state.value.actionDraft?.action)
        assertNull(viewModel.state.value.notice)
    }

    @Test
    fun deleteDebtSuccessRefreshesAndShowsNotice() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.requestDeleteSelectedDebt()
        viewModel.deleteSelectedDebt()

        assertEquals(1, engine.deleteDebtCalls)
        assertNull(viewModel.state.value.deleteDebtId)
        assertEquals("Debt deleted", viewModel.state.value.notice)
        assertEquals(emptyList(), viewModel.state.value.debts)
    }

    @Test
    fun deleteDebtEngineErrorKeepsConfirmationOpen() {
        val engine = FakeDebtsEngine(deleteError = IllegalStateException("delete failed"))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.requestDeleteSelectedDebt()
        viewModel.deleteSelectedDebt()

        assertEquals("delete failed", viewModel.state.value.error)
        assertEquals(1, viewModel.state.value.deleteDebtId)
        assertNull(viewModel.state.value.notice)
    }

    @Test
    fun deletePaymentSuccessRefreshesHistoryAndPassesLinkedRecordFlag() {
        val engine = FakeDebtsEngine()
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        val payment = viewModel.state.value.selectedHistory.single()
        viewModel.requestDeletePayment(payment)
        viewModel.updateDeleteLinkedRecord(true)
        viewModel.deleteSelectedPayment()

        assertEquals(1, engine.deletePaymentCalls)
        assertEquals(true, engine.lastDeleteLinkedRecord)
        assertNull(viewModel.state.value.deletePayment)
        assertEquals("Payment deleted", viewModel.state.value.notice)
        assertEquals(emptyList(), viewModel.state.value.selectedHistory)
    }

    @Test
    fun deleteWriteOffDoesNotPassLinkedRecordFlag() {
        val writeOff = paymentItem(recordId = null, isWriteOff = true, operationType = "debt_forgive")
        val engine = FakeDebtsEngine(historyByDebt = mapOf(1L to listOf(writeOff)))
        val viewModel = DebtsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.requestDeletePayment(writeOff)
        viewModel.updateDeleteLinkedRecord(true)
        viewModel.deleteSelectedPayment()

        assertEquals(1, engine.deletePaymentCalls)
        assertEquals(false, engine.lastDeleteLinkedRecord)
        assertEquals("Payment deleted", viewModel.state.value.notice)
    }
}

private class FakeDebtsEngine(
    private val debts: List<DebtItem> = listOf(debtItem()),
    private val historyByDebt: Map<Long, List<DebtPaymentItem>> = mapOf(1L to listOf(paymentItem())),
    private val createError: Throwable? = null,
    private val actionError: Throwable? = null,
    private val deleteError: Throwable? = null,
    /** When set, the list load waits for this gate before answering. */
    private val listGate: CompletableDeferred<Unit>? = null,
) : DebtsEngine {
    /** History loads for these debts wait for their gate before answering. */
    val historyGates = mutableMapOf<Long, CompletableDeferred<Unit>>()
    private val mutableDebts = debts.toMutableList()
    private val mutableHistory = historyByDebt.mapValues { it.value.toMutableList() }.toMutableMap()
    var createCalls = 0
    var paymentCalls = 0
    var writeOffCalls = 0
    var closeCalls = 0
    var deleteDebtCalls = 0
    var deletePaymentCalls = 0
    var lastDeleteLinkedRecord: Boolean? = null
    var lastCreateRequest: CreateDebtRequest? = null
    var lastPaymentRequest: RegisterDebtPaymentRequest? = null
    var lastCloseRequest: RegisterDebtPaymentRequest? = null
    var updateCalls = 0
    var lastUpdateRequest: UpdateDebtRequest? = null

    override suspend fun baseCurrency(): String = "KZT"

    override suspend fun listWallets(): List<WalletOption> =
        listOf(WalletOption(id = 1, name = "Cash", currency = "KZT", balance = money("100.00")))

    override suspend fun listDebts(): List<DebtItem> {
        listGate?.await()
        return mutableDebts.toList()
    }

    /** Another device changed this debt. */
    fun replaceDebt(debt: DebtItem) {
        mutableDebts.replaceAll { if (it.id == debt.id) debt else it }
    }

    /** Another device deleted this debt. */
    fun removeDebt(debtId: Long) {
        mutableDebts.removeAll { it.id == debtId }
    }

    override suspend fun listDebtPayments(debtId: Long): List<DebtPaymentItem> {
        historyGates[debtId]?.await()
        return mutableHistory[debtId].orEmpty()
    }

    override suspend fun createDebt(request: CreateDebtRequest): DebtItem {
        createError?.let { throw it }
        createCalls += 1
        lastCreateRequest = request
        val debt = debtItem(
            id = (mutableDebts.maxOfOrNull { it.id } ?: 0) + 1,
            contactName = request.contactName,
            kind = request.kind,
            totalAmount = request.amount,
            remainingAmount = request.amount,
            createdAt = request.createdAt,
        )
        mutableDebts += debt
        return debt
    }

    override suspend fun updateDebt(request: UpdateDebtRequest): DebtItem {
        actionError?.let { throw it }
        updateCalls += 1
        lastUpdateRequest = request
        val edited = mutableDebts.first { it.id == request.debtId }.copy(
            contactName = request.contactName,
            totalAmount = money(request.amount),
            createdAt = request.createdAt,
        )
        mutableDebts.removeAll { it.id == request.debtId }
        mutableDebts += edited
        // Storage renumbers cards by date, as the Rust side does.
        val renumbered = mutableDebts.sortedWith(compareBy({ it.createdAt }, { it.id }))
            .mapIndexed { index, debt -> debt.copy(id = index + 1L) }
        mutableDebts.clear()
        mutableDebts += renumbered
        return renumbered.first { it.contactName == request.contactName }
    }

    override suspend fun registerDebtPayment(request: RegisterDebtPaymentRequest): DebtPaymentItem {
        actionError?.let { throw it }
        paymentCalls += 1
        lastPaymentRequest = request
        val payment = paymentItem(id = nextPaymentId(request.debtId), debtId = request.debtId)
        mutableHistory.getOrPut(request.debtId) { mutableListOf() } += payment
        return payment
    }

    override suspend fun registerDebtWriteOff(request: RegisterDebtPaymentRequest): DebtPaymentItem {
        actionError?.let { throw it }
        writeOffCalls += 1
        val payment = paymentItem(
            id = nextPaymentId(request.debtId),
            debtId = request.debtId,
            operationType = "debt_forgive",
            isWriteOff = true,
        )
        mutableHistory.getOrPut(request.debtId) { mutableListOf() } += payment
        return payment
    }

    override suspend fun closeDebt(request: RegisterDebtPaymentRequest): DebtItem {
        actionError?.let { throw it }
        closeCalls += 1
        lastCloseRequest = request
        val index = mutableDebts.indexOfFirst { it.id == request.debtId }
        val closed = mutableDebts[index].copy(status = "closed", remainingAmount = money("0.00"), closedAt = request.paymentDate)
        mutableDebts[index] = closed
        mutableHistory.getOrPut(request.debtId) { mutableListOf() } += paymentItem(
            id = nextPaymentId(request.debtId),
            debtId = request.debtId,
        )
        return closed
    }

    override suspend fun deleteDebt(debtId: Long): Boolean {
        deleteError?.let { throw it }
        deleteDebtCalls += 1
        mutableDebts.removeAll { it.id == debtId }
        mutableHistory.remove(debtId)
        return true
    }

    override suspend fun deleteDebtPayment(paymentId: Long, deleteLinkedRecord: Boolean): DebtItem {
        deleteError?.let { throw it }
        deletePaymentCalls += 1
        lastDeleteLinkedRecord = deleteLinkedRecord
        val debtId = mutableHistory.entries.firstNotNullOf { (id, payments) ->
            id.takeIf { payments.any { payment -> payment.id == paymentId } }
        }
        mutableHistory[debtId]?.removeAll { it.id == paymentId }
        return mutableDebts.first { it.id == debtId }.copy(status = "open", remainingAmount = money("50.00"), closedAt = null)
    }

    private fun nextPaymentId(debtId: Long): Long =
        (mutableHistory[debtId].orEmpty().maxOfOrNull { it.id } ?: 0) + 1
}

private fun debtItem(
    id: Long = 1,
    contactName: String = "Alice",
    kind: String = "debt",
    totalAmount: String = "50.00",
    remainingAmount: String = "30.00",
    createdAt: String = "2026-03-01",
): DebtItem =
    DebtItem(
        id = id,
        contactName = contactName,
        kind = kind,
        totalAmount = money(totalAmount),
        remainingAmount = money(remainingAmount),
        currency = "KZT",
        interestRate = "0.000000",
        status = "open",
        createdAt = createdAt,
    )

private fun paymentItem(
    id: Long = 1,
    debtId: Long = 1,
    operationType: String = "debt_repay",
    isWriteOff: Boolean = false,
    recordId: Long? = 1,
): DebtPaymentItem =
    DebtPaymentItem(
        id = id,
        debtId = debtId,
        recordId = recordId,
        operationType = operationType,
        principalPaid = money("20.00"),
        isWriteOff = isWriteOff,
        paymentDate = "2026-03-05",
    )
