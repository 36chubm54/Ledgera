package app.ledgera.analytics

import app.ledgera.bridge.AnalyticsEngine
import app.ledgera.model.AnalyticsFilters
import app.ledgera.model.AnalyticsSnapshot
import app.ledgera.shell.LatestLoad
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentLedgerDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

data class AnalyticsUiState(
    val periodStart: String = DateValidation.formatDmy(currentLedgerDate().copy(month = 1, day = 1)),
    val periodEnd: String = DateValidation.formatDmy(currentLedgerDate()),
    val category: String = "",
    val tag: String = "",
    val tagMode: String = "or",
    val totalsMode: String = "fixed",
    val groupByCategory: Boolean = false,
    val categories: List<String> = emptyList(),
    val tags: List<String> = emptyList(),
    val breakdownMode: String = "category",
    val piePeriod: String = "all_time",
    val dailyMonth: String = DateValidation.formatYmd(currentLedgerDate()).take(7),
    val monthlyYear: String = DateValidation.formatYmd(currentLedgerDate()).take(4),
    val infographicMonths: List<String> = emptyList(),
    val infographicYears: List<String> = emptyList(),
    val snapshot: AnalyticsSnapshot? = null,
    val loading: Boolean = false,
    val error: String? = null,
)

private data class AnalyticsRefreshPayload(
    val snapshot: AnalyticsSnapshot,
    val categories: List<String>,
    val tags: List<String>,
    val months: List<String>,
    val years: List<String>,
)

class AnalyticsViewModel(
    private val engine: AnalyticsEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    loadOnStart: Boolean = true,
) {
    // A deferred first load shows the loading state, not an empty report, until it starts.
    private val mutableState = MutableStateFlow(AnalyticsUiState(loading = !loadOnStart))
    private val loads = LatestLoad(scope)
    val state: StateFlow<AnalyticsUiState> = mutableState.asStateFlow()

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        val current = mutableState.value
        mutableState.value = current.copy(periodStart = current.periodStart.reformat(), periodEnd = current.periodEnd.reformat())
    }

    private var firstLoadStarted = false

    init { if (loadOnStart) ensureLoaded() }

    /**
     * Starts the first load unless one already ran. At startup the app defers hidden tabs:
     * they load when opened or once the first screen has settled.
     */
    fun ensureLoaded() {
        if (!firstLoadStarted) generate()
    }

    fun updatePeriodStart(value: String) = mutableState.update { it.copy(periodStart = value, error = null) }
    fun updatePeriodEnd(value: String) = mutableState.update { it.copy(periodEnd = value, error = null) }
    fun updateCategory(value: String) = mutableState.update { it.copy(category = value, error = null) }
    fun updateTag(value: String) = mutableState.update { it.copy(tag = value, error = null) }
    fun updateTagMode(value: String) = mutableState.update { it.copy(tagMode = value, error = null) }
    fun updateTotalsMode(value: String) = mutableState.update { it.copy(totalsMode = value, error = null) }
    fun updateGrouping(value: Boolean) = mutableState.update { it.copy(groupByCategory = value, error = null) }
    fun updateBreakdownMode(value: String) = mutableState.update { it.copy(breakdownMode = value, error = null) }
    fun updatePiePeriod(value: String) = mutableState.update { it.copy(piePeriod = value, error = null) }
    fun updateDailyMonth(value: String) = mutableState.update { it.copy(dailyMonth = value, error = null) }
    fun updateMonthlyYear(value: String) = mutableState.update { it.copy(monthlyYear = value, error = null) }

    /**
     * Reload after another device's changes arrived: a period still being typed
     * is left alone; the next complete one regenerates.
     */
    fun reloadAfterSync() {
        val current = mutableState.value
        if (DateValidation.validateGuiNotFuture(current.periodStart) != null) return
        if (DateValidation.validateGuiNotFuture(current.periodEnd) != null) return
        generate()
    }

    fun generate() {
        firstLoadStarted = true
        // Cancelling the previous load means it will not clear `loading`; every early
        // return below must do that itself.
        loads.cancel()
        val current = mutableState.value
        val startError = DateValidation.validateGuiNotFuture(current.periodStart)
        val endError = DateValidation.validateGuiNotFuture(current.periodEnd)
        if (startError != null || endError != null) {
            mutableState.value = current.copy(loading = false, error = startError ?: endError)
            return
        }
        val start = DateValidation.formatGuiDateToYmd(current.periodStart)
        val end = DateValidation.formatGuiDateToYmd(current.periodEnd)
        if (start == null || end == null) {
            mutableState.value = current.copy(loading = false, error = "Period dates must use the selected regional date format")
            return
        }
        if (DateValidation.parseYmd(start)!! > DateValidation.parseYmd(end)!!) {
            mutableState.value = current.copy(loading = false, error = "Start date must not be after end date")
            return
        }
        mutableState.value = current.copy(loading = true, error = null)
        loads.launch(
            onFailure = { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: "Failed to generate Analytics",
                )
            },
        ) { isCurrent ->
            val filters = AnalyticsFilters(
                periodStart = start,
                periodEnd = end,
                category = current.category,
                tag = current.tag,
                tagMode = current.tagMode,
                totalsMode = current.totalsMode,
                groupByCategory = current.groupByCategory,
                breakdownMode = current.breakdownMode,
                piePeriod = current.piePeriod,
                dailyMonth = current.dailyMonth,
                monthlyYear = current.monthlyYear,
            )
            val snapshot = engine.generateAnalyticsSnapshot(filters)
            val payload = AnalyticsRefreshPayload(
                snapshot,
                snapshot.suggestedCategories,
                snapshot.suggestedTags,
                snapshot.infographicMonths,
                snapshot.infographicYears,
            )
            if (!isCurrent()) return@launch
            mutableState.value = mutableState.value.copy(
                loading = false,
                snapshot = payload.snapshot,
                categories = payload.categories,
                tags = payload.tags,
                infographicMonths = payload.months,
                infographicYears = payload.years,
                error = null,
            )
        }
    }
}
