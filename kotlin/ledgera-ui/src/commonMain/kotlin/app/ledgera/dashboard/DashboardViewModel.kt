package app.ledgera.dashboard

import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.bridge.DashboardEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.GoalAmount
import app.ledgera.model.GoalMoney
import app.ledgera.model.GoalRequest
import app.ledgera.operations.CreatedRow
import app.ledgera.operations.RowHighlight
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.validation.MoneyValidation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A row of the dashboard: assets and goals are numbered apart. */
sealed interface DashboardRow {
    data class Asset(val id: Long) : DashboardRow
    data class Goal(val id: Long) : DashboardRow
}

internal const val ASSET_ADDED_HIDDEN_NOTICE = "Asset added, but hidden by the selected category"

data class DashboardUiState(
    val snapshot: DashboardSnapshot? = null,
    val selectedAssetId: Long? = null,
    val selectedCategory: String? = null,
    val selectedGoalId: Long? = null,
    /** The asset or goal just created, to bring into view and flash once. */
    val highlight: RowHighlight<DashboardRow>? = null,
    val loading: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    /** An open form is being saved, or its entry deleted. */
    val saving: Boolean = false,
    /** Why the ledger refused what the open form holds; the form stays open and shows it. */
    val formError: String? = null,
)

class DashboardViewModel(
    private val engine: DashboardEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    loadOnStart: Boolean = true,
) : LedgerScreen {
    private val mutableState = MutableStateFlow(DashboardUiState(loading = true))
    private val loads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = loads
    val state: StateFlow<DashboardUiState> = mutableState.asStateFlow()

    /** The asset or goal just created, until the reloaded dashboard has it. */
    private val createdRow = CreatedRow<DashboardRow>()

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
            val created = createdRow.take { row ->
                when (row) {
                    is DashboardRow.Asset -> snapshot.assets.any { it.id == row.id }
                    is DashboardRow.Goal -> snapshot.goals.any { it.id == row.id }
                }
            }
            val createdAsset = (created?.key as? DashboardRow.Asset)?.let { row -> snapshot.assets.first { it.id == row.id } }
            mutableState.update { current ->
                val hidden = createdAsset != null && !createdAsset.shownIn(current.selectedCategory)
                current.copy(
                    snapshot = snapshot,
                    highlight = created?.takeUnless { hidden } ?: current.highlight,
                    notice = if (hidden) ASSET_ADDED_HIDDEN_NOTICE else current.notice,
                    selectedAssetId = current.selectedAssetId?.takeIf { id -> snapshot.assets.any { it.id == id } },
                    selectedGoalId = current.selectedGoalId?.takeIf { id -> snapshot.goals.any { it.id == id } },
                    loading = loads.loadingAfter(current.loading),
                    error = loads.errorAfter(current.error),
                )
            }
        }
    }

    /** The screen has started showing [highlight]; it is not shown again on recomposition. */
    fun highlightShown(highlight: RowHighlight<DashboardRow>) =
        mutableState.update { if (it.highlight == highlight) it.copy(highlight = null) else it }

    /** One row is selected at a time, an asset or a goal: Delete acts on the one that is highlighted. */
    fun selectAsset(asset: DashboardAsset) = mutableState.update { it.copy(selectedAssetId = asset.id, selectedGoalId = null) }
    fun selectCategory(category: String?) = mutableState.update { it.copy(selectedCategory = category, selectedAssetId = null) }
    fun clearSelection() = mutableState.update { it.copy(selectedAssetId = null, selectedGoalId = null) }
    fun selectGoal(goalId: Long) = mutableState.update { it.copy(selectedGoalId = goalId, selectedAssetId = null) }

    /** The entry of an open window is no longer in the ledger: the window has closed. */
    fun reportEntryGone() = mutableState.update { it.copy(error = null, notice = ENTRY_GONE_NOTICE) }

    /** The toast has been shown; an error stays on the page until the next load. */
    fun clearNotice() = mutableState.update { it.copy(notice = null) }

    /** The form was changed or has gone: what was refused is no longer in it. */
    fun clearFormError() = mutableState.update { it.copy(formError = null) }

    // What a form sends: onSaved closes it, and after a refusal it stays open with what was typed.

    fun createAsset(name: String, category: String, currency: String, value: String, date: String, note: String, onSaved: () -> Unit = {}) = save(onSaved) {
        engine.createDashboardAsset(name, category, currency, MoneyValidation.normalizeDecimalText(value), date, note)
            .also { createdRow.remember(DashboardRow.Asset(it.id)) }
    }
    fun updateAsset(assetId: Long, name: String, category: String, currency: String, value: String, snapshotDate: String, note: String, onSaved: () -> Unit = {}) = save(onSaved) {
        engine.updateDashboardAsset(assetId, name, category, currency, MoneyValidation.normalizeDecimalText(value), snapshotDate, note)
    }
    fun addAssetSnapshot(assetId: Long, value: String, date: String, note: String) = mutate {
        engine.addDashboardAssetSnapshot(assetId, MoneyValidation.normalizeDecimalText(value), date, note)
    }
    fun saveAssetSnapshots(updates: List<DashboardAssetSnapshotUpdate>, date: String, onSaved: () -> Unit = {}) = save(onSaved) {
        engine.addDashboardAssetSnapshots(
            updates
                .map { it.copy(value = MoneyValidation.normalizeDecimalText(it.value)) }
                .filter { it.value.isNotBlank() },
            date,
        )
    }
    fun activateAsset(assetId: Long) = mutate { engine.activateDashboardAsset(assetId) }
    fun deactivateAsset(assetId: Long, day: String, onSaved: () -> Unit = {}) = save(onSaved) { engine.deactivateDashboardAsset(assetId, day) }
    fun deleteAsset(assetId: Long, day: String, onSaved: () -> Unit = {}) = save(onSaved) { engine.deleteDashboardAsset(assetId, day) }
    fun eraseAsset(assetId: Long, onSaved: () -> Unit = {}) = save(onSaved) { engine.eraseDashboardAsset(assetId) }
    fun createGoal(request: GoalRequest, onSaved: () -> Unit = {}) = save(onSaved) {
        engine.createDashboardGoal(request.normalized()).also { createdRow.remember(DashboardRow.Goal(it.id)) }
    }
    fun updateGoal(goalId: Long, request: GoalRequest, onSaved: () -> Unit = {}) = save(onSaved) { engine.updateDashboardGoal(goalId, request.normalized()) }

    /** What the goal in the open form would count now; null when it cannot be told. */
    suspend fun goalAmount(currency: String, money: GoalMoney?): GoalAmount? =
        try {
            engine.dashboardGoalAmount(currency, money)
        } catch (error: CancellationException) {
            throw error
        } catch (_: Throwable) {
            null
        }

    private fun GoalRequest.normalized() = copy(targetAmount = MoneyValidation.normalizeDecimalText(targetAmount))

    fun setGoalCompleted(goalId: Long, completed: Boolean) = mutate { engine.setDashboardGoalCompleted(goalId, completed) }
    fun deleteGoal(goalId: Long, onSaved: () -> Unit = {}) = save(onSaved) { engine.deleteDashboardGoal(goalId) }

    /** What an open form asks for; a second press while it is being saved does nothing. */
    private fun save(onSaved: () -> Unit, action: suspend () -> Any) {
        if (mutableState.value.saving) return
        mutableState.update { it.copy(saving = true, formError = null) }
        mutate(
            onDone = {
                mutableState.update { it.copy(saving = false) }
                onSaved()
            },
            onRefused = { reason -> mutableState.update { it.copy(saving = false, formError = reason) } },
            action = action,
        )
    }

    private fun mutate(
        onDone: () -> Unit = {},
        onRefused: (String) -> Unit = { reason -> mutableState.update { it.copy(error = reason) } },
        action: suspend () -> Any,
    ) {
        scope.launch {
            try {
                action()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                onRefused(error.message ?: "Dashboard update failed")
                return@launch
            }
            onDone()
            refresh(notice = "Dashboard updated")
        }
    }
}

/** Whether the asset list shows the asset when [category] is picked in the chart. */
internal fun DashboardAsset.shownIn(category: String?): Boolean = category == null || this.category == category
