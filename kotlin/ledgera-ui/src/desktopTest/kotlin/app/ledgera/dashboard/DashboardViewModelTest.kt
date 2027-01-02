package app.ledgera.dashboard

import app.ledgera.bridge.DashboardEngine
import app.ledgera.model.money
import app.ledgera.model.DashboardAsset
import app.ledgera.model.GoalAmount
import app.ledgera.model.GoalMoney
import app.ledgera.model.GoalRequest
import app.ledgera.model.WalletOption
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.model.DashboardGoal
import app.ledgera.model.DashboardSnapshot
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class DashboardViewModelTest {
    @Test
    fun updateNoticeSurvivesTheReloadThatFollowsIt() {
        val viewModel = DashboardViewModel(FakeDashboardEngine(), CoroutineScope(Dispatchers.Unconfined))

        viewModel.createGoal(GoalRequest("Emergency", "100", "KZT", null))

        assertEquals("Dashboard updated", viewModel.state.value.notice)
        assertEquals(false, viewModel.state.value.loading)

        viewModel.clearNotice()
        assertEquals(null, viewModel.state.value.notice)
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
        viewModel.createGoal(GoalRequest("Emergency", "100,25", "KZT", null))

        assertEquals("10.50", engine.createdAssetValue)
        assertEquals("11.50", engine.updatedAssetValue)
        assertEquals("12.50", engine.snapshotValue)
        assertEquals(listOf("13.50"), engine.bulkSnapshotValues)
        assertEquals("100.25", engine.createdGoalTarget)
    }

    @Test
    fun aNewAssetOrGoalIsHighlightedOnce() {
        val viewModel = DashboardViewModel(FakeDashboardEngine(), CoroutineScope(Dispatchers.Unconfined))
        assertNull(viewModel.state.value.highlight)

        viewModel.createAsset("Savings", "bank", "KZT", "10", "2026-01-01", "")
        val asset = assertNotNull(viewModel.state.value.highlight)
        assertEquals(DashboardRow.Asset(1), asset.key)
        viewModel.highlightShown(asset)
        assertNull(viewModel.state.value.highlight)

        viewModel.createGoal(GoalRequest("Emergency", "100", "KZT", null))
        val goal = assertNotNull(viewModel.state.value.highlight)
        assertEquals(DashboardRow.Goal(1), goal.key)
        viewModel.highlightShown(goal)

        viewModel.updateAsset(1, "Savings", "bank", "KZT", "11", "2026-01-02", "")
        viewModel.refresh()
        assertNull(viewModel.state.value.highlight)
    }

    @Test
    fun aNewAssetOfAnotherCategoryKeepsTheCategoryAndSaysItIsHidden() {
        val viewModel = DashboardViewModel(FakeDashboardEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.selectCategory("crypto")

        viewModel.createAsset("Savings", "bank", "KZT", "10", "2026-01-01", "")

        assertNull(viewModel.state.value.highlight)
        assertEquals("crypto", viewModel.state.value.selectedCategory)
        assertEquals(ASSET_ADDED_HIDDEN_NOTICE, viewModel.state.value.notice)

        viewModel.selectCategory("bank")
        viewModel.createAsset("Deposit", "bank", "KZT", "10", "2026-01-01", "")
        assertEquals(DashboardRow.Asset(2), viewModel.state.value.highlight?.key)
        assertEquals("Dashboard updated", viewModel.state.value.notice)
    }

    @Test
    fun aDeferredFirstLoadShowsLoadingUntilItRan() {
        val engine = FakeDashboardEngine()
        val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined), loadOnStart = false)
        assertEquals(0, engine.snapshotLoads)
        assertEquals(true, viewModel.state.value.loading)

        viewModel.reloadQuietly(reportFailure = true)

        assertEquals(1, engine.snapshotLoads)
        assertEquals(false, viewModel.state.value.loading)
    }
}

internal class FakeDashboardEngine(
    assets: List<DashboardAsset> = emptyList(),
    private val wallets: List<WalletOption> = emptyList(),
) : DashboardEngine {
    private val assets = assets.toMutableList()

    /** As a sync brings it. */
    fun replaceAsset(asset: DashboardAsset) = assets.replaceAll { if (it.id == asset.id) asset else it }

    /** The ledger refuses every change with this. */
    var refusal: String? = null

    private fun refuse() = refusal?.let { throw IllegalStateException(it) }

    private val goals = mutableListOf<DashboardGoal>()
    var createdAssetValue: String? = null
    var updatedAssetValue: String? = null
    var updatedAsset: List<String> = emptyList()
    var snapshotValue: String? = null
    var bulkSnapshotValues: List<String> = emptyList()
    var bulkSnapshotAssets: List<Long> = emptyList()
    var createdGoalTarget: String? = null
    var updatedGoal: GoalRequest? = null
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
            assets = assets.toList(),
            goals = goals.toList(),
            wallets = wallets,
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
        refuse()
        createdAssetValue = value
        return asset(assets.size + 1L, name, category).also { assets += it }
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
        refuse()
        updatedAssetValue = value
        updatedAsset = listOf(name, category, currency, value, snapshotDate, note)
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
        refuse()
        bulkSnapshotValues = updates.map { it.value }
        bulkSnapshotAssets = updates.map { it.assetId }
        return emptyList()
    }

    override suspend fun createDashboardGoal(request: GoalRequest) =
        goal(goals.size + 1L, request).also { goals += it }

    override suspend fun updateDashboardGoal(goalId: Long, request: GoalRequest): DashboardGoal {
        refuse()
        updatedGoal = request
        return goal(goalId, request).also { updated -> goals.replaceAll { if (it.id == goalId) updated else it } }
    }

    override suspend fun dashboardGoalAmount(currency: String, money: GoalMoney?): GoalAmount =
        GoalAmount(money("${money?.walletIds.orEmpty().size + 10 * money?.assetIds.orEmpty().size}.00", currency))

    private fun goal(id: Long, request: GoalRequest) = DashboardGoal(
        id = id,
        title = request.title,
        targetAmount = money(request.targetAmount.also { createdGoalTarget = it }, request.currency),
        currency = request.currency,
        targetDate = request.targetDate,
        isCompleted = false,
        createdAt = "2026-01-01",
        note = request.note,
        currentAmount = money("0.00", request.currency),
        money = request.money,
    )
}

internal fun asset(id: Long = 1, name: String = "Savings", category: String = "bank") = DashboardAsset(
    id = id,
    name = name,
    category = category,
    currency = "KZT",
    isActive = true,
    createdAt = "2026-01-01",
    note = "",
    currentValue = money("0.00"),
    currentSnapshotDate = null,
)
