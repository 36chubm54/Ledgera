package app.ledgera.operations

import app.ledgera.model.OperationFilter
import kotlin.test.Test
import kotlin.test.assertEquals

class OperationConditionsTest {
    private val full = OperationFilter(
        startDate = "01.12.2026",
        endDate = "31.12.2026",
        walletId = 2,
        recordType = "expense",
        category = "Food",
        tag = "home",
        tagAnyCase = true,
        withoutTransfers = true,
        withoutTransferCategory = true,
        withoutMandatory = true,
        templateDecisionId = 7,
    )

    @Test
    fun everyFieldOfTheFilterIsACondition() {
        assertEquals(OperationCondition.entries, full.conditions())
        assertEquals(emptyList(), OperationFilter().conditions())
    }

    @Test
    fun removingAConditionKeepsTheOthers() {
        OperationCondition.entries.forEach { condition ->
            assertEquals(OperationCondition.entries - condition, full.without(condition).conditions())
        }
        assertEquals(OperationFilter(), OperationCondition.entries.fold(full) { filter, it -> filter.without(it) })
    }

    @Test
    fun aHalfTypedDateIsNotACondition() {
        assertEquals(emptyList(), OperationFilter(startDate = "01.1").conditions())
        assertEquals(listOf(OperationCondition.Period), OperationFilter(endDate = "31.12.2026").conditions())
    }
}
