package app.ledgera.analytics

import app.ledgera.bridge.AnalyticsEngine
import app.ledgera.model.AnalyticsFilters
import app.ledgera.model.AnalyticsSnapshot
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
}
