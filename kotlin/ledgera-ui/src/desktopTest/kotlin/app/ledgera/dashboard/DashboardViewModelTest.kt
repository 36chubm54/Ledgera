package app.ledgera.dashboard

import app.ledgera.bridge.DashboardEngine
import app.ledgera.model.money
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.model.DashboardSnapshot
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class DashboardViewModelTest {
    @Test
    fun updateNoticeSurvivesTheReloadThatFollowsIt() {
        val viewModel = DashboardViewModel(FakeDashboardEngine(), CoroutineScope(Dispatchers.Unconfined))

        viewModel.createGoal("Emergency", "100", "KZT", null, "")

        assertEquals("Dashboard updated", viewModel.state.value.notice)
        assertEquals(false, viewModel.state.value.loading)
    }

    @Test
    fun dashboardWritesCanonicalizeLocalizedDecimalAmounts() {
        val engine = FakeDashboardEngine()
        val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.createAsset("Savings", "bank", "KZT", "10,50", "2026-01-01", "")
        viewModel.updateAsset(1, "Savings", "bank", "KZT", "11,50", "2026-01-02", "")
        viewModel.addAssetSnapshot(1, "12,50", "2026-01-03", "")
        viewModel.saveAssetSnapshots(
            listOf(DashboardAssetSnapshotUpdate(1, "13,50", ""), DashboardAssetSnapshotUpdate(2, "", "")),
            "2026-01-04",
        )
        viewModel.createGoal("Emergency", "100,25", "KZT", null, "")

        assertEquals("10.50", engine.createdAssetValue)
        assertEquals("11.50", engine.updatedAssetValue)
        assertEquals("12.50", engine.snapshotValue)
        assertEquals(listOf("13.50"), engine.bulkSnapshotValues)
        assertEquals("100.25", engine.createdGoalTarget)
    }

    @Test
    fun deferredFirstLoadWaitsForEnsureLoadedAndRunsOnce() {
        val engine = FakeDashboardEngine()
        val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined), loadOnStart = false)

        assertEquals(0, engine.snapshotLoads)
        assertEquals(true, viewModel.state.value.loading)

        viewModel.ensureLoaded()
        viewModel.ensureLoaded()

        assertEquals(1, engine.snapshotLoads)
        assertEquals(false, viewModel.state.value.loading)
    }

    @Test
    fun ensureLoadedSkipsWhenARefreshAlreadyRan() {
        val engine = FakeDashboardEngine()
        val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined), loadOnStart = false)

        viewModel.refresh()
        viewModel.ensureLoaded()

        assertEquals(1, engine.snapshotLoads)
    }
}

private class FakeDashboardEngine : DashboardEngine {
    var createdAssetValue: String? = null
    var updatedAssetValue: String? = null
    var snapshotValue: String? = null
    var bulkSnapshotValues: List<String> = emptyList()
    var createdGoalTarget: String? = null
    var snapshotLoads = 0

    override suspend fun dashboardSnapshot(): DashboardSnapshot {
        snapshotLoads++
        return DashboardSnapshot(
            baseCurrency = "KZT",
            netWorth = money("0.00"),
            totalAssets = money("0.00"),
            activeAssetCount = 0,
            totalAssetCount = 0,
            completedGoalCount = 0,
            totalGoalCount = 0,
            capital = emptyList(),
            assetBreakdown = emptyList(),
            assets = emptyList(),
            goals = emptyList(),
        )
    }

    override suspend fun createDashboardAsset(
        name: String,
        category: String,
        currency: String,
        value: String,
        snapshotDate: String,
        note: String,
    ): DashboardAsset {
        createdAssetValue = value
        return asset()
    }

    override suspend fun updateDashboardAsset(
        assetId: Long,
        name: String,
        category: String,
        currency: String,
        value: String,
        snapshotDate: String,
        note: String,
    ): DashboardAsset {
        updatedAssetValue = value
        return asset()
    }

    override suspend fun addDashboardAssetSnapshot(
        assetId: Long,
        value: String,
        snapshotDate: String,
        note: String,
    ): DashboardAsset {
        snapshotValue = value
        return asset()
    }

    override suspend fun addDashboardAssetSnapshots(
        updates: List<DashboardAssetSnapshotUpdate>,
        snapshotDate: String,
    ): List<DashboardAsset> {
        bulkSnapshotValues = updates.map { it.value }
        return emptyList()
    }

    override suspend fun createDashboardGoal(
        title: String,
        targetAmount: String,
        currency: String,
        targetDate: String?,
        note: String,
    ) = app.ledgera.model.DashboardGoal(
        id = 1,
        title = title,
        targetAmount = money(targetAmount.also { createdGoalTarget = it }, currency),
        currency = currency,
        targetDate = targetDate,
        isCompleted = false,
        createdAt = "2026-01-01",
        note = note,
        currentAmount = money("0.00", currency),
    )

    private fun asset() = DashboardAsset(
        id = 1,
        name = "Savings",
        category = "bank",
        currency = "KZT",
        isActive = true,
        createdAt = "2026-01-01",
        note = "",
        currentValue = money("0.00"),
        currentSnapshotDate = null,
    )
}
