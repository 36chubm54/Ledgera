package app.ledgera.distribution

import app.ledgera.model.DistributionColumn
import app.ledgera.model.DistributionFrozenRow
import app.ledgera.model.DistributionItem
import app.ledgera.model.DistributionSubitem
import app.ledgera.model.money
import kotlin.test.Test
import kotlin.test.assertEquals

class FrozenColumnsTest {
    private val zero = money("0.00", "KZT")

    private fun item(id: Long, name: String, vararg subitems: Pair<Long, String>) = DistributionItem(
        id, name, "", 0, 50.0, 5_000, true, zero,
        subitems.map { (subId, subName) -> DistributionSubitem(subId, id, subName, 0, 100.0, 10_000, true, zero) },
    )

    @Test
    fun aMonthFixedOnAnotherDeviceKeepsItsAmountsUnderTheirNames() {
        val row = DistributionFrozenRow(
            "2026-10",
            listOf(
                DistributionColumn("net_income", "Net income", "1000.00"),
                DistributionColumn("item_2", "Savings", "200.00"),
                DistributionColumn("sub_7", "  Fund", "200.00"),
                DistributionColumn("item_3", "Living", "700.00"),
                DistributionColumn("item_4", "Gone", "100.00"),
            ),
            isNegative = false,
            autoFixed = true,
        )
        assertEquals(
            listOf("net_income", "item_1", "sub_5", "item_2", "fixed-item:Gone"),
            row.columnsFor(listOf(item(1, "Savings", 5L to "Fund"), item(2, "Living"))).map { it.key },
        )
    }
}
