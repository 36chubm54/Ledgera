package app.ledgera.dashboard

import app.ledgera.model.money
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** Values typed for several assets outlive a sync that changes some of them. */
class AssetRefreshDialogTest {
    private val engine = FakeDashboardEngine(assets = listOf(asset(1), asset(2)))
    private val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined)).also { it.refresh() }
    private var closed = 0

    @Test
    fun aSyncKeepsWhatWasTypedAndUpdatesTheRest() = inFormScene({ AssetRefreshDialog(viewModel) { closed++ } }) {
        // The date, then value and note of each asset.
        type("777", field = 1)
        engine.replaceAsset(asset(1).copy(currentValue = money("20.00")))
        engine.replaceAsset(asset(2).copy(currentValue = money("30.00")))
        viewModel.reloadQuietly(reportFailure = true)
        settle()
        assertEquals("777", fields()[1])
        assertEquals("30.00", fields()[3])
        clickBeside()
        assertEquals(0, closed)
    }

    @Test
    fun anUntouchedFormClosesAlsoAfterASync() = inFormScene({ AssetRefreshDialog(viewModel) { closed++ } }) {
        engine.replaceAsset(asset(1).copy(currentValue = money("20.00")))
        viewModel.reloadQuietly(reportFailure = true)
        settle()
        clickBeside()
        assertEquals(1, closed)
    }
}
