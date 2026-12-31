package app.ledgera.operations

import app.ledgera.model.OperationRecord
import app.ledgera.model.WalletOption
import app.ledgera.model.money
import kotlin.test.Test
import kotlin.test.assertEquals

class OperationJournalTest {
    @Test
    fun transferLinkedMirrorRowsRenderAsSingleJournalItemWithDirection() {
        val rows = listOf(
            operationRecord(id = 10, type = "income", walletId = 2, transferId = 7),
            operationRecord(id = 9, type = "expense", walletId = 1, transferId = 7),
        )

        val items = operationJournalItems(
            rows,
            wallets = listOf(
                WalletOption(1, "Main wallet", "KZT"),
                WalletOption(2, "USD wallet", "USD"),
            ),
            selectedRecordId = null,
        )

        assertEquals(1, items.size)
        assertEquals("transfer:7", items.single().key)
        assertEquals("Transfer · transfer #7", items.single().title)
        assertEquals("2026-01-01", items.single().metaDate)
        assertEquals("transfer", items.single().metaType)
        assertEquals("Main wallet → USD wallet", items.single().metaWallet)
        assertEquals(7, items.single().transferId)
        assertEquals(null, items.single().selectableRecordId)
    }

    @Test
    fun interleavedTransferLegsGroupByTransferInFirstSeenOrder() {
        val rows = listOf(
            operationRecord(id = 20, type = "expense", walletId = 1, transferId = 7),
            operationRecord(id = 19, category = "Food"),
            operationRecord(id = 18, type = "expense", walletId = 1, transferId = 8),
            operationRecord(id = 17, type = "income", walletId = 2, transferId = 7),
            operationRecord(id = 16, type = "income", walletId = 2, transferId = 8),
            operationRecord(id = 15, category = "Commission", note = "[transfer:8]"),
        )

        val items = operationJournalItems(
            rows,
            wallets = listOf(WalletOption(1, "Main wallet", "KZT"), WalletOption(2, "USD wallet", "USD")),
            selectedRecordId = null,
        )

        assertEquals(listOf("transfer:7", "record:19", "transfer:8", "record:15"), items.map { it.key })
        assertEquals("Main wallet → USD wallet", items[0].metaWallet)
        assertEquals("Main wallet → USD wallet", items[2].metaWallet)
        assertEquals(2L, items[0].targetWallet?.id)
        assertEquals(true, items[1].bulkSelectable)
        assertEquals(false, items[3].bulkSelectable)
        assertEquals("", items[3].note, "the mark is for the engine")
        assertEquals("[transfer:8] and more", shownNote("[transfer:8] and more"))
    }

    @Test
    fun standaloneRowsRemainIndividualEditableJournalItems() {
        val rows = listOf(operationRecord(id = 3, category = "Food"))

        val items = operationJournalItems(rows, selectedRecordId = 3)

        assertEquals(1, items.size)
        assertEquals("record:3", items.single().key)
        assertEquals("Food", items.single().title)
        assertEquals(3, items.single().selectableRecordId)
        assertEquals(null, items.single().transferId)
    }

    @Test
    fun debtLinkedRowsRemainVisibleAndBulkSelectable() {
        val rows = listOf(operationRecord(id = 4, category = "Debt", relatedDebtId = 9))

        val items = operationJournalItems(rows, selectedRecordId = null)

        assertEquals(1, items.size)
        assertEquals("record:4", items.single().key)
        assertEquals("Debt-linked", items.single().linkedLabel)
        assertEquals(4, items.single().selectableRecordId)
        assertEquals(true, items.single().bulkSelectable)
    }

    @Test
    fun aRowNamesWhereItsLinkLeads() {
        val rows = listOf(
            operationRecord(id = 1, relatedDebtId = 9).copy(debtKey = "debt"),
            operationRecord(id = 2).copy(templateKey = "template"),
            operationRecord(id = 3),
        )
        val links = buildOperationJournal(rows).map { Triple(it.linkedLabel, it.debtKey, it.templateKey) }
        assertEquals(
            listOf(
                Triple("Debt-linked", "debt", null),
                Triple("From a template", null, "template"),
                Triple(null, null, null),
            ),
            links,
        )
    }

    @Test
    fun standaloneRowsKeepTagColorAssignmentsForJournalRendering() {
        val rows = listOf(operationRecord(id = 5, tags = listOf("food", "new")))

        val items = operationJournalItems(
            rows,
            selectedRecordId = null,
            tagColors = mapOf("food" to "#fc5c66"),
        )

        assertEquals("#fc5c66", items.single().tagColors["food"])
        assertEquals(null, items.single().tagColors["new"])
    }

    @Test
    fun journalAmountsUseTypeSpecificSignsAndNeutralTransferMarker() {
        val income = operationJournalItems(
            listOf(operationRecord(id = 6, type = "income")),
            selectedRecordId = null,
        ).single()
        val expense = operationJournalItems(
            listOf(operationRecord(id = 7, type = "expense", amount = "-10.00")),
            selectedRecordId = null,
        ).single()
        val transfer = operationJournalItems(
            listOf(
                operationRecord(id = 8, type = "expense", transferId = 11),
                operationRecord(id = 9, type = "income", transferId = 11),
            ),
            selectedRecordId = null,
        ).single()

        assertEquals("+10.00 KZT", journalAmountText(income))
        assertEquals("-10.00 KZT", journalAmountText(expense))
        assertEquals("↔ 10.00 KZT", journalAmountText(transfer))
    }
}

private fun operationRecord(
    id: Long,
    type: String = "expense",
    walletId: Long = 1,
    category: String = "Transfer",
    transferId: Long? = null,
    relatedDebtId: Long? = null,
    tags: List<String> = emptyList(),
    amount: String = "10.00",
    note: String = "",
) = OperationRecord(
    id = id,
    type = type,
    date = "2026-01-01",
    walletId = walletId,
    transferId = transferId,
    relatedDebtId = relatedDebtId,
    amountOriginal = money(amount),
    currency = "KZT",
    rateAtOperation = "1.000000",
    amountBase = money("10.00"),
    category = category,
    note = note,
    tags = tags,
)
