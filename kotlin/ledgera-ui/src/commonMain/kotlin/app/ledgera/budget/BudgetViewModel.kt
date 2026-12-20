package app.ledgera.budget

import app.ledgera.bridge.BudgetEngine
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.CreateBudgetRequest
import app.ledgera.shell.LatestLoad
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.validation.currentLedgerDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CancellationException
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
) {
    private val mutableState = MutableStateFlow(BudgetUiState(loading = true))
    val state: StateFlow<BudgetUiState> = mutableState.asStateFlow()
    private val loads = LatestLoad(scope)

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

    private var firstLoadStarted = false

    init { if (loadOnStart) ensureLoaded() }

    /**
     * Starts the first load unless one already ran. At startup the app defers hidden tabs:
     * they load when opened or once the first screen has settled.
     */
    fun ensureLoaded() {
        if (!firstLoadStarted) refresh(reloadSuggestions = true)
    }

    /**
     * Reload after another device's changes arrived: open dialogs, drafts and the message
     * on screen stay as they are.
     */
    fun reloadAfterSync() = refresh(keepError = true)

    fun refresh(reloadSuggestions: Boolean = false, keepError: Boolean = false) {
        firstLoadStarted = true
        val previous = mutableState.value
        mutableState.value = previous.copy(loading = true, error = if (keepError) previous.error else null)
        loads.launch(onFailure = { error ->
            mutableState.value = mutableState.value.copy(loading = false, error = error.message ?: "Failed to load budgets")
        }) { isCurrent ->
            val suggestionScopeType = previous.createDraft?.scopeType ?: "category"
            val suggestions = if (reloadSuggestions || previous.suggestions.isEmpty()) {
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
            mutableState.value = current.copy(
                loading = false,
                budgets = budgets,
                results = results,
                suggestions = suggestions ?: current.suggestions,
                selectedBudgetId = current.selectedBudgetId?.takeIf { id -> budgets.any { it.id == id } },
                editLimitBudgetId = current.editLimitBudgetId?.takeIf { id -> budgets.any { it.id == id } },
                deleteBudgetId = current.deleteBudgetId?.takeIf { id -> budgets.any { it.id == id } },
            )
        }
    }

    fun clearFeedback() { mutableState.value = mutableState.value.copy(error = null, notice = null) }
    fun selectBudget(id: Long) { mutableState.value = mutableState.value.copy(selectedBudgetId = id, error = null) }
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
        val start = DateValidation.parseDmyStrict(draft.startDate.trim())
        val end = DateValidation.parseDmyStrict(draft.endDate.trim())
        if (start == null || end == null) return "Dates must use the selected regional date format"
        if (start > end) return "Start date must be before end date"
        if (MoneyValidation.validatePositiveAmount(draft.limitBase) != null) return "Budget limit must be positive"
        return null
    }

    private fun fail(message: String) { mutableState.value = mutableState.value.copy(error = message, notice = null) }
}
