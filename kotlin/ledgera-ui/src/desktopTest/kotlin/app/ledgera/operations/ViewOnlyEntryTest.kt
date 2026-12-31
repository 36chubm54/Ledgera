package app.ledgera.operations

import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.model.OperationDraft
import app.ledgera.model.TransferDraft
import kotlin.test.Test
import kotlin.test.assertEquals

class ViewOnlyEntryTest {
    private val localization = AppLocalization(AppLanguage.ENGLISH, "KZ")

    @Test
    fun onlyWhatAnEntryHasIsShown() {
        val draft = OperationDraft(type = "expense", date = "31.12.2026", amountOriginal = "175", currency = "KZT", category = "Mandatory")
        assertEquals(
            listOf("Type" to "Expense", "Date" to "31.12.2026", "Amount" to "175 KZT", "Category" to "Mandatory"),
            operationFacts(draft, emptyList(), localization).map { it.label to it.value },
        )
        assertEquals(
            listOf("Date", "Amount", "Note"),
            transferFacts(TransferDraft(1, date = "31.12.2026", amount = "5", note = "rent"), emptyList(), localization).map { it.label },
        )
    }

    @Test
    fun theMarkOfACommissionIsNotShown() {
        val draft = OperationDraft(date = "31.12.2026", amountOriginal = "1", category = "Commission", note = "[transfer:1]")
        assertEquals(listOf("Type", "Date", "Amount", "Category"), operationFacts(draft, emptyList(), localization).map { it.label })
    }
}
