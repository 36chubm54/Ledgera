package app.ledgera.reports

import app.ledgera.operations.shownNote
import app.ledgera.localization.systemDisplayName
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionAmount
import app.ledgera.model.ReportResult
import app.ledgera.model.ReportTransferRow
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.EmptyState
import app.ledgera.ui.SectionCard
import app.ledgera.ui.ledgerExpenseColor
import app.ledgera.ui.ledgerIncomeColor
import app.ledgera.validation.DateValidation

/** The parts of a report as lists: its tables are up to five phones wide, with the amounts at the far end. */
@Composable
internal fun PhoneReport(result: ReportResult, tagColors: Map<String, String>) {
    val text = LocalAppLocalization.current
    val current = result.filters.totalsMode.equals("current", ignoreCase = true)
    fun count(operations: Any) = "${text.text("Operations")}: $operations"

    if (result.filters.groupByCategory) {
        PhoneReportList("Categories", result.categories) { row ->
            val amount = if (current) row.totalCurrent else row.totalBase
            PhoneReportRow(row.category.systemDisplayName(), reportSignedAmount(amount), reportAmountColor(amount), count(row.operationsCount))
        }
    } else {
        PhoneReportList("Operations", result.operations) { row ->
            val amount = if (current) row.amountCurrent else row.amountBase
            PhoneReportRow(
                row.category.systemDisplayName(),
                reportSignedAmount(amount),
                reportAmountColor(amount),
                "${DateValidation.formatForDisplay(row.date)} · ${text.text(row.typeLabel)}",
                shownNote(row.note),
            ) {
                if (row.tagsText.isNotBlank()) ReportTagChips(row.tagsText, tagColors)
            }
        }
    }
    if (result.transfers.isNotEmpty()) {
        PhoneReportList("Transfers", result.transfers) { row -> PhoneTransferRow(row, text) }
    }
    PhoneReportList("Monthly", result.monthly) { row ->
        val income = if (current) row.incomeCurrent else row.income
        val expenses = if (current) row.expensesCurrent else row.expenses
        Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxs)) {
            PhoneReportRow(DateValidation.formatYearMonthForDisplay(row.month), reportPositiveAmount(income), ledgerIncomeColor())
            PhoneReportRow("", reportNegativeAmount(expenses), ledgerExpenseColor())
        }
    }
    if (result.tags.isNotEmpty()) {
        PhoneReportList("Tags", result.tags) { row ->
            val amount = if (current) row.totalCurrent else row.totalBase
            PhoneReportRow("#${row.tag}", reportSignedAmount(amount), reportAmountColor(amount), count(row.operationsCount))
        }
    }
    if (result.debts.isNotEmpty()) {
        PhoneReportList("Debts", result.debts) { row ->
            PhoneReportRow(
                row.contactName,
                "${row.remainingAmount.regionAmount()} ${row.currency}",
                MaterialTheme.colorScheme.onSurface,
                "${text.text(row.kind.replaceFirstChar { it.uppercase() })} · ${text.text("Total")}: ${row.totalAmount.regionAmount()}",
            )
        }
    }
}

@Composable
private fun PhoneTransferRow(row: ReportTransferRow, text: AppLocalization) {
    val sent = "${row.sourceAmount.regionAmount()} ${row.sourceCurrency}"
    val received = "${row.targetAmount.regionAmount()} ${row.targetCurrency}"
    val details = listOfNotNull(
        DateValidation.formatForDisplay(row.date),
        received.takeIf { it != sent },
        "${text.text("Commission")}: ${row.commissionAmount.regionAmount()} ${row.commissionCurrency}"
            .takeIf { row.commissionAmount.isPositive },
        text.text("Error: ${row.integrityMessage}").takeIf { row.integrityStatus != "ok" },
    )
    PhoneReportRow(
        "${row.fromWalletName.systemDisplayName()} → ${row.toWalletName.systemDisplayName()}",
        sent,
        MaterialTheme.colorScheme.onSurface,
        details.joinToString(" · "),
        row.note,
    )
}

@Composable
private fun <T> PhoneReportList(title: String, rows: List<T>, row: @Composable (T) -> Unit) {
    SectionCard(title) {
        if (rows.isEmpty()) EmptyState("No data")
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
            items(rows) { value ->
                Column(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(vertical = LedgeraSpacing.sm)) { row(value) }
                    HorizontalDivider(Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun PhoneReportRow(
    title: String,
    amount: String,
    amountColor: Color,
    details: String = "",
    note: String = "",
    more: @Composable () -> Unit = {},
) {
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxs)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            Text(title, Modifier.weight(1f))
            Text(amount, color = amountColor, maxLines = 1, softWrap = false)
        }
        if (details.isNotBlank()) Text(details, color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
        if (note.isNotBlank()) Text(note, style = MaterialTheme.typography.bodySmall)
        more()
    }
}
