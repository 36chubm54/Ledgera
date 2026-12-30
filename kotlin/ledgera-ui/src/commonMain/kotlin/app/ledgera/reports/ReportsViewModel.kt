package app.ledgera.reports

import app.ledgera.ui.SaveTarget
import app.ledgera.bridge.ReportsEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.model.ReportFilters
import app.ledgera.model.ReportPdfPalette
import app.ledgera.model.ReportResult
import app.ledgera.model.WalletOption
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.validation.DateValidation
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

data class ReportsUiState(
    val loading: Boolean = false,
    val wallets: List<WalletOption> = emptyList(),
    val categories: List<String> = emptyList(),
    val tags: List<String> = emptyList(),
    val tagColors: Map<String, String> = emptyMap(),
    val periodStart: String = "",
    val periodEnd: String = "",
    val walletId: Long? = null,
    val category: String = "",
    val tag: String = "",
    val tagMode: String = "or",
    val totalsMode: String = "fixed",
    val groupByCategory: Boolean = false,
    val result: ReportResult? = null,
    /** What the export button saves without asking: the format chosen last. */
    val exportFormat: String = "csv",
    /** The ledger changed since, and the same report would come out different now. */
    val resultOutdated: Boolean = false,
    val periodStartError: String? = null,
    val periodEndError: String? = null,
    val error: String? = null,
    val notice: String? = null,
)

