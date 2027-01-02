package app.ledgera.distribution

import app.ledgera.bridge.DistributionEngine
import app.ledgera.model.money
import app.ledgera.model.DistributionItem
import app.ledgera.model.DistributionSubitem
import app.ledgera.validation.LedgerDate
import app.ledgera.validation.currentLedgerDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class DistributionViewModelTest {
    @Test
    fun theDefaultPeriodGoesOnToANewMonth() {
        val start = currentLedgerDate()
        var day = start
        val viewModel = DistributionViewModel(FakeDistributionEngine(), CoroutineScope(Dispatchers.Unconfined), today = { day })
        day = LedgerDate(start.year + 1, 2, 1)
        viewModel.reloadQuietly(reportFailure = false)
        assertEquals("${day.year}-01" to "${day.year}-02", viewModel.state.value.let { it.startMonth to it.endMonth })

        viewModel.updateEndMonth("${day.year}-01")
        day = LedgerDate(start.year + 1, 3, 1)
        viewModel.reloadQuietly(reportFailure = false)
        assertEquals("${day.year}-01", viewModel.state.value.endMonth)
    }

    @Test
    fun closedMonthsAreAutoFrozenOnlyOncePerViewModelLifetime() {
        val engine = FakeDistributionEngine()
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        assertEquals(1, engine.freezeCalls)

        viewModel.refresh()

        assertEquals(1, engine.freezeCalls)
        viewModel.close()
    }

    @Test
    fun closedMonthKeepsThreeDayReserveBeforeAutoFreezeByDefault() {
        assertEquals(3, DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS)
        assertEquals("2026-05", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 6, 1)))
        assertEquals("2026-05", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 6, 3)))
        assertEquals("2026-05", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 5, 31)))
        assertEquals("2026-06", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 6, 4)))
    }

    @Test
    fun autoFreezeReserveCrossesYearAndLeapFebruary() {
        assertEquals("2025-12", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 1, 3)))
        assertEquals("2026-01", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 1, 4)))
        assertEquals("2024-02", distributionAutoFreezeCutoffMonth(LedgerDate(2024, 3, 3)))
        assertEquals("2024-03", distributionAutoFreezeCutoffMonth(LedgerDate(2024, 3, 4)))
        assertEquals("2026-03", distributionAutoFreezeCutoffMonth(LedgerDate(2026, 3, 1), graceDays = 0))
    }

    @Test
    fun viewModelFreezesWithReserveAppliedToToday() {
        val engine = FakeDistributionEngine()
        val viewModel = DistributionViewModel(
            engine,
            CoroutineScope(Dispatchers.Unconfined),
            today = { LedgerDate(2026, 12, 2) },
        )

        assertEquals(listOf("2026-11"), engine.freezeCutoffs)
        viewModel.close()
    }

    @Test
    fun changingReserveRerunsAutoFreezeWithClampedValue() {
        val engine = FakeDistributionEngine()
        val viewModel = DistributionViewModel(
            engine,
            CoroutineScope(Dispatchers.Unconfined),
            today = { LedgerDate(2026, 12, 2) },
        )

        viewModel.updateAutoFreezeGraceDays(3)
        assertEquals(listOf("2026-11"), engine.freezeCutoffs)

        viewModel.updateAutoFreezeGraceDays(0)
        assertEquals(listOf("2026-11", "2026-12"), engine.freezeCutoffs)

        viewModel.updateAutoFreezeGraceDays(100)
        assertEquals(listOf("2026-11", "2026-12", "2026-11"), engine.freezeCutoffs)
        viewModel.close()
    }

    @Test
    fun reserveIsLimitedToZeroThroughSevenDays() {
        assertEquals(7, MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS)
        assertEquals(0, coerceDistributionAutoFreezeGraceDays(-1))
        assertEquals(5, coerceDistributionAutoFreezeGraceDays(5))
        assertEquals(7, coerceDistributionAutoFreezeGraceDays(30))
    }

    @Test
    fun navigationUsesVisibleSortedOrderAndBoundaries() {
        val engine = FakeDistributionEngine(
            listOf(
                item(1, "B"),
                item(2, "A"),
                item(3, "A"),
            ),
        )
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        assertEquals(listOf(1L to "B", 2L to "A", 3L to "A"), viewModel.state.value.items.map { it.id to it.groupName })

        assertTrue(viewModel.selectNext())
        assertEquals(2, viewModel.state.value.selectedItemId)
        assertEquals(null, viewModel.state.value.selectedSubitemId)

        assertTrue(viewModel.selectNext())
        assertEquals(3, viewModel.state.value.selectedItemId)

        assertTrue(viewModel.selectNext())
        assertEquals(1, viewModel.state.value.selectedItemId)

        assertTrue(viewModel.selectNext())
        assertEquals(1, viewModel.state.value.selectedItemId)

        assertTrue(viewModel.selectPrevious())
        assertEquals(3, viewModel.state.value.selectedItemId)

        viewModel.selectItem(999)
        assertTrue(viewModel.selectPrevious())
        assertEquals(1, viewModel.state.value.selectedItemId)
        assertTrue(viewModel.selectNext())
        assertEquals(1, viewModel.state.value.selectedItemId)
        viewModel.close()
    }

    @Test
    fun navigationSkipsCollapsedGroupsAndExpandedSubitems() {
        val engine = FakeDistributionEngine(
            listOf(
                item(1, "A", listOf(subitem(10, 1), subitem(11, 1))),
                item(2, "B"),
            ),
        )
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.toggleExpanded("item-1")
        viewModel.toggleGroup("A")

        assertTrue(viewModel.selectNext())
        assertEquals(2, viewModel.state.value.selectedItemId)
        assertNull(viewModel.state.value.selectedSubitemId)

        viewModel.toggleGroup("A")
        viewModel.selectItem(1)
        assertTrue(viewModel.selectNext())
        assertEquals(1, viewModel.state.value.selectedItemId)
        assertEquals(10, viewModel.state.value.selectedSubitemId)
        viewModel.close()
    }

    @Test
    fun collapsingAnItemKeepsParentSelectedAndHidesSelectedSubitem() {
        val engine = FakeDistributionEngine(
            listOf(item(1, "A", listOf(subitem(10, 1)))),
        )
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.toggleExpanded("item-1")
        viewModel.selectSubitem(1, 10)
        viewModel.toggleExpanded("item-1")

        assertEquals(1, viewModel.state.value.selectedItemId)
        assertNull(viewModel.state.value.selectedSubitemId)
        viewModel.close()
    }

    @Test
    fun collapsingTheSelectedGroupClearsSelection() {
        val engine = FakeDistributionEngine(listOf(item(1, "A")))
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.selectItem(1)
        viewModel.toggleGroup("A")

        assertNull(viewModel.state.value.selectedItemId)
        assertNull(viewModel.state.value.selectedSubitemId)
        viewModel.close()
    }

    @Test
    fun refreshDropsStaleSelectionAndExpandedKeys() {
        val engine = FakeDistributionEngine(
            listOf(item(1, "A", listOf(subitem(10, 1)))),
        )
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.toggleExpanded("item-1")
        viewModel.toggleExpanded("item-999")
        viewModel.selectSubitem(1, 10)
        viewModel.refresh()

        assertEquals(setOf("item-1"), viewModel.state.value.expandedIds)
        assertEquals(1, viewModel.state.value.selectedItemId)
        assertEquals(10, viewModel.state.value.selectedSubitemId)

        engine.items = emptyList()
        viewModel.refresh()

        assertTrue(viewModel.state.value.expandedIds.isEmpty())
        assertNull(viewModel.state.value.selectedItemId)
        assertNull(viewModel.state.value.selectedSubitemId)
        viewModel.close()
    }

    @Test
    fun deletingSelectedItemRefreshesAndClearsSelection() {
        val engine = FakeDistributionEngine(listOf(item(1, "A")))
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.selectItem(1)
        viewModel.deleteItem(1)

        assertTrue(viewModel.state.value.items.isEmpty())
        assertNull(viewModel.state.value.selectedItemId)

        viewModel.deleteItem(999)
        assertEquals("Distribution item was not found", viewModel.state.value.error)
        viewModel.close()
    }
}

