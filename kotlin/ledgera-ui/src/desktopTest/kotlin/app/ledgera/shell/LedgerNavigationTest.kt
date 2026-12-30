package app.ledgera.shell

import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationRecord
import app.ledgera.operations.FakeEngineAdapter
import app.ledgera.operations.operationRecord
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import app.ledgera.settings.SettingsPage
import app.ledgera.validation.DateValidation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

/** Going from place to place in an open ledger, as the window does it. */
class LedgerNavigationTest {
    private val time = ManualTime()
    private val engine = FilteringEngine()
    private val ledger = open()
    private val navigation = ledger.navigation
    private val journal get() = ledger.operations.state.value

    /** As the engine sends it with a figure. */
    private val food = OperationFilter(
        startDate = "2026-02-01",
        endDate = "2026-02-28",
        recordType = "expense",
        category = "Food",
        withoutTransfers = true,
        withoutTransferCategory = true,
    )
    private val salary = OperationFilter(category = "Salary")

    private fun open() = OpenLedger(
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

    private fun act(action: LedgerNavigation.() -> Unit) {
        navigation.action()
        time.advance(0)
    }

    private fun changeFilter(filter: OperationFilter) {
        ledger.operations.changeFilter(filter)
        time.advance(0)
    }

    private val section get() = navigation.state.value.section

    @Test
    fun backAndForwardWalkTheVisitedTabs() {
        assertEquals(DesktopSection.Operations, section)
        act { open(DesktopSection.Reports) }
        act { open(DesktopSection.Budget) }
        act { goBack() }
        assertEquals(DesktopSection.Reports, section)
        act { goBack() }
        assertEquals(DesktopSection.Operations, section)
        assertFalse(navigation.state.value.canGoBack)

        act { goForward() }
        act { goForward() }
        assertEquals(DesktopSection.Budget, section)
        assertFalse(navigation.state.value.canGoForward)
    }

    @Test
    fun openingATabAfterGoingBackDropsTheForwardPath() {
        act { open(DesktopSection.Reports) }
        act { goBack() }
        act { open(DesktopSection.Debts) }
        assertFalse(navigation.state.value.canGoForward)
        assertEquals(listOf(DesktopSection.Operations), navigation.state.value.backStack.map { it.section })
    }

    @Test
    fun historyIgnoresTheOpenTabAndEmptyEnds() {
        act { open(DesktopSection.Operations) }
        act { goBack() }
        act { goForward() }
        assertEquals(LedgerNavigationState(), navigation.state.value)
    }

    @Test
    fun historyKeepsOnlyTheNewestPlaces() {
        repeat(MAX_HISTORY) {
            navigation.open(DesktopSection.Reports)
            navigation.open(DesktopSection.Operations)
        }
        assertEquals(MAX_HISTORY, navigation.state.value.backStack.size)
    }

    @Test
    fun settingsPageSurvivesLeavingTheTabAndStaysOutOfTheHistory() {
        act { open(DesktopSection.Settings) }
        ledger.shell.selectSettingsPage(SettingsPage.Currencies)
        act { open(DesktopSection.Reports) }
        act { goBack() }
        assertEquals(DesktopSection.Settings, section)
        assertEquals(SettingsPage.Currencies, ledger.shell.state.value.settingsPage)
        assertEquals(1, navigation.state.value.backStack.size)
    }

    @Test
    fun tabsOfOneRowAreOneStepOfTheHistory() {
        act { open(DesktopSection.Reports) }
        act { turnTo(DesktopSection.Budget) }
        act { turnTo(DesktopSection.Debts) }
        assertEquals(DesktopSection.Debts, section)
        act { goBack() }
        assertEquals(DesktopSection.Operations, section)
        assertTrue(navigation.state.value.cameBack)
        act { open(DesktopSection.Reports) }
        assertFalse(navigation.state.value.cameBack)
    }

    @Test
    fun onlyAFigureAsksForTheJournalToComeIntoView() {
        act { open(DesktopSection.Analytics) }
        assertFalse(journal.journalWanted)
        act { openRecords(food) }
        assertTrue(journal.journalWanted)
        ledger.operations.journalBroughtIntoView()
        assertFalse(journal.journalWanted)

        act { openRecords(salary) }
        act { goBack() }
        assertFalse(journal.journalWanted, "Back returns to its own place")
    }

    @Test
    fun aFigureOpensItsRecordsAndBackGivesThePreviousFilterBack() {
        changeFilter(salary)
        act { open(DesktopSection.Analytics) }
        act { openRecords(food) }
        assertEquals(DesktopSection.Operations, section)
        assertEquals(food, engine.lastFilter, "the engine gets exactly the filter it sent")
        assertEquals(DateValidation.formatYmdToDmy("2026-02-01"), journal.filter.startDate)
        assertEquals(listOf(2L), journal.records.map { it.id })

        act { goBack() }
        assertEquals(DesktopSection.Analytics, section)
        assertEquals(salary, journal.filter, "the journal is as it was before the figure")
        assertEquals(listOf(1L), journal.records.map { it.id })

        act { goForward() }
        assertEquals(DesktopSection.Operations, section)
        assertEquals("Food", journal.filter.category)
        assertEquals(listOf(2L), journal.records.map { it.id })

        act { goBack() }
        act { goBack() }
        assertEquals(DesktopSection.Operations, section)
        assertEquals(salary, journal.filter)
    }

    @Test
    fun editingTheFilterChangesTheStepAndAddsNone() {
        act { open(DesktopSection.Budget) }
        act { openRecords(food) }
        val steps = navigation.state.value.backStack.size
        changeFilter(journal.filter.copy(category = "Salary"))
        assertEquals(steps, navigation.state.value.backStack.size)

        act { open(DesktopSection.Reports) }
        act { goBack() }
        assertEquals("Salary", journal.filter.category, "back to the filter as it was edited")
    }

    @Test
    fun aTabOpenedByHandKeepsTheFilterChosenLater() {
        act { open(DesktopSection.Reports) }
        act { open(DesktopSection.Operations) }
        changeFilter(salary)
        act { goBack() }
        assertEquals(DesktopSection.Reports, section)
        assertEquals(salary, journal.filter, "no figure replaced it, so there is nothing to give back")
    }

    @Test
    fun openingTheSameRecordsAgainAddsNoStep() {
        act { openRecords(food) }
        assertEquals(1, navigation.state.value.backStack.size)
        act { openRecords(food) }
        assertEquals(1, navigation.state.value.backStack.size)
        assertEquals(listOf(2L), journal.records.map { it.id })
    }

    @Test
    fun aHalfTypedDateDoesNotComeBack() {
        changeFilter(salary)
        changeFilter(salary.copy(startDate = "01.1"))
        act { open(DesktopSection.Analytics) }
        act { openRecords(food) }
        act { goBack() }
        assertEquals(salary, journal.filter)
        assertEquals(listOf(1L), journal.records.map { it.id })
    }

    @Test
    fun aFigureDropsTheMarksOfSelectiveDelete() {
        ledger.operations.startSelectiveDelete()
        ledger.operations.toggleBulkRecord(1)
        assertEquals(setOf(1L), journal.selectedBulkRecordIds)
        act { open(DesktopSection.Analytics) }
        act { openRecords(food) }
        assertFalse(journal.selectiveDeleteMode)
        assertTrue(journal.selectedBulkRecordIds.isEmpty())
        assertTrue(journal.filterActive, "the whole ledger cannot be deleted from here")
    }

    @Test
    fun aRecordHiddenByTheFilterIsShownAndBackRestoresTheFilter() {
        changeFilter(salary)
        act { open(DesktopSection.Mandatory) }
        act { openRecord(2) }
        assertEquals(DesktopSection.Operations, section)
        assertEquals(OperationFilter(), journal.filter)
        assertNotNull(journal.journalHighlight)
        act { goBack() }
        assertEquals(DesktopSection.Mandatory, section)
        assertEquals(salary, journal.filter)
    }

    @Test
    fun anotherOpenLedgerStartsWithAnEmptyHistory() {
        act { openRecords(food) }
        assertEquals(LedgerNavigationState(), open().navigation.state.value)
    }

    /** Lists by category, which is enough to tell the filters of these tests apart. */
    private class FilteringEngine : FakeEngineAdapter(
        records = mutableListOf(
            operationRecord(id = 1).copy(category = "Salary"),
            operationRecord(id = 2).copy(category = "Food"),
        ),
    ) {
        var lastFilter: OperationFilter? = null

        override suspend fun listRecords(filter: OperationFilter): List<OperationRecord> {
            lastFilter = filter
            return super.listRecords(filter).filter { filter.category == null || it.category == filter.category }
        }
    }
}
