package app.ledgera.analytics

import app.ledgera.bridge.AnalyticsEngine
import app.ledgera.model.AnalyticsFilters
import app.ledgera.model.AnalyticsSnapshot
import app.ledgera.validation.DateValidation
import app.ledgera.validation.LedgerDate
import app.ledgera.validation.currentLedgerDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation

class AnalyticsViewModelTest {
    @Test
    fun invalidDateDuringLoadStopsTheSpinner() {
        val engine = object : AnalyticsEngine {
            override suspend fun generateAnalyticsSnapshot(filters: AnalyticsFilters): AnalyticsSnapshot =
                awaitCancellation()
        }
        val viewModel = AnalyticsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.generate()
        assertEquals(true, viewModel.state.value.loading)

        viewModel.updatePeriodStart("99.99")
        viewModel.generate()

        assertEquals(false, viewModel.state.value.loading)
        assertEquals(true, viewModel.state.value.error != null)
    }

    @Test
    fun theDefaultPeriodGoesOnToANewDay() {
        val asked = mutableListOf<AnalyticsFilters>()
        val engine = object : AnalyticsEngine {
            override suspend fun generateAnalyticsSnapshot(filters: AnalyticsFilters): AnalyticsSnapshot {
                asked += filters
                awaitCancellation()
            }
        }
        // The state starts with the day of this computer.
        val start = currentLedgerDate()
        var day = start
        val viewModel = AnalyticsViewModel(engine, CoroutineScope(Dispatchers.Unconfined), today = { day })
        day = LedgerDate(start.year + 1, 1, 2)
        viewModel.reloadQuietly(reportFailure = false)
        val next = viewModel.state.value
        assertEquals(DateValidation.formatDmy(LedgerDate(day.year, 1, 1)), next.periodStart)
        assertEquals(DateValidation.formatDmy(day), next.periodEnd)
        assertEquals("${day.year}-01" to "${day.year}", next.dailyMonth to next.monthlyYear)

        viewModel.updatePeriodStart("01.02.2026")
        viewModel.updatePeriodEnd("28.02.2026")
        day = LedgerDate(start.year + 1, 1, 3)
        viewModel.reloadQuietly(reportFailure = false)
        assertEquals("2026-02-01" to "2026-02-28", asked.last().let { it.periodStart to it.periodEnd })
    }
}
