package app.ledgera.dashboard

import app.ledgera.model.money
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

/** A currency that came with a sync and has no rate here is named beside the totals. */
class MissingRateTest {
    @Test
    fun theOverviewNamesTheCurrency() {
        val snapshot = runBlocking { FakeDashboardEngine().dashboardSnapshot() }
        inFormScene({ SummaryCard(snapshot) }) { assertFalse(shows("No rate on this device")) }
        inFormScene({ SummaryCard(snapshot.copy(missingRates = listOf("EUR", "USD"))) }) {
            assertTrue(shows("No rate on this device: EUR, USD."))
        }
    }
}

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

    @Test
    fun onlyTheTypedAssetsAreSaved() = inFormScene({ AssetRefreshDialog(viewModel) { closed++ } }) {
        type("777", field = 3)
        click("Save snapshots")
        assertEquals(1, closed)
        assertEquals(listOf(2L), engine.bulkSnapshotAssets)
        assertEquals(listOf("777"), engine.bulkSnapshotValues)
    }

    @Test
    fun anEditedAssetTakesNoOldValueOverASyncedOne() {
        val opened = opened()
        inFormScene({ AssetDialog(opened, viewModel) { closed++ } }) {
            type("Broker")
            engine.replaceAsset(opened.copy(currentValue = money("20.00"), currentSnapshotDate = "2026-02-03", note = "there"))
            viewModel.reloadQuietly(reportFailure = true)
            settle()
            assertFalse(shows(CHANGED))
            assertEquals("20.00", fields()[2])
            click("Save")
            assertEquals(listOf("Broker", "bank", "KZT", "20.00", "2026-02-03", "there"), engine.updatedAsset)
        }
    }

    @Test
    fun aTypedValueOfAnEditedAssetIsKept() {
        val opened = opened()
        inFormScene({ AssetDialog(opened, viewModel) { closed++ } }) {
            type("15", field = 2)
            engine.replaceAsset(opened.copy(name = "Renamed", currentValue = money("20.00"), currentSnapshotDate = "2026-02-03"))
            viewModel.reloadQuietly(reportFailure = true)
            settle()
            assertTrue(shows(CHANGED), "the other device set a value too")
            click("Save")
            assertEquals(listOf("Renamed", "bank", "KZT", "15", "2026-02-01", ""), engine.updatedAsset)
        }
    }

    private fun opened() = asset(1).copy(currentValue = money("10.00"), currentSnapshotDate = "2026-02-01").also {
        engine.replaceAsset(it)
        viewModel.refresh()
    }

    private companion object {
        const val CHANGED = "This entry was changed on another device"
    }
}
