package app.ledgera.budget

import app.ledgera.bridge.BudgetEngine
import app.ledgera.bridge.KeyedRow
import app.ledgera.bridge.currentVersion
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.CreateBudgetRequest
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LOCAL_KEY_PREFIX
import app.ledgera.shell.LedgerScreen
import app.ledgera.shell.PlaceRow
import app.ledgera.shell.PlaceRows
import app.ledgera.shell.findIn
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

data class BudgetDraft(
    val scopeType: String = "category",
    val scopeValue: String = "",
    val startDate: String = "",
    val endDate: String = "",
    val limitBase: String = "",
    val includeMandatory: Boolean = false,
)

data class BudgetUiState(
    val loading: Boolean = false,
    val budgets: List<BudgetItem> = emptyList(),
    val results: List<BudgetResultItem> = emptyList(),
    val suggestions: List<String> = emptyList(),
    val selectedBudgetId: Long? = null,
    /** The budget Back returned to; the list brings it into view once. */
    val scrollToBudgetId: Long? = null,
    val createDraft: BudgetDraft? = null,
    val editLimitBudgetId: Long? = null,
    val editLimit: String = "",
    val deleteBudgetId: Long? = null,
    val error: String? = null,
    val notice: String? = null,
)

class BudgetViewModel(
    private val engine: BudgetEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    loadOnStart: Boolean = true,
) : LedgerScreen, PlaceRows {
    private val mutableState = MutableStateFlow(BudgetUiState(loading = true))
    val state: StateFlow<BudgetUiState> = mutableState.asStateFlow()
    private val loads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = loads

    /** Finds the budget Back returns to in a list that is up to date. */
    private var pendingBudget: ((List<BudgetItem>) -> BudgetItem?)? = null

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        val current = mutableState.value
        mutableState.value = current.copy(
            createDraft = current.createDraft?.let { it.copy(startDate = it.startDate.reformat(), endDate = it.endDate.reformat()) },
        )
    }
    private var suggestionsJob: Job? = null
    private var suggestionsGeneration = 0L

    init { if (loadOnStart) refresh() }

    override fun refresh() {
        mutableState.value = mutableState.value.copy(loading = true, error = null)
        load()
    }

    /**
     * The ledger changed: open dialogs, drafts and the message on screen stay as they are.
     */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        load(quiet = true, reportFailure = reportFailure)
        return true
    }

    private fun load(quiet: Boolean = false, reportFailure: Boolean = true) {
        val previous = mutableState.value
        loads.launch(quiet = quiet, reportFailure = reportFailure, onFailure = { error ->
            mutableState.value = mutableState.value.copy(
                loading = loads.loadingAfter(mutableState.value.loading),
                error = error.message ?: "Failed to load budgets",
            )
        }) { isCurrent ->
            val suggestionScopeType = previous.createDraft?.scopeType ?: "category"
            val suggestions = if (previous.suggestions.isEmpty()) {
                engine.budgetScopeSuggestions(suggestionScopeType)
            } else {
                null
            }
            val budgets = engine.listBudgets()
            val results = engine.listBudgetResults()
            if (!isCurrent()) return@launch
            // Merge into the state as it is now: a create dialog or selection made while
            // loading is kept, not replaced by the snapshot taken before the load.
            val current = mutableState.value
            val back = pendingBudget
            pendingBudget = null
            val returned = back?.invoke(budgets)?.id
            mutableState.value = current.copy(
                loading = loads.loadingAfter(current.loading),
                error = loads.errorAfter(current.error),
                budgets = budgets,
                results = results,
                suggestions = suggestions ?: current.suggestions,
                selectedBudgetId = if (back != null) returned else current.selectedBudgetId?.takeIf { id -> budgets.any { it.id == id } },
                scrollToBudgetId = if (back != null) returned else current.scrollToBudgetId,
                editLimitBudgetId = current.editLimitBudgetId?.takeIf { id -> budgets.any { it.id == id } },
                deleteBudgetId = current.deleteBudgetId?.takeIf { id -> budgets.any { it.id == id } },
            )
        }
    }

    override fun markedRow(): PlaceRow? {
        if (!loads.settled) return null
        val current = mutableState.value
        val budget = current.budgets.firstOrNull { it.id == current.selectedBudgetId } ?: return null
        return PlaceRow(budget.key(), budget.looks(), engine.ledgerRevision.value)
    }

    override fun returnTo(row: PlaceRow) {
        val find = { budgets: List<BudgetItem> -> row.findIn(budgets, engine, KeyedRow.Budget, { it.key() }, { it.looks() }) }
        if (loads.settled) {
            val found = find(mutableState.value.budgets)?.id
            mutableState.value = mutableState.value.copy(selectedBudgetId = found, scrollToBudgetId = found)
        } else {
            pendingBudget = find
        }
    }

    /** The list has scrolled to the budget Back returned to. */
    fun budgetShown() { mutableState.value = mutableState.value.copy(scrollToBudgetId = null) }

    // Budgets keep their local ids, so they need no key from the engine.
    private fun BudgetItem.key(): String = "$LOCAL_KEY_PREFIX$id"
    private fun BudgetItem.looks(): List<Any?> = listOf(scopeType, scopeValue, startDate, endDate)

    fun clearFeedback() { mutableState.value = mutableState.value.copy(error = null, notice = null) }
    fun selectBudget(id: Long) { pendingBudget = null; mutableState.value = mutableState.value.copy(selectedBudgetId = id, error = null) }
    fun selectPrevious() = selectRelative(-1)
    fun selectNext() = selectRelative(1)

    private fun selectRelative(delta: Int) {
        val state = mutableState.value
        val results = state.results
        if (results.isEmpty()) return
        val currentIndex = results.indexOfFirst { it.budget.id == state.selectedBudgetId }
        val nextIndex = if (currentIndex < 0) {
            0
        } else {
            (currentIndex + delta).coerceIn(0, results.lastIndex)
        }
        mutableState.value = state.copy(selectedBudgetId = results[nextIndex].budget.id, error = null)
    }

    fun openCreateDialog() {
        val shouldLoadSuggestions = mutableState.value.suggestions.isEmpty()
        mutableState.value = mutableState.value.copy(createDraft = BudgetDraft(), error = null, notice = null)
        if (shouldLoadSuggestions) loadSuggestions("category")
    }

    fun closeCreateDialog() {
        cancelSuggestionsJob()
        mutableState.value = mutableState.value.copy(createDraft = null, error = null)
    }

    fun updateDraft(draft: BudgetDraft) {
        val previousScopeType = mutableState.value.createDraft?.scopeType
        mutableState.value = mutableState.value.copy(createDraft = draft, error = null, notice = null)
        if (draft.scopeType != previousScopeType) {
            loadSuggestions(draft.scopeType)
        }
    }

    private fun loadSuggestions(scopeType: String) {
        cancelSuggestionsJob()
        val generation = ++suggestionsGeneration
        mutableState.value = mutableState.value.copy(suggestions = emptyList())
        suggestionsJob = scope.launch {
            try {
                val suggestions = engine.budgetScopeSuggestions(scopeType)
                if (generation == suggestionsGeneration && mutableState.value.createDraft?.scopeType == scopeType) {
                    mutableState.value = mutableState.value.copy(suggestions = suggestions)
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                if (generation == suggestionsGeneration && mutableState.value.createDraft?.scopeType == scopeType) {
                    mutableState.value = mutableState.value.copy(
                        error = error.message ?: "Failed to load budget suggestions",
                        suggestions = emptyList(),
                    )
                }
            }
        }
    }

    private fun cancelSuggestionsJob() {
        suggestionsGeneration += 1
        suggestionsJob?.cancel()
        suggestionsJob = null
    }

    fun createBudget() {
        val draft = mutableState.value.createDraft ?: return
        validateDraft(draft)?.let { return fail(it) }
        mutableState.value = mutableState.value.copy(loading = true, error = null)
        scope.launch {
            runCatching {
                engine.createBudget(
                    CreateBudgetRequest(
                        category = draft.scopeValue.trim(),
                        scopeType = draft.scopeType,
                        scopeValue = draft.scopeValue.trim(),
                        startDate = DateValidation.formatDmyToYmd(draft.startDate)!!,
                        endDate = DateValidation.formatDmyToYmd(draft.endDate)!!,
                        limitBase = MoneyValidation.normalizeDecimalText(draft.limitBase),
                        includeMandatory = draft.includeMandatory,
                    )
                )
            }.onSuccess {
                mutableState.value = mutableState.value.copy(createDraft = null, loading = false, notice = "Budget created")
                refresh()
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(loading = false, error = error.message ?: "Failed to create budget")
            }
        }
    }

    fun openEditLimit() {
        val selected = mutableState.value.budgets.firstOrNull { it.id == mutableState.value.selectedBudgetId } ?: return fail("Select a budget first")
        mutableState.value = mutableState.value.copy(editLimitBudgetId = selected.id, editLimit = selected.limitBase.toDecimalText(), error = null)
    }
    fun closeEditLimit() { mutableState.value = mutableState.value.copy(editLimitBudgetId = null, error = null) }
    fun updateEditLimit(value: String) { mutableState.value = mutableState.value.copy(editLimit = value, error = null) }
    fun saveEditLimit() {
        val state = mutableState.value
        val id = state.editLimitBudgetId ?: return
        if (MoneyValidation.validatePositiveAmount(state.editLimit) != null) return fail("Budget limit must be positive")
        mutableState.value = state.copy(loading = true, error = null)
        scope.launch {
            runCatching { engine.updateBudgetLimit(id, MoneyValidation.normalizeDecimalText(state.editLimit)) }
                .onSuccess { mutableState.value = mutableState.value.copy(editLimitBudgetId = null, loading = false, notice = "Budget limit updated"); refresh() }
                .onFailure { error -> mutableState.value = mutableState.value.copy(loading = false, error = error.message ?: "Failed to update budget") }
        }
    }

    fun requestDelete() {
        if (mutableState.value.budgets.none { it.id == mutableState.value.selectedBudgetId }) return fail("Select a budget first")
        mutableState.value = mutableState.value.copy(deleteBudgetId = mutableState.value.selectedBudgetId, error = null)
    }
    fun closeDelete() { mutableState.value = mutableState.value.copy(deleteBudgetId = null, error = null) }
    fun deleteBudget() {
        val id = mutableState.value.deleteBudgetId ?: return
        mutableState.value = mutableState.value.copy(loading = true, error = null)
        scope.launch {
            runCatching { engine.deleteBudget(id) }
                .onSuccess { mutableState.value = mutableState.value.copy(deleteBudgetId = null, selectedBudgetId = null, loading = false, notice = "Budget deleted"); refresh() }
                .onFailure { error -> mutableState.value = mutableState.value.copy(loading = false, error = error.message ?: "Failed to delete budget") }
        }
    }

    private fun validateDraft(draft: BudgetDraft): String? {
        if (draft.scopeValue.trim().isEmpty()) return "Category or tag is required"
        if (draft.startDate.isBlank()) return "Enter the start date"
        if (draft.endDate.isBlank()) return "Enter the end date"
        val start = DateValidation.parseDmyStrict(draft.startDate.trim())
        val end = DateValidation.parseDmyStrict(draft.endDate.trim())
        if (start == null || end == null) return "Dates must use the selected regional date format"
        if (start > end) return "Start date must be before end date"
        if (MoneyValidation.validatePositiveAmount(draft.limitBase) != null) return "Budget limit must be positive"
        return null
    }

    private fun fail(message: String) { mutableState.value = mutableState.value.copy(error = message, notice = null) }
}
