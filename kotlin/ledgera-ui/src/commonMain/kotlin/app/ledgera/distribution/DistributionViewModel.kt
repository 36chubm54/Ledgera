package app.ledgera.distribution

import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.bridge.DistributionEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.model.CreateDistributionItemRequest
import app.ledgera.model.CreateDistributionSubitemRequest
import app.ledgera.model.DistributionFrozenRow
import app.ledgera.model.DistributionItem
import app.ledgera.model.DistributionMonthlyResult
import app.ledgera.model.DistributionValidationError
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.validation.DateValidation
import app.ledgera.validation.LedgerDate
import app.ledgera.validation.currentLedgerDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class DistributionUiState(
    val startMonth: String = "${currentLedgerDate().year}-01",
    val endMonth: String = "${currentLedgerDate().year}-${currentLedgerDate().month.toString().padStart(2, '0')}",
    val items: List<DistributionItem> = emptyList(),
    val history: List<DistributionMonthlyResult> = emptyList(),
    val frozenRows: List<DistributionFrozenRow> = emptyList(),
    val expandedIds: Set<String> = emptySet(),
    val collapsedGroups: Set<String> = emptySet(),
    val selectedItemId: Long? = null,
    val selectedSubitemId: Long? = null,
    val selectedMonth: String? = null,
    val validation: List<DistributionValidationError> = emptyList(),
    val loading: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    /** The open form is being saved. */
    val saving: Boolean = false,
    /** Why the ledger refused what the open form holds; the form stays open and shows it. */
    val formError: String? = null,
)

/**
 * Days after a calendar month ends that it stays editable before automatic
 * fixation, so late income or expenses for that month can still be entered.
 */
const val DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS = 3

/** Upper limit of the user-configurable reserve, in days. */
const val MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS = 7

/** Clamps a stored or requested reserve into `0..MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS`. */
fun coerceDistributionAutoFreezeGraceDays(days: Int): Int =
    days.coerceIn(0, MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS)

private const val MILLIS_PER_DAY = 86_400_000L

/**
 * The `YYYY-MM` month before which closed months are automatically fixed.
 *
 * A month is fixed only once [graceDays] full days of the next month have
 * passed, [graceDays] being clamped to the allowed reserve range. With the
 * default of 3, May is fixed starting June 4, and on June 1-3 only months up
 * to April are.
 */
fun distributionAutoFreezeCutoffMonth(
    today: LedgerDate,
    graceDays: Int = DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
): String {
    val reserveDays = coerceDistributionAutoFreezeGraceDays(graceDays)
    val reference = DateValidation.fromEpochMillisUtc(
        DateValidation.toEpochMillisUtc(today) - reserveDays * MILLIS_PER_DAY,
    )
    return "${reference.year.toString().padStart(4, '0')}-${reference.month.toString().padStart(2, '0')}"
}

