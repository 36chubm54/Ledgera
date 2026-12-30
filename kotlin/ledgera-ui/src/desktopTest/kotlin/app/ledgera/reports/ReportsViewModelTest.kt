package app.ledgera.reports

import app.ledgera.ui.SaveTarget
import app.ledgera.bridge.ReportsEngine
import app.ledgera.model.Money
import app.ledgera.model.ReportCategoryRow
import app.ledgera.model.ReportDebtRow
import app.ledgera.model.ReportExportResult
import app.ledgera.model.ReportFilters
import app.ledgera.model.ReportPdfPalette
import app.ledgera.model.ReportMonthlyRow
import app.ledgera.model.ReportOperationRow
import app.ledgera.model.ReportResult
import app.ledgera.model.ReportSummary
import app.ledgera.model.ReportTagRow
import app.ledgera.theme.LedgeraThemes
import app.ledgera.theme.reportPdfPalette
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class ReportsViewModelTest {
    @Test
    fun endDateWithoutStartShowsInlineFieldError() {
        val viewModel = ReportsViewModel(FakeReportsEngine(), CoroutineScope(Dispatchers.Unconfined))

        viewModel.updatePeriodEnd("01.01.2026")
        viewModel.generate()

        assertEquals("Start date is required when an end date is set", viewModel.state.value.periodStartError)
        assertNull(viewModel.state.value.periodEndError)
        assertNull(viewModel.state.value.error)
    }

    @Test
    fun exportUsesFiltersFromLastGeneratedReport() {
        val engine = FakeReportsEngine()
        val viewModel = ReportsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.updatePeriodStart("01.01.2026")
        viewModel.updatePeriodEnd("02.01.2026")
        viewModel.generate()
        viewModel.updatePeriodStart("03.01.2026")

        viewModel.export("csv", object : ReportsFileActions {
            override fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit) = onChosen(SaveTarget("report.$extension"))
        })

        assertEquals("2026-01-01", engine.exportedFilters?.periodStart)
        assertEquals("2026-01-02", engine.exportedFilters?.periodEnd)
    }

    @Test
    fun pdfExportPassesTheThemePalette() {
        val engine = FakeReportsEngine()
        val viewModel = ReportsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.generate()
        val palette = LedgeraThemes.Ocean.reportPdfPalette()

        viewModel.export("pdf", object : ReportsFileActions {
            override fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit) = onChosen(SaveTarget("report.$extension"))
        }, pdfPalette = palette)

        assertEquals(palette, engine.exportedPalette)
        assertEquals("pdf", viewModel.state.value.exportFormat, "the button offers the format chosen last")
    }

    @Test
    fun aReportThatWouldComeOutDifferentIsMarkedNotReplaced() {
        val engine = FakeReportsEngine()
        val viewModel = ReportsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.updateCategory("Food")
        viewModel.generate()
        val shown = viewModel.state.value.result

        // Something changed, but not in this report.
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(false, viewModel.state.value.resultOutdated)

        engine.title = "Other numbers"
        viewModel.updateCategory("Rent")
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(true, viewModel.state.value.resultOutdated)
        assertEquals(shown, viewModel.state.value.result)

        // The same report again, not one for the filters typed since.
        viewModel.regenerate()
        assertEquals(false, viewModel.state.value.resultOutdated)
        assertEquals("Other numbers", viewModel.state.value.result?.title)
        assertEquals("Food", viewModel.state.value.result?.filters?.category)
    }
}

private class FakeReportsEngine : ReportsEngine {
    var title = "Transaction statement"
    var exportedFilters: ReportFilters? = null
    var exportedPalette: ReportPdfPalette? = null

    override suspend fun generateReport(filters: ReportFilters): ReportResult = reportResult(filters).copy(title = title)

    override suspend fun exportReportCsv(filters: ReportFilters, path: String): ReportExportResult {
        exportedFilters = filters
        return ReportExportResult(0, path)
    }

    override suspend fun exportReportPdf(filters: ReportFilters, path: String, palette: ReportPdfPalette?): ReportExportResult {
        exportedFilters = filters
        exportedPalette = palette
        return ReportExportResult(0, path)
    }
}

internal fun reportResult(filters: ReportFilters) = ReportResult(
    title = "Transaction statement",
    baseCurrency = "KZT",
    displayCurrency = "KZT",
    filters = filters,
    summary = Money.zero("KZT").let { zero ->
        ReportSummary(
            netWorthFixed = zero,
            netWorthCurrent = zero,
            initialBalance = zero,
            recordsTotalFixed = zero,
            recordsTotalCurrent = zero,
            finalBalanceFixed = zero,
            finalBalanceCurrent = zero,
            fxDifference = zero,
            recordsCount = 0,
            balanceLabel = "Initial balance",
            activeTag = "",
            transferNetFixed = zero,
            transferNetCurrent = zero,
        )
    },
    operations = emptyList<ReportOperationRow>(),
    monthly = emptyList<ReportMonthlyRow>(),
    categories = emptyList<ReportCategoryRow>(),
    tags = emptyList<ReportTagRow>(),
    debts = emptyList<ReportDebtRow>(),
)
