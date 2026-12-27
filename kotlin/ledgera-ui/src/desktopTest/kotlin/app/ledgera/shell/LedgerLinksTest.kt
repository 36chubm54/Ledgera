package app.ledgera.shell

import app.ledgera.model.DebtItem
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationRecord
import app.ledgera.model.money
import app.ledgera.operations.FakeEngineAdapter
import app.ledgera.operations.operationRecord
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** Links between an operation and its debt, a mandatory payment and its template. */
class LedgerLinksTest {
    private val time = ManualTime()
    private val engine = LinkedEngine()
    private val ledger = OpenLedger(
        engine,
        setupPending = false,
        LedgerSurroundings(
            syncStore = InMemorySyncSettingsStore(),
            cloudStore = InMemoryCloudSettingsStore(default = "https://relay.example"),
            deviceName = "Desk",
            importFiles = { null },
            distributionReserveDays = 5,
            storeDispatcher = time,
        ),
        context = time,
        journalContext = EmptyCoroutineContext,
    ).also { time.advance(0) }
    private val journal get() = ledger.operations.state.value
    private val debts get() = ledger.debts.state.value
    private val mandatory get() = ledger.mandatory.state.value

    private fun act(action: LedgerNavigation.() -> Unit) {
        ledger.navigation.action()
        time.advance(0)
    }

    private val section get() = ledger.navigation.state.value.section

    @Test
    fun anOperationOpensItsDebtAndBackReturns() {
        act { openDebt("debt-b") }
        assertEquals(DesktopSection.Debts, section)
        assertEquals(2L, debts.selectedDebtId)
        assertEquals(2L, debts.scrollToDebtId)
        assertEquals(listOf(2L), debts.selectedHistory.map { it.debtId })
        act { goBack() }
        assertEquals(DesktopSection.Operations, section)
    }

    @Test
    fun aDebtIsFoundAfterItsIdHasMoved() {
        act { openDebt("debt-a") }
        engine.debts = listOf(debt(1, "debt-b"))
        act { goBack() }
        act { openDebt("debt-b") }
        assertEquals(1L, debts.selectedDebtId)
    }

    @Test
    fun aDebtThatIsGoneSelectsNoOther() {
        engine.debts = listOf(debt(1, "debt-a"))
        act { openDebt("debt-b") }
        assertEquals(DesktopSection.Debts, section)
        assertNull(debts.selectedDebtId)
        assertNull(debts.error)
        assertEquals(emptyList(), debts.selectedHistory)
    }

    @Test
    fun aDebtChosenByHandWinsOverALinkStillLoading() {
        act { openDebt("debt-a") }
        ledger.debts.reveal("debt-b")
        ledger.debts.selectDebt(1)
        time.advance(0)
        assertEquals(1L, debts.selectedDebtId)
    }

    @Test
    fun aDebtPaymentOpensItsOperationAndBackGivesTheFilterBack() {
        val salary = OperationFilter(category = "Salary")
        ledger.operations.changeFilter(salary)
        time.advance(0)
        act { open(DesktopSection.Debts) }
        act { openRecord("record-2") }
        assertEquals(DesktopSection.Operations, section)
        assertEquals("record:2", journal.journalHighlight?.key)
        assertEquals(OperationFilter(), journal.filter, "the filter hid the operation")
        act { goBack() }
        assertEquals(DesktopSection.Debts, section)
        assertEquals(salary, journal.filter)
    }

    @Test
    fun anOperationAlreadyListedIsShownWithoutReadingTheJournalAgain() {
        act { open(DesktopSection.Debts) }
        val before = engine.reads
        act { openRecord("record-2") }
        assertEquals("record:2", journal.journalHighlight?.key)
        assertEquals(before, engine.reads)

        act { goBack() }
        ledger.operations.ledgerLoads.invalidate()
        act { openRecord("record-2") }
        assertEquals(before + 1, engine.reads, "an outdated journal is read first")
        assertEquals("record:2", journal.journalHighlight?.key)
    }

    @Test
    fun aDeletedOperationOpensTheJournalAndMarksNothing() {
        act { open(DesktopSection.Debts) }
        act { openRecord("record-9") }
        assertEquals(DesktopSection.Operations, section)
        assertNull(journal.journalHighlight)
        assertNull(journal.error)
        assertNull(journal.notice)
    }

    @Test
    fun aPaymentMarksItsTemplateWithoutOpeningTheForm() {
        act { openTemplate("template-b") }
        assertEquals(DesktopSection.Mandatory, section)
        assertEquals(2L, mandatory.selectedTemplateId)
        assertEquals(2L, mandatory.scrollToTemplateId)
        assertNull(mandatory.editDraft)

        engine.templates = listOf(template(1, "template-a"))
        act { goBack() }
        act { openTemplate("template-b") }
        assertNull(mandatory.selectedTemplateId, "a deleted template is not replaced by another one")
    }

    @Test
    fun aTemplateOpensItsPayments() {
        act { open(DesktopSection.Mandatory) }
        act { ledger.mandatory.refresh() }
        act { openRecords(mandatory.templates[1].paymentsFilter!!) }
        assertEquals(DesktopSection.Operations, section)
        assertEquals(7L, journal.filter.templateDecisionId)
        assertEquals(listOf(3L), journal.records.map { it.id })
    }

    private class LinkedEngine : FakeEngineAdapter(
        records = mutableListOf(
            operationRecord(id = 1).copy(category = "Salary", key = "record-1"),
            operationRecord(id = 2).copy(category = "Debt", key = "record-2", relatedDebtId = 2, debtKey = "debt-b"),
            operationRecord(id = 3, type = "mandatory_expense").copy(key = "record-3", templateKey = "template-b"),
        ),
    ) {
        var debts = listOf(debt(1, "debt-a"), debt(2, "debt-b"))
        var templates = listOf(
            template(1, "template-a"),
            template(2, "template-b").copy(paymentsFilter = OperationFilter(templateDecisionId = 7)),
        )

        var reads = 0

        override suspend fun listRecords(filter: OperationFilter): List<OperationRecord> =
            super.listRecords(filter)
                .filter { filter.category == null || it.category == filter.category }
                .filter { filter.templateDecisionId == null || it.templateKey == "template-b" }
                .also { reads++ }

        override suspend fun listDebts(): List<DebtItem> = debts

        override suspend fun listDebtPayments(debtId: Long): List<DebtPaymentItem> = listOf(
            DebtPaymentItem(
                id = debtId * 10,
                debtId = debtId,
                recordId = 2,
                operationType = "debt_repay",
                principalPaid = money("5.00"),
                isWriteOff = false,
                paymentDate = "2026-01-02",
                recordKey = "record-2",
            ),
        )

        override suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem> = templates
    }
}

private fun debt(id: Long, key: String) = DebtItem(
    id = id,
    contactName = key,
    kind = "debt",
    totalAmount = money("10.00"),
    remainingAmount = money("5.00"),
    currency = "KZT",
    interestRate = "0",
    status = "open",
    createdAt = "2026-01-01",
    key = key,
)

private fun template(id: Long, key: String) = MandatoryTemplateItem(
    id = id,
    walletId = 1,
    amountOriginal = money("10.00"),
    currency = "KZT",
    rateAtOperation = "1",
    amountBase = money("10.00"),
    category = "Bills",
    note = key,
    period = "monthly",
    date = "2026-01-05",
    autoPay = true,
    key = key,
)
