package app.ledgera.operations

import app.ledgera.model.OperationRecord
import app.ledgera.model.WalletOption

/**
 * One journal row. Built off the UI thread with the records it shows (see
 * [buildOperationJournal]); [selected] is only set by [operationJournalItems] — the screen
 * asks [isSelected] instead, so a click never rebuilds the list.
 */
data class OperationJournalItem(
    val key: String,
    val title: String,
    val amount: String,
    val metaDate: String,
    val metaType: String,
    val metaWallet: String,
    val note: String,
    val tags: List<String>,
    val tagColors: Map<String, String> = emptyMap(),
    val selectableRecordId: Long?,
    val transferId: Long?,
    val linkedLabel: String?,
    val selected: Boolean,
    val bulkSelectable: Boolean,
    val amountKind: String = "expense",
    val wallet: WalletOption? = null,
    val targetWallet: WalletOption? = null,
    /** Where [linkedLabel] leads; at most one of the two is set. */
    val debtKey: String? = null,
    val templateKey: String? = null,
)

/** True when the row is the selected record, or is ticked for selective delete. */
fun OperationJournalItem.isSelected(
    selectedRecordId: Long?,
    selectedBulkRecordIds: Set<Long>,
    selectedBulkTransferIds: Set<Long>,
): Boolean = if (transferId != null) {
    transferId in selectedBulkTransferIds
} else {
    selectableRecordId != null &&
        (selectableRecordId == selectedRecordId || selectableRecordId in selectedBulkRecordIds)
}

/**
 * The journal rows for [records], in their order, with the legs of a transfer merged into
 * one row at the place of its first leg. Depends only on the records, wallets and tag
 * colours, so it is built once per load, off the UI thread; selection is not part of it.
 */
fun buildOperationJournal(
    records: List<OperationRecord>,
    wallets: List<WalletOption> = emptyList(),
    tagColors: Map<String, String> = emptyMap(),
): List<OperationJournalItem> {
    val walletsById = wallets.associateBy { it.id }
    val consumedTransferIds = HashSet<Long>()
    val legsByTransfer = records.filter { it.transferId != null }.groupBy { it.transferId!! }
    val result = ArrayList<OperationJournalItem>(records.size)
    records.forEach { record ->
        val transferId = record.transferId
        if (transferId == null) {
            result += standaloneJournalItem(record, walletsById, tagColors)
            return@forEach
        }
        if (!consumedTransferIds.add(transferId)) {
            return@forEach
        }
        result += transferJournalItem(
            records = legsByTransfer.getValue(transferId),
            transferId = transferId,
            walletsById = walletsById,
        )
    }
    return result
}

/** [buildOperationJournal] with [OperationJournalItem.selected] filled in. */
internal fun operationJournalItems(
    records: List<OperationRecord>,
    wallets: List<WalletOption> = emptyList(),
    selectedRecordId: Long?,
    selectedBulkRecordIds: Set<Long> = emptySet(),
    selectedBulkTransferIds: Set<Long> = emptySet(),
    tagColors: Map<String, String> = emptyMap(),
): List<OperationJournalItem> =
    buildOperationJournal(records, wallets, tagColors).map { item ->
        item.copy(selected = item.isSelected(selectedRecordId, selectedBulkRecordIds, selectedBulkTransferIds))
    }

private fun standaloneJournalItem(
    record: OperationRecord,
    walletsById: Map<Long, WalletOption>,
    tagColors: Map<String, String>,
): OperationJournalItem {
    val bulkSelectable =
        (record.type == "income" || record.type == "expense" || record.type == "mandatory_expense") &&
            !isTransferCommissionMarker(record.note)
    return OperationJournalItem(
        key = "record:${record.id}",
        title = record.category,
        amount = "${record.amountOriginal.toDecimalText()} ${record.currency}",
        metaDate = record.date,
        metaType = record.type,
        metaWallet = walletLabel(record.walletId, walletsById),
        note = shownNote(record.note),
        tags = record.tags,
        tagColors = tagColors,
        selectableRecordId = record.id,
        transferId = null,
        linkedLabel = when {
            record.relatedDebtId != null -> "Debt-linked"
            record.templateKey != null -> "From a template"
            else -> null
        },
        selected = false,
        bulkSelectable = bulkSelectable,
        amountKind = record.type,
        wallet = walletsById[record.walletId],
        debtKey = record.debtKey,
        templateKey = record.templateKey.takeIf { record.relatedDebtId == null },
    )
}

private fun transferJournalItem(
    records: List<OperationRecord>,
    transferId: Long,
    walletsById: Map<Long, WalletOption>,
): OperationJournalItem {
    val expense = records.firstOrNull { it.type == "expense" }
    val income = records.firstOrNull { it.type == "income" }
    val primary = expense ?: income ?: records.first()
    val direction = if (expense != null && income != null) {
        "${walletLabel(expense.walletId, walletsById)} → ${walletLabel(income.walletId, walletsById)}"
    } else {
        walletLabel(primary.walletId, walletsById)
    }
    return OperationJournalItem(
        key = "transfer:$transferId",
        title = "Transfer · transfer #$transferId",
        amount = "${primary.amountOriginal.toDecimalText()} ${primary.currency}",
        metaDate = primary.date,
        metaType = "transfer",
        metaWallet = direction,
        note = primary.note,
        tags = emptyList(),
        selectableRecordId = null,
        transferId = transferId,
        linkedLabel = "Transfer-linked",
        selected = false,
        bulkSelectable = true,
        amountKind = "transfer",
        wallet = walletsById[primary.walletId],
        targetWallet = if (expense != null && income != null) {
            walletsById[income.walletId]
        } else {
            null
        },
    )
}

private val TRANSFER_COMMISSION_MARKER = Regex("""^\[transfer:\d+\]$""")

/** The note of a transfer's commission names its transfer: the engine and Tkinter find it by that. */
internal fun isTransferCommissionMarker(note: String): Boolean =
    TRANSFER_COMMISSION_MARKER.matches(note.trim())

/** [note] as a person sees it; files keep it as it is. */
internal fun shownNote(note: String): String = if (isTransferCommissionMarker(note)) "" else note

private fun walletLabel(walletId: Long, walletsById: Map<Long, WalletOption>): String =
    walletsById[walletId]?.name?.takeIf(String::isNotBlank)
        ?: "wallet #$walletId"

internal fun journalAmountText(item: OperationJournalItem): String {
    val unsignedAmount = item.amount
        .trim()
        .removePrefix("+")
        .removePrefix("-")
        .removePrefix("−")
        .trimStart()
    return when (item.amountKind) {
        "income" -> "+$unsignedAmount"
        "expense", "mandatory_expense" -> "-$unsignedAmount"
        "transfer" -> "↔ $unsignedAmount"
        else -> item.amount
    }
}