class ReportsViewModel(
    private val engine: ReportsEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
) : LedgerScreen {
    private val mutableState = MutableStateFlow(ReportsUiState(loading = true))
    val state: StateFlow<ReportsUiState> = mutableState.asStateFlow()

    private val loads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = loads

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        val current = mutableState.value
        mutableState.value = current.copy(periodStart = current.periodStart.reformat(), periodEnd = current.periodEnd.reformat())
    }

    init { refresh() }

    fun clearFeedback() { mutableState.value = mutableState.value.copy(error = null, notice = null) }
    fun updatePeriodStart(value: String) { mutableState.value = mutableState.value.copy(periodStart = value, periodStartError = null, periodEndError = null, error = null) }
    fun updatePeriodEnd(value: String) { mutableState.value = mutableState.value.copy(periodEnd = value, periodEndError = null, error = null) }
    fun updateWallet(value: Long?) { mutableState.value = mutableState.value.copy(walletId = value) }
    fun updateCategory(value: String) { mutableState.value = mutableState.value.copy(category = value) }
    fun updateTag(value: String) { mutableState.value = mutableState.value.copy(tag = value) }
    fun updateTagMode(value: String) { mutableState.value = mutableState.value.copy(tagMode = value) }
    fun updateTotalsMode(value: String) { mutableState.value = mutableState.value.copy(totalsMode = value) }
    fun updateGrouping(value: Boolean) { mutableState.value = mutableState.value.copy(groupByCategory = value) }

    /** The filters of the report on screen; the form may have moved on since. */
    private var generatedFilters: ReportFilters? = null

    override fun refresh() = load()

    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        load(quiet = true, reportFailure = reportFailure)
        return true
    }

    /**
     * Rereads the lists of the form. The generated report stays on screen as it is, and is only
     * marked when it would come out different now: an export computes it again.
     */
    private fun load(quiet: Boolean = false, reportFailure: Boolean = true) {
        loads.launch(quiet = quiet, reportFailure = reportFailure, onFailure = { error ->
            mutableState.value = mutableState.value.copy(
                loading = loads.loadingAfter(mutableState.value.loading),
                error = error.message ?: "Failed to load Reports",
            )
        }) { isCurrent ->
            val wallets = engine.reportWallets()
            val categories = runCatching { engine.reportCategories() }.getOrDefault(emptyList())
            val tags = runCatching { engine.reportTags() }.getOrDefault(emptyList())
            val tagColors = runCatching { engine.reportTagColors() }.getOrDefault(emptyMap())
            val shown = mutableState.value.result
            val now = generatedFilters?.takeIf { shown != null }
                ?.let { filters -> runCatching { engine.generateReport(filters) }.getOrNull() }
            if (!isCurrent()) return@launch
            val current = mutableState.value
            mutableState.value = current.copy(
                loading = loads.loadingAfter(current.loading),
                error = loads.errorAfter(current.error),
                wallets = wallets,
                categories = categories,
                tags = tags,
                tagColors = tagColors,
                resultOutdated = if (now != null && current.result === shown) now != shown else current.resultOutdated,
            )
        }
    }

    /** Builds the report on screen again, for the same filters. */
    fun regenerate() {
        generatedFilters?.let(::generate)
    }

    fun generate() {
        val current = mutableState.value
        val start = current.periodStart.trim()
        val end = current.periodEnd.trim()
        val startDateError = if (start.isBlank()) null else DateValidation.validateDmyNotFuture(start)
        val endDateError = if (end.isBlank()) null else DateValidation.validateDmyNotFuture(end)
        if (startDateError != null) return setPeriodError(start = startDateError)
        if (endDateError != null) return setPeriodError(end = endDateError)
        val startYmd = if (start.isBlank()) null else DateValidation.parseDmyStrict(start)?.let(DateValidation::formatYmd)
        val endYmd = if (end.isBlank()) null else DateValidation.parseDmyStrict(end)?.let(DateValidation::formatYmd)
        if (start.isNotBlank() && startYmd == null) return setPeriodError(start = "Period dates must use the selected regional date format")
        if (end.isNotBlank() && endYmd == null) return setPeriodError(end = "Period dates must use the selected regional date format")
        if (startYmd == null && endYmd != null) return setPeriodError(start = "Start date is required when an end date is set")
        generate(ReportFilters(current.walletId, startYmd, endYmd, current.category, current.tag, current.tagMode, current.totalsMode, current.groupByCategory))
    }

    private fun generate(filters: ReportFilters) {
        mutableState.value = mutableState.value.copy(loading = true, periodStartError = null, periodEndError = null, error = null, notice = null)
        scope.launch {
            runCatching {
                engine.generateReport(filters)
            }.onSuccess { result ->
                generatedFilters = filters
                mutableState.value = mutableState.value.copy(loading = false, result = result, resultOutdated = false, error = null, notice = "Report generated")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(loading = false, error = error.message ?: "Failed to generate report", notice = null)
            }
        }
    }

    /** [pdfPalette] colors the PDF statement; the default keeps the engine's own palette. */
    fun export(
        format: String,
        fileActions: ReportsFileActions,
        language: String = "en",
        region: String = "KZ",
        pdfPalette: ReportPdfPalette? = null,
    ) {
        val current = mutableState.value
        val report = current.result ?: return fail("Generate a report before exporting")
        mutableState.value = current.copy(exportFormat = format)
        fileActions.saveReportPath(format) { target ->
            export(format, report.filters.copy(language = language, region = region), target, pdfPalette)
        }
    }

    private fun export(format: String, filters: ReportFilters, target: SaveTarget, pdfPalette: ReportPdfPalette?) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        scope.launch {
            runCatching {
                target.write { path ->
                    when (format.lowercase()) {
                        "csv" -> engine.exportReportCsv(filters, path)
                        "xlsx" -> engine.exportReportXlsx(filters, path)
                        "pdf" -> engine.exportReportPdf(filters, path, pdfPalette)
                        else -> error("Unsupported report format")
                    }
                }
            }.onSuccess { result ->
                mutableState.value = mutableState.value.copy(loading = false, notice = "Report exported: ${result.exportedRows}", error = null)
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(loading = false, error = error.message ?: "Failed to export report", notice = null)
            }
        }
    }

    private fun setPeriodError(start: String? = null, end: String? = null) {
        mutableState.value = mutableState.value.copy(loading = false, periodStartError = start, periodEndError = end, error = null, notice = null)
    }

    private fun fail(message: String) { mutableState.value = mutableState.value.copy(loading = false, error = message, notice = null) }
}