class DistributionViewModel(
    private val engine: DistributionEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    /** Null: closed months are not fixed by themselves. */
    autoFreezeGraceDays: Int? = DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
    private val today: () -> LedgerDate = ::currentLedgerDate,
    loadOnStart: Boolean = true,
) : LedgerScreen {
    private var autoFreezeGraceDays = autoFreezeGraceDays?.let(::coerceDistributionAutoFreezeGraceDays)
    private val mutableState = MutableStateFlow(DistributionUiState(loading = true))
    private val loads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = loads
    private var automaticFreezeInitialized = false
    /** The month the period on screen was last compared with. */
    private var month = currentMonth()
    val state: StateFlow<DistributionUiState> = mutableState.asStateFlow()

    init { if (loadOnStart) refresh() }

    fun updateStartMonth(value: String) = mutableState.update { it.copy(startMonth = value, error = null) }
    fun updateEndMonth(value: String) = mutableState.update { it.copy(endMonth = value, error = null) }
    fun close() {
        loads.cancel()
    }
    /**
     * Applies a new reserve from Settings. A shorter reserve may fix months
     * that are now past it, so automatic fixation runs again; months that are
     * already fixed stay fixed when the reserve grows.
     */
    fun updateAutoFreezeGraceDays(days: Int) {
        val normalized = coerceDistributionAutoFreezeGraceDays(days)
        if (autoFreezeGraceDays == null || normalized == autoFreezeGraceDays) return
        autoFreezeGraceDays = normalized
        automaticFreezeInitialized = false
        refresh()
    }

    fun selectMonth(month: String) = mutableState.update { it.copy(selectedMonth = month) }
    fun clearFeedback() = mutableState.update { it.copy(error = null, notice = null) }
    fun selectItem(itemId: Long) = mutableState.update { it.copy(selectedItemId = itemId, selectedSubitemId = null, error = null) }
    fun selectSubitem(itemId: Long, subitemId: Long) = mutableState.update { it.copy(selectedItemId = itemId, selectedSubitemId = subitemId, error = null) }
    fun selectPrevious(): Boolean = selectRelative(-1)
    fun selectNext(): Boolean = selectRelative(1)

    fun reportSelectionRequired() = mutableState.update {
        it.copy(error = "Select a distribution item first", notice = null)
    }

    private fun selectRelative(delta: Int): Boolean {
        val current = mutableState.value
        val nodes = visibleNodes(current)
        if (nodes.isEmpty()) return false
        val currentIndex = nodes.indexOfFirst {
            it.itemId == current.selectedItemId && it.subitemId == current.selectedSubitemId
        }
        val nextIndex = when {
            currentIndex >= 0 -> (currentIndex + delta).coerceIn(0, nodes.lastIndex)
            delta < 0 -> nodes.lastIndex
            else -> 0
        }
        val target = nodes[nextIndex]
        if (current.selectedItemId != target.itemId || current.selectedSubitemId != target.subitemId) {
            mutableState.value = current.copy(
                selectedItemId = target.itemId,
                selectedSubitemId = target.subitemId,
                error = null,
            )
        }
        return true
    }

    private fun visibleNodes(state: DistributionUiState): List<VisibleDistributionNode> = buildList {
        state.items
            .groupBy { it.groupKey() }
            .toSortedMap()
            .forEach { (group, items) ->
                if (group in state.collapsedGroups) return@forEach
                items.forEach { item ->
                    add(VisibleDistributionNode(item.id, null))
                    if (expandedKey(item.id) in state.expandedIds) {
                        item.subitems.forEach { subitem ->
                            add(VisibleDistributionNode(item.id, subitem.id))
                        }
                    }
                }
            }
    }

    private data class VisibleDistributionNode(
        val itemId: Long,
        val subitemId: Long?,
    )

    fun toggleExpanded(id: String) = mutableState.update { state ->
        val collapsing = id in state.expandedIds
        val hidesSelectedSubitem = collapsing &&
            state.selectedItemId != null &&
            id == expandedKey(state.selectedItemId) &&
            state.selectedSubitemId != null
        state.copy(
            expandedIds = if (collapsing) state.expandedIds - id else state.expandedIds + id,
            selectedSubitemId = if (hidesSelectedSubitem) null else state.selectedSubitemId,
            error = null,
        )
    }

    fun toggleGroup(group: String) = mutableState.update { state ->
        val collapsing = group !in state.collapsedGroups
        val selectedItem = state.items.firstOrNull { it.id == state.selectedItemId }
        val hidesSelection = collapsing && selectedItem?.groupKey() == group
        state.copy(
            collapsedGroups = if (collapsing) state.collapsedGroups + group else state.collapsedGroups - group,
            selectedItemId = if (hidesSelection) null else state.selectedItemId,
            selectedSubitemId = if (hidesSelection) null else state.selectedSubitemId,
            error = null,
        )
    }

    /** Reloads the period; [notice] is the toast to show (a mutation's result), kept through the reload. */
    override fun refresh() = refresh(notice = null)

    private fun refresh(notice: String?) {
        loads.cancel()
        followToday()
        val current = mutableState.value
        if (!current.periodComplete()) {
            mutableState.value = current.copy(error = "Period must use YYYY-MM and start must not be after end", loading = false)
            return
        }
        mutableState.value = current.copy(loading = true, error = null, notice = notice)
        load()
    }

    /**
     * The ledger changed: open dialogs, drafts and the message on screen stay as they are.
     * A period still being typed reloads once it is complete, not now with an error.
     */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        followToday()
        if (!mutableState.value.periodComplete()) return false
        load(quiet = true, reportFailure = reportFailure)
        return true
    }

    private fun currentMonth(): String = DateValidation.formatYmd(today()).take(7)

    /** The program stays open for days: a period that ended with this month goes on to the new one. */
    private fun followToday() {
        val before = month
        month = currentMonth()
        if (month == before) return
        mutableState.update {
            if (it.endMonth != before) return@update it
            val start = if (it.startMonth == "${before.take(4)}-01") "${month.take(4)}-01" else it.startMonth
            it.copy(startMonth = start, endMonth = month)
        }
    }

    private fun DistributionUiState.periodComplete(): Boolean =
        validMonth(startMonth) && validMonth(endMonth) && startMonth <= endMonth

    private fun load(quiet: Boolean = false, reportFailure: Boolean = true) {
        val current = mutableState.value
        loads.launch(
            quiet = quiet,
            reportFailure = reportFailure,
            onFailure = { error ->
                mutableState.value = mutableState.value.copy(
                    loading = loads.loadingAfter(mutableState.value.loading),
                    error = error.message ?: "Failed to load Distribution",
                )
            },
        ) { isCurrent ->
            val graceDays = autoFreezeGraceDays
            if (graceDays != null && !automaticFreezeInitialized) {
                engine.freezeClosedDistributionMonths(distributionAutoFreezeCutoffMonth(today(), graceDays))
                automaticFreezeInitialized = true
            }
            val payload = RefreshPayload(
                engine.distributionItems(true),
                engine.distributionHistory(current.startMonth, current.endMonth),
                engine.frozenDistributionRows(current.startMonth, current.endMonth),
                engine.validateDistribution(),
            )
            if (!isCurrent()) return@launch
            val latest = mutableState.value
            val itemsById = payload.items.associateBy { it.id }
            val validExpandedIds = latest.expandedIds.filterTo(mutableSetOf()) { key ->
                key.removePrefix("item-").toLongOrNull()?.let(itemsById::containsKey) == true
            }
            val selectedItem = itemsById[latest.selectedItemId]
                ?.takeIf { it.groupKey() !in latest.collapsedGroups }
            val selectedSubitem = selectedItem
                ?.subitems
                ?.firstOrNull { it.id == latest.selectedSubitemId }
                ?.takeIf { expandedKey(selectedItem.id) in validExpandedIds }
            val existingGroups = payload.items.mapTo(mutableSetOf()) { it.groupKey() }
            mutableState.value = latest.copy(
                items = payload.items,
                history = payload.history,
                frozenRows = payload.frozenRows,
                validation = payload.validation,
                loading = loads.loadingAfter(latest.loading),
                error = loads.errorAfter(latest.error),
                expandedIds = validExpandedIds,
                collapsedGroups = latest.collapsedGroups.intersect(existingGroups),
                selectedItemId = selectedItem?.id,
                selectedSubitemId = selectedSubitem?.id,
                selectedMonth = latest.selectedMonth?.takeIf { month ->
                    payload.history.any { it.month == month } || payload.frozenRows.any { it.month == month }
                },
            )
        }
    }

    /** The entry of an open window is no longer in the ledger: the window has closed. */
    fun reportEntryGone() = mutableState.update { it.copy(error = null, notice = ENTRY_GONE_NOTICE) }

    /** The form was changed or has gone: what was refused is no longer in it. */
    fun clearFormError() = mutableState.update { it.copy(formError = null) }

    // What a form sends: onSaved closes it, and after a refusal it stays open with what was typed.

    fun addItem(name: String, group: String, pct: Double, onSaved: () -> Unit = {}) = save(onSaved) {
        engine.createDistributionItem(CreateDistributionItemRequest(name.trim(), group.trim(), pct = pct))
    }
    fun addSubitem(itemId: Long, name: String, pct: Double, onSaved: () -> Unit = {}) = save(onSaved) {
        engine.createDistributionSubitem(CreateDistributionSubitemRequest(itemId, name.trim(), pct = pct))
    }
    fun updateItemPct(id: Long, pct: Double) = mutate { engine.updateDistributionItemPct(id, pct) }
    fun updateSubitemPct(id: Long, pct: Double) = mutate { engine.updateDistributionSubitemPct(id, pct) }
    fun updateItem(id: Long, name: String, pct: Double, onSaved: () -> Unit = {}) = save(onSaved) { engine.updateDistributionItem(id, name.trim(), pct) }
    fun updateSubitem(id: Long, name: String, pct: Double, onSaved: () -> Unit = {}) = save(onSaved) { engine.updateDistributionSubitem(id, name.trim(), pct) }
    fun renameItem(id: Long, name: String) = mutate { engine.renameDistributionItem(id, name.trim()) }
    fun renameSubitem(id: Long, name: String) = mutate { engine.renameDistributionSubitem(id, name.trim()) }
    fun deleteItem(id: Long) = mutate {
        if (!engine.deleteDistributionItem(id)) error("Distribution item was not found")
    }
    fun deleteSubitem(id: Long) = mutate {
        if (!engine.deleteDistributionSubitem(id)) error("Distribution subitem was not found")
    }

    fun toggleFixed(month: String) {
        scope.launch {
            runCatching {
                if (engine.isDistributionMonthFixed(month)) {
                    if (engine.isDistributionMonthAutoFixed(month)) error("Month $month is auto-fixed and cannot be unfixed")
                    engine.unfreezeDistributionMonth(month)
                } else engine.freezeDistributionMonth(month)
            }.onSuccess { refresh(notice = "Distribution row updated") }
                .onFailure { error -> mutableState.update { it.copy(error = error.message ?: "Failed to update row") } }
        }
    }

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
            runCatching { action() }
                .onSuccess {
                    onDone()
                    refresh(notice = "Distribution updated")
                }
                .onFailure { error -> onRefused(error.message ?: "Distribution update failed") }
        }
    }

    private data class RefreshPayload(
        val items: List<DistributionItem>,
        val history: List<DistributionMonthlyResult>,
        val frozenRows: List<DistributionFrozenRow>,
        val validation: List<DistributionValidationError>,
    )

    private fun validMonth(value: String): Boolean = value.matches(Regex("\\d{4}-(0[1-9]|1[0-2])"))
}

private fun expandedKey(itemId: Long): String = "item-$itemId"

/** The items without a group stand under this name, translated on screen. */
internal const val UNGROUPED = "Ungrouped"

internal fun DistributionItem.groupKey(): String = groupName.ifBlank { UNGROUPED }
