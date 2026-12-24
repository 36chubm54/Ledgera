package app.ledgera.dashboard

import app.ledgera.bridge.DashboardEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.model.DashboardSnapshot
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.validation.MoneyValidation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class DashboardUiState(
    val snapshot: DashboardSnapshot? = null,
    val selectedAssetId: Long? = null,
    val selectedCategory: String? = null,
    val selectedGoalId: Long? = null,
    val loading: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
)

class DashboardViewModel(
    private val engine: DashboardEngine,
    scope: CoroutineScope? = null,
    loadOnStart: Boolean = true,
) : LedgerScreen {
    private val ownsScope = scope == null
    private val workScope = scope ?: CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val mutationSupervisor = SupervisorJob(workScope.coroutineContext[Job])
    private val mutationScope = CoroutineScope(workScope.coroutineContext + mutationSupervisor)
    private val mutableState = MutableStateFlow(DashboardUiState(loading = true))
    private val loads = LatestLoad(workScope, engine::currentVersion)
    override val ledgerLoads get() = loads
    val state: StateFlow<DashboardUiState> = mutableState.asStateFlow()

    init { if (loadOnStart) refresh() }

    override fun refresh() = refresh(notice = null)

    /** Reloads the dashboard; [notice] is the toast to show (a mutation's result), kept through the reload. */
    private fun refresh(notice: String?) {
        mutableState.update { it.copy(loading = true, error = null, notice = notice) }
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
        loads.launch(
            quiet = quiet,
            reportFailure = reportFailure,
            onFailure = { error -> mutableState.update { it.copy(loading = loads.loadingAfter(it.loading), error = error.message ?: "Dashboard loading failed") } },
        ) { isCurrent ->
            val snapshot = engine.dashboardSnapshot()
            if (!isCurrent()) return@launch
            mutableState.update { current ->
                current.copy(
                    snapshot = snapshot,
                    selectedAssetId = current.selectedAssetId?.takeIf { id -> snapshot.assets.any { it.id == id } },
                    selectedGoalId = current.selectedGoalId?.takeIf { id -> snapshot.goals.any { it.id == id } },
                    loading = loads.loadingAfter(current.loading),
                    error = loads.errorAfter(current.error),
                )
            }
        }
    }

    fun selectAsset(asset: DashboardAsset) = mutableState.update { it.copy(selectedAssetId = asset.id) }
    fun selectCategory(category: String?) = mutableState.update { it.copy(selectedCategory = category, selectedAssetId = null) }
    fun selectGoal(goalId: Long) = mutableState.update { it.copy(selectedGoalId = goalId) }

    fun createAsset(name: String, category: String, currency: String, value: String, date: String, note: String) = mutate {
        engine.createDashboardAsset(name, category, currency, MoneyValidation.normalizeDecimalText(value), date, note)
    }
    fun updateAsset(assetId: Long, name: String, category: String, currency: String, value: String, snapshotDate: String, note: String) = mutate {
        engine.updateDashboardAsset(assetId, name, category, currency, MoneyValidation.normalizeDecimalText(value), snapshotDate, note)
    }
    fun addAssetSnapshot(assetId: Long, value: String, date: String, note: String) = mutate {
        engine.addDashboardAssetSnapshot(assetId, MoneyValidation.normalizeDecimalText(value), date, note)
    }
    fun saveAssetSnapshots(updates: List<DashboardAssetSnapshotUpdate>, date: String) = mutate {
        engine.addDashboardAssetSnapshots(
            updates
                .map { it.copy(value = MoneyValidation.normalizeDecimalText(it.value)) }
                .filter { it.value.isNotBlank() },
            date,
        )
    }
    fun setAssetActive(assetId: Long, active: Boolean) = mutate { engine.setDashboardAssetActive(assetId, active) }
    fun createGoal(title: String, target: String, currency: String, date: String?, note: String) = mutate {
        engine.createDashboardGoal(title, MoneyValidation.normalizeDecimalText(target), currency, date, note)
    }
    fun setGoalCompleted(goalId: Long, completed: Boolean) = mutate { engine.setDashboardGoalCompleted(goalId, completed) }
    fun deleteGoal(goalId: Long) = mutate { engine.deleteDashboardGoal(goalId) }

    private fun mutate(action: suspend () -> Any) {
        mutationScope.launch {
            try {
                action()
                refresh(notice = "Dashboard updated")
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                mutableState.update { it.copy(error = error.message ?: "Dashboard update failed") }
            }
        }
    }

    fun close() {
        loads.cancel()
        mutationSupervisor.cancel()
        if (ownsScope) workScope.cancel()
    }
}
