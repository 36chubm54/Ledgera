package app.ledgera.shell

import app.ledgera.bridge.KeyedRow
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.DebtItem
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
import kotlinx.coroutines.flow.MutableStateFlow

/** Back and Forward return to the row and to the place in the list, in a ledger without uuids. */
class LedgerReturnTest {
    private val time = ManualTime()
    private val engine = ChangingEngine()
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
    ).also {
        it.start(MutableStateFlow(false))
        time.advance(5_000)
    }
    private val journal get() = ledger.operations.state.value
    private val debts get() = ledger.debts.state.value

    private fun act(action: LedgerNavigation.() -> Unit) {
        ledger.navigation.action()
        time.advance(1_000)
    }

    /** The screen has flashed the row. */
    private fun flashed(): String? = journal.journalHighlight?.also(ledger.operations::journalHighlightShown)?.key

    @Test
    fun backFlashesTheOperationWhoseLinkWasFollowed() {
        val reads = engine.reads
        act { openDebt("#2", from = 3) }
        act { goBack() }
        assertEquals(DesktopSection.Operations, ledger.navigation.state.value.section)
        assertEquals("record:3", flashed())
        assertNull(journal.editDraft)
        assertEquals(reads, engine.reads, "the list was up to date")

        act { goForward() }
        assertEquals(2L, debts.selectedDebtId)
    }

    @Test
    fun theOperationIsFoundAfterItsIdHasMoved() {
        act { openDebt("#2", from = 3) }
        engine.change(moves = mapOf("#3" to "#2")) { records = listOf(record(1, "A"), record(2, "C")) }
        act { goBack() }
        assertEquals("record:2", flashed())
        assertEquals("C", journal.records[1].note)
    }

    @Test
    fun aDeletedOperationIsNotReplacedByTheOneUnderItsId() {
        act { openDebt("#1", from = 2) }
        engine.change(moves = mapOf("#2" to null, "#3" to "#2")) { records = listOf(record(1, "A"), record(2, "C")) }
        act { goBack() }
        assertNull(flashed())
        assertNull(journal.error)
        assertNull(journal.notice)
    }

    @Test
    fun anotherOperationPutUnderTheIdByAnotherProgramIsNotTakenForIt() {
        act { openDebt("#2", from = 3) }
        engine.records = listOf(record(1, "A"), record(2, "B"), record(3, "Foreign"))
        ledger.refreshAll()
        time.advance(1_000)
        act { goBack() }
        assertNull(flashed())
    }

    @Test
    fun leavingByTheSidebarRemembersOnlyThePlaceInTheList() {
        val scroll = ledger.navigation.scroll(DesktopSection.Operations)
        scroll.read = { ListPosition(index = 40, offset = 7) }
        act { open(DesktopSection.Debts) }
        scroll.read = null
        act { open(DesktopSection.Operations) }
        assertNull(scroll.wanted, "a tab opened anew starts from the top")
        act { goBack() }
        act { goBack() }
        assertEquals(ListPosition(index = 40, offset = 7), scroll.wanted)
        assertNull(flashed())
    }

    @Test
    fun theMarkedDebtComesBackUnderItsNewIdOrNotAtAll() {
        act { open(DesktopSection.Debts) }
        ledger.debts.selectDebt(2)
        time.advance(0)
        act { open(DesktopSection.Operations) }
        ledger.debts.selectDebt(1)
        engine.change(moves = mapOf("#1" to null, "#2" to "#1")) { debts = listOf(debt(1, "Timur")) }
        act { goBack() }
        assertEquals(1L, debts.selectedDebtId)
        assertEquals("Timur", debts.debts.single().contactName)

        act { open(DesktopSection.Operations) }
        engine.change(moves = mapOf("#1" to null)) { debts = listOf(debt(1, "Other")) }
        act { goBack() }
        assertNull(debts.selectedDebtId)
        assertNull(debts.error)
    }

    @Test
    fun theMarkedTemplateAndBudgetComeBack() {
        act { openTemplate("#2") }
        act { open(DesktopSection.Budget) }
        ledger.budget.selectBudget(2)
        act { openRecords(OperationFilter(category = "Food")) }
        ledger.budget.selectBudget(1)
        act { goBack() }
        assertEquals(2L, ledger.budget.state.value.selectedBudgetId)
        assertEquals(2L, ledger.budget.state.value.scrollToBudgetId)
        engine.change(moves = mapOf("#1" to null, "#2" to "#1")) { templates = listOf(template(1, "Net")) }
        act { goBack() }
        assertEquals(DesktopSection.Mandatory, ledger.navigation.state.value.section)
        assertEquals(1L, ledger.mandatory.state.value.selectedTemplateId)
        assertNull(ledger.mandatory.state.value.editDraft)
    }

    @Test
    fun theWholeJournalComesBackWithoutBeingReadAgain() {
        act { open(DesktopSection.Budget) }
        act { openRecords(OperationFilter(category = "Food")) }
        assertEquals(emptyList(), journal.records)
        val reads = engine.reads
        act { goBack() }
        assertEquals(3, journal.records.size)
        assertEquals(3, journal.journal.size)
        assertEquals(OperationFilter(), journal.filter)
        assertEquals(false, journal.loading)
        assertEquals(reads, engine.reads)
    }

    @Test
    fun aKeptJournalIsNotShownOnceTheLedgerHasChanged() {
        act { openRecords(OperationFilter(category = "Food")) }
        engine.change { records = listOf(record(1, "New")) }
        act { goBack() }
        assertEquals(listOf("New"), journal.records.map { it.note })

        act { openRecords(OperationFilter(category = "Food")) }
        engine.records = listOf(record(1, "Written by another program"))
        ledger.refreshAll()
        time.advance(1_000)
        ledger.operations.changeFilter(OperationFilter())
        time.advance(1_000)
        assertEquals(listOf("Written by another program"), journal.records.map { it.note })
    }

    private class ChangingEngine : FakeEngineAdapter() {
        var records = listOf(record(1, "A"), record(2, "B"), record(3, "C"))
        var debts = listOf(debt(1, "Aigerim"), debt(2, "Timur"))
        var templates = listOf(template(1, "Rent"), template(2, "Net"))
        var reads = 0
        private val revision = MutableStateFlow(0L)
        private val moves = mutableListOf<Pair<Long, Map<String, String?>>>()

        override val ledgerRevision get() = revision

        fun change(moves: Map<String, String?> = emptyMap(), write: ChangingEngine.() -> Unit) {
            write()
            this.moves += revision.value + 1 to moves
            revision.value++
        }

        override fun currentRowKey(row: KeyedRow, key: String, since: Long): String? =
            moves.filter { it.first > since }.fold(key as String?) { now, (_, map) ->
                if (now in map) map[now] else now
            }

        override suspend fun listRecords(filter: OperationFilter): List<OperationRecord> {
            reads++
            return records.filter { filter.category == null || it.category == filter.category }
        }

        override suspend fun listDebts(): List<DebtItem> = debts
        override suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem> = templates
        override suspend fun listBudgets(): List<BudgetItem> = listOf(budget(1), budget(2))
        override suspend fun listBudgetResults(today: String?): List<BudgetResultItem> = emptyList()
    }
}

private fun record(id: Long, note: String) = operationRecord(id = id, category = "Debt").copy(note = note, key = "#$id")

private fun debt(id: Long, name: String) = DebtItem(
    id = id,
    contactName = name,
    kind = "debt",
    totalAmount = money("10.00"),
    remainingAmount = money("5.00"),
    currency = "KZT",
    interestRate = "0",
    status = "open",
    createdAt = "2026-01-01",
    key = "#$id",
)

private fun template(id: Long, note: String) = MandatoryTemplateItem(
    id = id,
    walletId = 1,
    amountOriginal = money("10.00"),
    currency = "KZT",
    rateAtOperation = "1",
    amountBase = money("10.00"),
    category = "Bills",
    note = note,
    period = "monthly",
    date = "2026-01-05",
    autoPay = true,
    key = "#$id",
)

private fun budget(id: Long) = BudgetItem(
    id = id,
    category = "Food$id",
    scopeType = "category",
    scopeValue = "Food$id",
    startDate = "2026-01-01",
    endDate = "2026-01-31",
    limitBase = money("10.00"),
    includeMandatory = false,
)
