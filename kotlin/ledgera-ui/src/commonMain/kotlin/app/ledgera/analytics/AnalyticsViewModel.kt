package app.ledgera.analytics

import app.ledgera.bridge.AnalyticsEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.model.AnalyticsFilters
import app.ledgera.model.AnalyticsSnapshot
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
    private val today: () -> LedgerDate = ::currentLedgerDate,
) : LedgerScreen {
    /** The day the periods on screen were last compared with. */
    private var day = today()

    // A deferred first load shows the loading state, not an empty report, until it starts.
    private val mutableState = MutableStateFlow(AnalyticsUiState(loading = !loadOnStart))
    private val loads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = loads
    val state: StateFlow<AnalyticsUiState> = mutableState.asStateFlow()

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        val current = mutableState.value
        mutableState.value = current.copy(periodStart = current.periodStart.reformat(), periodEnd = current.periodEnd.reformat())
    }

    init { if (loadOnStart) generate() }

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

    override fun refresh() = generate()

    fun generate() {
        load()
    }

    /** The ledger changed: a period still being typed waits for the next complete one. */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        val current = mutableState.value
        if (DateValidation.validateGuiNotFuture(current.periodStart) != null) return false
        if (DateValidation.validateGuiNotFuture(current.periodEnd) != null) return false
        return load(quiet = true, reportFailure = reportFailure)
    }

    /** The program stays open for days: a period that ended today goes on to the new day. */
    private fun followToday() {
        val before = day
        day = today()
        if (day == before) return
        fun String.followed(text: (LedgerDate) -> String): String = if (this == text(before)) text(day) else this
        mutableState.update {
            val toToday = it.periodEnd == DateValidation.formatDmy(before)
            it.copy(
                periodStart = if (toToday) it.periodStart.followed { date -> DateValidation.formatDmy(date.copy(month = 1, day = 1)) } else it.periodStart,
                periodEnd = it.periodEnd.followed(DateValidation::formatDmy),
                dailyMonth = it.dailyMonth.followed { date -> DateValidation.formatYmd(date).take(7) },
                monthlyYear = it.monthlyYear.followed { date -> DateValidation.formatYmd(date).take(4) },
            )
        }
    }

    /** False when the period on screen cannot be loaded. */
    private fun load(quiet: Boolean = false, reportFailure: Boolean = true): Boolean {
        // Cancelling the previous load means it will not clear `loading`; every early
        // return below must do that itself.
        if (!quiet) loads.cancel()
        followToday()
        val current = mutableState.value
        val startError = DateValidation.validateGuiNotFuture(current.periodStart)
        val endError = DateValidation.validateGuiNotFuture(current.periodEnd)
        if (startError != null || endError != null) {
            if (!quiet) mutableState.value = current.copy(loading = false, error = startError ?: endError)
            return false
        }
        val start = DateValidation.formatGuiDateToYmd(current.periodStart)
        val end = DateValidation.formatGuiDateToYmd(current.periodEnd)
        if (start == null || end == null) {
            if (!quiet) mutableState.value = current.copy(loading = false, error = "Period dates must use the selected regional date format")
            return false
        }
        if (DateValidation.parseYmd(start)!! > DateValidation.parseYmd(end)!!) {
            if (!quiet) mutableState.value = current.copy(loading = false, error = "Start date must not be after end date")
            return false
        }
        if (!quiet) mutableState.value = current.copy(loading = true, error = null)
        loads.launch(
            quiet = quiet,
            reportFailure = reportFailure,
            onFailure = { error ->
                mutableState.value = mutableState.value.copy(
                    loading = loads.loadingAfter(mutableState.value.loading),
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
            val latest = mutableState.value
            mutableState.value = latest.copy(
                loading = loads.loadingAfter(latest.loading),
                snapshot = payload.snapshot,
                categories = payload.categories,
                tags = payload.tags,
                infographicMonths = payload.months,
                infographicYears = payload.years,
                error = loads.errorAfter(latest.error),
            )
        }
        return true
    }
}
