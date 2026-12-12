package app.ledgera.dashboard

import app.ledgera.bridge.DashboardEngine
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
}

private class FakeDashboardEngine : DashboardEngine {
    var createdAssetValue: String? = null
    var updatedAssetValue: String? = null
    var snapshotValue: String? = null
    var bulkSnapshotValues: List<String> = emptyList()
    var createdGoalTarget: String? = null

    override suspend fun dashboardSnapshot(): DashboardSnapshot = DashboardSnapshot(
        baseCurrency = "KZT",
        netWorth = "0.00",
        totalAssets = "0.00",
        activeAssetCount = 0,
        totalAssetCount = 0,
        completedGoalCount = 0,
        totalGoalCount = 0,
        capital = emptyList(),
        assetBreakdown = emptyList(),
        assets = emptyList(),
        goals = emptyList(),
    )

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
        targetAmount = targetAmount.also { createdGoalTarget = it },
        targetAmountMinor = 10025,
        currency = currency,
        targetDate = targetDate,
        isCompleted = false,
        createdAt = "2026-01-01",
        note = note,
        currentAmount = "0.00",
        currentAmountMinor = 0,
    )

    private fun asset() = DashboardAsset(
        id = 1,
        name = "Savings",
        category = "bank",
        currency = "KZT",
        isActive = true,
        createdAt = "2026-01-01",
        note = "",
        currentValue = "0.00",
        currentValueMinor = 0,
        currentSnapshotDate = null,
    )
}
