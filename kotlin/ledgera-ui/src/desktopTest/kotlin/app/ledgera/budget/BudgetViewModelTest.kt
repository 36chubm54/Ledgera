package app.ledgera.budget

import app.ledgera.ui.isMissingInput
import app.ledgera.bridge.BudgetEngine
import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.model.money
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.CreateBudgetRequest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class BudgetViewModelTest {
    @Test
    fun nonActiveBudgetUsesLifecycleStateForVisualStatus() {
        assertEquals("future", budgetVisualState("future", "on_track"))
        assertEquals("expired", budgetVisualState("expired", "on_track"))
        assertEquals("overpace", budgetVisualState("active", "overpace"))
    }

    @Test
    fun createDialogOpenedDuringRefreshSurvivesIt() {
        val engine = FakeBudgetEngine()
        val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        val gate = CompletableDeferred<Unit>()
        engine.listGate = gate
        viewModel.refresh()

        viewModel.openCreateDialog()
        gate.complete(Unit)

        assertEquals(BudgetDraft(), viewModel.state.value.createDraft)
        assertEquals(false, viewModel.state.value.loading)
    }

    @Test
    fun futureBudgetDateIsAcceptedAndConvertedAtEngineBoundary() {
        val engine = FakeBudgetEngine()
        val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.openCreateDialog()
        viewModel.updateDraft(
            BudgetDraft(
                scopeType = "category",
                scopeValue = "Travel",
                startDate = "31.12.2026",
                endDate = "31.12.2026",
                limitBase = "1000",
            )
        )
        viewModel.createBudget()

        assertEquals("2026-12-31", engine.created?.startDate)
        assertEquals("2026-12-31", engine.created?.endDate)
        assertEquals("Budget created", viewModel.state.value.notice)
    }

    @Test
    fun aNewBudgetWaitsForWhatIsStillEmpty() {
        val viewModel = BudgetViewModel(FakeBudgetEngine(), CoroutineScope(Dispatchers.Unconfined))
        val draft = BudgetDraft(scopeValue = "Travel", startDate = "01.12.2026", endDate = "31.12.2026", limitBase = "1000")

        assertEquals(null, viewModel.validateDraft(draft))
        listOf(BudgetDraft(), draft.copy(startDate = ""), draft.copy(limitBase = " ")).forEach {
            assertEquals(true, isMissingInput(viewModel.validateDraft(it)!!), "$it")
        }
        assertEquals("Budget limit must be positive", viewModel.validateDraft(draft.copy(limitBase = "0")))
    }

    @Test
    fun aBudgetCanBeLetGoOf() {
        val viewModel = BudgetViewModel(FakeBudgetEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.selectBudget(1)
        viewModel.clearSelection()
        assertEquals(null, viewModel.state.value.selectedBudgetId)
    }

    @Test
    fun anEmptyDateIsNamedInsteadOfItsFormat() {
        val viewModel = BudgetViewModel(FakeBudgetEngine(), CoroutineScope(Dispatchers.Unconfined))
        val draft = BudgetDraft(scopeValue = "Travel", startDate = "01.12.2026", endDate = "31.12.2026", limitBase = "1000")
        fun refusal(draft: BudgetDraft): String? {
            viewModel.openCreateDialog()
            viewModel.updateDraft(draft)
            viewModel.createBudget()
            return viewModel.state.value.error
        }

        assertEquals("Start date is required", refusal(draft.copy(startDate = "")))
        assertEquals("End date is required", refusal(draft.copy(endDate = " ")))
        assertEquals("Dates must use the selected regional date format", refusal(draft.copy(endDate = "31.12")))
    }

    @Test
    fun aBudgetForTheMandatoryCategoryCountsMandatoryPayments() {
        fun created(draft: BudgetDraft): Boolean? {
            val engine = FakeBudgetEngine()
            val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
            viewModel.openCreateDialog()
            viewModel.updateDraft(draft.copy(startDate = "01.12.2026", endDate = "31.12.2026", limitBase = "1000"))
            viewModel.createBudget()
            return engine.created?.includeMandatory
        }

        assertEquals(true, created(BudgetDraft(scopeValue = "Mandatory")))
        assertEquals(false, created(BudgetDraft(scopeValue = "Travel")))
        assertEquals(false, created(BudgetDraft(scopeType = "tag", scopeValue = "Mandatory")))
        assertEquals(true, created(BudgetDraft(scopeValue = "Travel", includeMandatory = true)))
    }

    @Test
    fun localizedLimitIsCanonicalizedBeforeCreate() {
        val engine = FakeBudgetEngine()
        val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.openCreateDialog()
        viewModel.updateDraft(
            BudgetDraft(
                scopeValue = "Travel",
                startDate = "31.12.2026",
                endDate = "31.12.2026",
                limitBase = "1000,50",
            )
        )
        viewModel.createBudget()

        assertEquals("1000.50", engine.created?.limitBase)
    }

    @Test
    fun invalidLimitDoesNotCallEngine() {
        val engine = FakeBudgetEngine()
        val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.openCreateDialog()
        viewModel.updateDraft(BudgetDraft(scopeValue = "Food", startDate = "01.01.2026", endDate = "31.01.2026", limitBase = "0"))
        viewModel.createBudget()

        assertEquals("Budget limit must be positive", viewModel.state.value.error)
        assertEquals(null, engine.created)
    }

    @Test
    fun typingWithinOneScopeDoesNotReloadSuggestions() {
        val engine = FakeBudgetEngine()
        val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.openCreateDialog()
        val initialCalls = engine.suggestionCalls
        viewModel.updateDraft(BudgetDraft(scopeValue = "F"))
        viewModel.updateDraft(BudgetDraft(scopeValue = "Fo"))

        assertEquals(initialCalls, engine.suggestionCalls)
    }

    @Test
    fun anOpenLimitFollowsAnotherDevice() {
        val engine = FakeBudgetEngine()
        fun limit(value: String) {
            engine.budgets = listOf(BudgetItem(1, "Food", "category", "Food", "2026-01-01", "2026-01-31", money(value), false))
        }
        limit("100.00")
        val viewModel = BudgetViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.selectBudget(1)
        viewModel.openEditLimit()

        limit("200.00")
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals("200,00", viewModel.state.value.editLimit)
        assertEquals(false, viewModel.state.value.changedElsewhere)

        viewModel.updateEditLimit("250")
        limit("300.00")
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals("250", viewModel.state.value.editLimit)
        assertEquals(true, viewModel.state.value.changedElsewhere)
        viewModel.takeChangedLimit()
        assertEquals("300,00", viewModel.state.value.editLimit)

        engine.budgets = emptyList()
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(null, viewModel.state.value.editLimitBudgetId)
        assertEquals(ENTRY_GONE_NOTICE, viewModel.state.value.notice)
        assertEquals(emptyList(), engine.limits)
    }
}

private class FakeBudgetEngine : BudgetEngine {
    var budgets = emptyList<BudgetItem>()
    val limits = mutableListOf<String>()
    var created: CreateBudgetRequest? = null
    var suggestionCalls: Int = 0
    var listGate: CompletableDeferred<Unit>? = null

    override suspend fun listBudgets(): List<BudgetItem> {
        listGate?.await()
        return budgets
    }
    override suspend fun listBudgetResults(today: String?): List<BudgetResultItem> = emptyList()
    override suspend fun budgetScopeSuggestions(scopeType: String): List<String> {
        suggestionCalls += 1
        return listOf("Food", "Travel")
    }
    override suspend fun createBudget(request: CreateBudgetRequest): BudgetItem {
        created = request
        return BudgetItem(1, request.category, request.scopeType, request.scopeValue, request.startDate, request.endDate, money(request.limitBase), request.includeMandatory)
    }
    override suspend fun updateBudgetLimit(budgetId: Long, limitBase: String): BudgetItem {
        limits += limitBase
        return budgets.first { it.id == budgetId }
    }
    override suspend fun deleteBudget(budgetId: Long): Boolean = true
}