internal class FakeDistributionEngine(
    var items: List<DistributionItem> = emptyList(),
) : DistributionEngine {
    var freezeCalls = 0
    val freezeCutoffs = mutableListOf<String>()
    /** The ledger refuses to change an item with this. */
    var refusal: String? = null
    val updatedItems = mutableListOf<Pair<String, Double>>()

    override suspend fun updateDistributionItem(itemId: Long, name: String, pct: Double): DistributionItem {
        refusal?.let { throw IllegalStateException(it) }
        updatedItems += name to pct
        return item(itemId, "")
    }

    override suspend fun freezeClosedDistributionMonths(cutoffMonth: String): List<String> {
        freezeCalls += 1
        freezeCutoffs += cutoffMonth
        return emptyList()
    }

    override suspend fun distributionItems(activeOnly: Boolean): List<DistributionItem> = items

    override suspend fun deleteDistributionItem(itemId: Long): Boolean {
        val before = items.size
        items = items.filterNot { it.id == itemId }
        return items.size != before
    }

    override suspend fun deleteDistributionSubitem(subitemId: Long): Boolean {
        var removed = false
        items = items.map { item ->
            val remaining = item.subitems.filterNot { it.id == subitemId }
            if (remaining.size != item.subitems.size) removed = true
            item.copy(subitems = remaining)
        }
        return removed
    }
}

internal fun item(id: Long, group: String, subitems: List<DistributionSubitem> = emptyList()): DistributionItem =
    DistributionItem(
        id = id,
        name = "item-$id",
        groupName = group,
        sortOrder = id,
        pct = 0.0,
        pctMinor = 0,
        isActive = true,
        amountBase = money("0"),
        subitems = subitems,
    )

private fun subitem(id: Long, itemId: Long): DistributionSubitem =
    DistributionSubitem(
        id = id,
        itemId = itemId,
        name = "sub-$id",
        sortOrder = id,
        pct = 0.0,
        pctMinor = 0,
        isActive = true,
        amountBase = money("0"),
    )
