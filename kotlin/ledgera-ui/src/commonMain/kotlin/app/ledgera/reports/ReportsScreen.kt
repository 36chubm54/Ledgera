package app.ledgera.reports

import app.ledgera.operations.shownNote
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.PeriodAndWallet
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.MissingRatesNotice
import app.ledgera.ui.ratedAmount
import app.ledgera.ui.LedgerRow
import androidx.compose.foundation.layout.widthIn
import app.ledgera.localization.regionNumber

import app.ledgera.localization.regionAmount
import app.ledgera.model.Money
import app.ledgera.model.ReportPdfPalette

import app.ledgera.localization.LText
import app.ledgera.localization.systemDisplayName
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import app.ledgera.validation.DateValidation
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption
import app.ledgera.ui.ledgerExpenseColor
import app.ledgera.ui.ledgerIncomeColor
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageScaffold
import app.ledgera.ui.SectionCard
import app.ledgera.ui.LedgeraCard
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.layout.height
import androidx.compose.ui.unit.dp
import app.ledgera.ui.AutocompleteTextField
import app.ledgera.ui.SplitButton
import app.ledgera.ui.WalletSelector
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.tagContentColorFor
import app.ledgera.ui.toComposeTagColor

/** The formats a report is saved in, by what the button for each says. */
private val REPORT_EXPORTS = mapOf("csv" to "Export CSV", "xlsx" to "Export XLSX", "pdf" to "Export PDF")

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReportsScreen(
    viewModel: ReportsViewModel,
    scrollState: ScrollState,
    fileActions: ReportsFileActions,
    pdfPalette: ReportPdfPalette? = null,
) {
    val state by viewModel.state.collectAsState()
    val reportLanguage = LocalAppLocalization.current.language.code
    val reportRegion = LocalAppLocalization.current.region
    val exportReady = state.result != null && !state.loading
    val export: (String) -> () -> Unit = { format ->
        { viewModel.export(format, fileActions, reportLanguage, reportRegion, pdfPalette.takeIf { format == "pdf" }) }
    }
    val actions: @Composable RowScope.() -> Unit = {
        Button(onClick = viewModel::generate, enabled = !state.loading) { LText("Generate") }
        SplitButton(
            main = REPORT_EXPORTS.getValue(state.exportFormat),
            onMain = export(state.exportFormat),
            choices = REPORT_EXPORTS.map { (format, label) -> PageAction(label, onClick = export(format)) },
            choicesLabel = "Choose the export format",
            enabled = exportReady,
        )
    }
    PageScaffold(
        loading = state.loading,
        scrollState = scrollState,
        phoneToolbar = actions,
        toolbar = actions,
    ) {
        SectionCard(null) {
                PeriodAndWallet(
                    { half -> LedgerDateField(state.periodStart, viewModel::updatePeriodStart, "From", half, required = false, externalError = state.periodStartError) },
                    { half -> LedgerDateField(state.periodEnd, viewModel::updatePeriodEnd, "To", half, required = false, externalError = state.periodEndError) },
                    { third -> WalletSelector(state.wallets, state.walletId, { viewModel.updateWallet(it.id) }, third, onAll = { viewModel.updateWallet(null) }) },
                )
                Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    AutocompleteTextField(
                        value = state.category,
                        onValueChange = viewModel::updateCategory,
                        label = "Category",
                        suggestions = state.categories,
                        modifier = Modifier.weight(1f),
                        showSuggestionsOnBlank = false,
                    )
                    AutocompleteTextField(
                        value = state.tag,
                        onValueChange = viewModel::updateTag,
                        label = "Tags",
                        suggestions = state.tags,
                        modifier = Modifier.weight(1f),
                        showSuggestionsOnBlank = false,
                    )
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xl)) {
                    // Each pair stays together when the line breaks, until large text leaves no room even for the pair.
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        FilterChip(state.tagMode == "or", { viewModel.updateTagMode("or") }, label = { LText("Any of the tags") })
                        FilterChip(state.tagMode == "and", { viewModel.updateTagMode("and") }, label = { LText("All of the tags") })
                    }
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        FilterChip(state.totalsMode == "fixed", { viewModel.updateTotalsMode("fixed") }, label = { LText("At operation rates") })
                        FilterChip(state.totalsMode == "current", { viewModel.updateTotalsMode("current") }, label = { LText("At current rates") })
                    }
                    FilterChip(state.groupByCategory, { viewModel.updateGrouping(!state.groupByCategory) }, label = { LText("Group by category") })
                }
                Caption(
                    if (state.totalsMode == "current") "Current amounts using export-time rates"
                    else "Fixed amounts using operation-time rates",
                )
        }
        if (state.result != null && state.resultOutdated) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                LText("The ledger has changed since this report")
                TextButton(onClick = viewModel::regenerate, enabled = !state.loading) { LText("Refresh") }
            }
        }
        state.result?.let { result ->
            ReportSummaryCard(result)
            if (LocalPhoneLayout.current) {
                PhoneReport(result, state.tagColors)
                return@let
            }
            if (result.filters.groupByCategory) {
                ReportSection("Categories") {
                    val currentMode = result.filters.totalsMode.equals("current", ignoreCase = true)
                    ReportDataTable(
                        columns = listOf(
                            ReportColumn("Category", 300.dp, 3f),
                            ReportColumn("Operations", 140.dp, 1f, alignEnd = true),
                            ReportColumn("Amount", 180.dp, 2f, alignEnd = true),
                        ),
                    ) { widths ->
                        items(result.categories) { row ->
                            val amount = if (currentMode) row.totalCurrent else row.totalBase
                            Column(Modifier.fillMaxWidth()) {
                                Row(Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm)) {
                                    ReportTableCell(row.category.systemDisplayName(), widths[0])
                                    ReportTableCell(row.operationsCount.toString(), widths[1], alignEnd = true)
                                    ReportTableCell(
                                        ratedAmount(amount, currentMode && row.incomplete, ::reportSignedAmount),
                                        widths[2],
                                        alignEnd = true,
                                        textColor = reportAmountColor(amount),
                                    )
                                }
                                HorizontalDivider(Modifier.fillMaxWidth())
                            }
                        }
                    }
                }
            } else {
                ReportOperationsTable(result, state.tagColors)
            }
            if (result.transfers.isNotEmpty()) {
                ReportTransfersTable(result)
            }
            ReportSection("Monthly") {
                val currentMode = result.filters.totalsMode.equals("current", ignoreCase = true)
                ReportDataTable(
                    columns = listOf(
                        ReportColumn("Month", 220.dp, 2f),
                        ReportColumn("Income", 220.dp, 1f, alignEnd = true),
                        ReportColumn("Expenses", 220.dp, 1f, alignEnd = true),
                    ),
                ) { widths ->
                    items(result.monthly) { row ->
                        val income = if (currentMode) row.incomeCurrent else row.income
                        val expenses = if (currentMode) row.expensesCurrent else row.expenses
                        Column(Modifier.fillMaxWidth()) {
                            Row(Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm)) {
                                ReportTableCell(row.month, widths[0])
                                ReportTableCell(
                                    ratedAmount(income, currentMode && row.incomeIncomplete, ::reportPositiveAmount),
                                    widths[1],
                                    alignEnd = true,
                                    textColor = ledgerIncomeColor(),
                                )
                                ReportTableCell(
                                    ratedAmount(expenses, currentMode && row.expensesIncomplete, ::reportNegativeAmount),
                                    widths[2],
                                    alignEnd = true,
                                    textColor = ledgerExpenseColor(),
                                )
                            }
                            HorizontalDivider(Modifier.fillMaxWidth())
                        }
                    }
                }
            }
            ReportSection("Tags") {
                val currentMode = result.filters.totalsMode.equals("current", ignoreCase = true)
                ReportDataTable(
                    columns = listOf(
                        ReportColumn("Tag", 300.dp, 3f),
                        ReportColumn("Operations", 140.dp, 1f, alignEnd = true),
                        ReportColumn("Amount", 180.dp, 2f, alignEnd = true),
                    ),
                ) { widths ->
                    items(result.tags) { row ->
                        val amount = if (currentMode) row.totalCurrent else row.totalBase
                        Column(Modifier.fillMaxWidth()) {
                            Row(Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm)) {
                                ReportTableCell("#${row.tag}", widths[0])
                                ReportTableCell(row.operationsCount.toString(), widths[1], alignEnd = true)
                                ReportTableCell(
                                    ratedAmount(amount, currentMode && row.incomplete, ::reportSignedAmount),
                                    widths[2],
                                    alignEnd = true,
                                    textColor = reportAmountColor(amount),
                                )
                            }
                            HorizontalDivider(Modifier.fillMaxWidth())
                        }
                    }
                }
            }
            if (result.debts.isNotEmpty()) ReportSection("Debts") {
                ReportDataTable(
                    columns = listOf(
                        ReportColumn("Contact", 260.dp, 2f),
                        ReportColumn("Type", 160.dp, 1f),
                        ReportColumn("Remaining", 180.dp, 1f, alignEnd = true),
                        ReportColumn("Total", 180.dp, 1f, alignEnd = true),
                        ReportColumn("Currency", 120.dp, 1f),
                    ),
                ) { widths ->
                    items(result.debts) { row ->
                        Column(Modifier.fillMaxWidth()) {
                            Row(Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm)) {
                                ReportTableCell(row.contactName, widths[0])
                                ReportTableCell(LocalAppLocalization.current.text(row.kind), widths[1])
                                ReportTableCell(row.remainingAmount.regionAmount(), widths[2], alignEnd = true)
                                ReportTableCell(row.totalAmount.regionAmount(), widths[3], alignEnd = true)
                                ReportTableCell(row.currency, widths[4])
                            }
                            HorizontalDivider(Modifier.fillMaxWidth())
                        }
                    }
                }
            }
        }
    }
}

private val STATEMENT_TITLE = Regex("""^Transaction statement \((\d{4}-\d{2}-\d{2}) - (\d{4}-\d{2}-\d{2})\)$""")

/**
 * The engine's statement title with the period in the region's date format, as in the CSV/XLSX
 * exports. The `Transaction statement ({period})` catalog template still translates it.
 */
internal fun reportTitleForDisplay(title: String): String {
    val match = STATEMENT_TITLE.matchEntire(title) ?: return title
    val (start, end) = match.destructured
    return "Transaction statement (${DateValidation.formatForDisplay(start)} - ${DateValidation.formatForDisplay(end)})"
}

@Composable
internal fun ReportSummaryCard(result: app.ledgera.model.ReportResult) {
    val currentMode = result.filters.totalsMode.equals("current", ignoreCase = true)
    val operationsTotal = if (currentMode) result.summary.recordsTotalCurrent else result.summary.recordsTotalFixed
    val finalBalance = if (currentMode) result.summary.finalBalanceCurrent else result.summary.finalBalanceFixed
    SectionCard(reportTitleForDisplay(result.title), contentSpacing = LedgeraSpacing.xs) {
            Column(Modifier.widthIn(max = 480.dp), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
                LedgerRow("Initial balance", "${result.summary.initialBalance.regionAmount()} ${result.displayCurrency}")
                LedgerRow("Operations", "${operationsTotal.regionAmount()} ${result.baseCurrency}")
                LedgerRow("Final balance", "${finalBalance.regionAmount()} ${result.baseCurrency}", total = true)
            }
            MissingRatesNotice(result.missingRates)
            Caption("Count: ${result.summary.recordsCount}")
            if (result.summary.transfersCount > 0) {
                Caption("Transfers: ${result.summary.transfersCount}")
                val transferNet = if (currentMode) result.summary.transferNetCurrent else result.summary.transferNetFixed
                if (!transferNet.isZero) {
                    Caption("Transfer net: ${transferNet.regionAmount()} ${result.baseCurrency}")
                }
            }
            if (!result.summary.fxDifference.isZero) Caption("FX difference: ${result.summary.fxDifference.regionAmount()}")
    }
}

@Composable
private fun ReportSection(title: String, content: @Composable () -> Unit) {
    SectionCard(title) { content() }
}

private data class ReportColumn(
    val title: String,
    val baseWidth: androidx.compose.ui.unit.Dp,
    val expandWeight: Float,
    val alignEnd: Boolean = false,
)

@Composable
private fun ReportDataTable(
    columns: List<ReportColumn>,
    rows: LazyListScope.(List<androidx.compose.ui.unit.Dp>) -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val minimumWidth = columns.fold(0f) { sum, column -> sum + column.baseWidth.value }.dp
        val tableWidth = maxOf(maxWidth, minimumWidth)
        val extraWidth = (tableWidth - minimumWidth).coerceAtLeast(0.dp)
        val totalWeight = columns.fold(0f) { sum, column -> sum + column.expandWeight }
        val widths = columns.map { column ->
            column.baseWidth + if (totalWeight > 0f) {
                extraWidth * (column.expandWeight / totalWeight)
            } else {
                0.dp
            }
        }
        Column(Modifier.horizontalScroll(rememberScrollState()).width(tableWidth)) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .background(MaterialTheme.colorScheme.surfaceVariant)
                    .padding(vertical = LedgeraSpacing.sm),
            ) {
                columns.forEachIndexed { index, column ->
                    ReportTableCell(column.title, widths[index], isHeader = true, alignEnd = column.alignEnd)
                }
            }
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 320.dp)) {
                rows(widths)
            }
        }
    }
}

@Composable
internal fun ReportOperationsTable(result: app.ledgera.model.ReportResult, tagColors: Map<String, String>) {
    val localization = LocalAppLocalization.current
    val currentMode = result.filters.totalsMode.equals("current", ignoreCase = true)
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            LText("Operations", style = MaterialTheme.typography.titleMedium)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val tableWidth = maxOf(maxWidth, 1060.dp)
                val extraWidth = (tableWidth - 1060.dp).coerceAtLeast(0.dp)
                val dateWidth = 110.dp + extraWidth * 0.1f
                val typeWidth = 110.dp + extraWidth * 0.1f
                val categoryWidth = 210.dp + extraWidth * 0.2f
                val noteWidth = 260.dp + extraWidth * 0.3f
                val tagsWidth = 220.dp + extraWidth * 0.2f
                val amountWidth = 150.dp + extraWidth * 0.1f
                Column(Modifier.horizontalScroll(rememberScrollState()).width(tableWidth)) {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .background(MaterialTheme.colorScheme.surfaceVariant)
                            .padding(vertical = LedgeraSpacing.sm),
                    ) {
                        ReportTableCell("Date", dateWidth, isHeader = true)
                        ReportTableCell("Type", typeWidth, isHeader = true)
                        ReportTableCell("Category", categoryWidth, isHeader = true)
                        ReportTableCell("Note", noteWidth, isHeader = true)
                        ReportTableCell("Tags", tagsWidth, isHeader = true)
                        ReportTableCell("Amount", amountWidth, isHeader = true, alignEnd = true)
                    }
                    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
                        items(result.operations) { row ->
                            val amount = if (currentMode) row.amountCurrent else row.amountBase
                            Column(Modifier.fillMaxWidth()) {
                                Row(
                                    Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    ReportTableCell(DateValidation.formatForDisplay(row.date), dateWidth)
                                    ReportTableCell(localization.text(row.typeLabel), typeWidth)
                                    ReportTableCell(row.category.systemDisplayName(), categoryWidth)
                                    ReportTableCell(shownNote(row.note).ifBlank { "-" }, noteWidth)
                                    ReportTagChips(row.tagsText, tagColors, Modifier.width(tagsWidth))
                                    ReportTableCell(
                                        ratedAmount(amount, currentMode && row.incomplete, ::reportSignedAmount),
                                        amountWidth,
                                        alignEnd = true,
                                        textColor = reportAmountColor(amount),
                                    )
                                }
                                HorizontalDivider(Modifier.fillMaxWidth())
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ReportTransfersTable(result: app.ledgera.model.ReportResult) {
    val currentMode = result.filters.totalsMode.equals("current", ignoreCase = true)
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            LText("Transfers", style = MaterialTheme.typography.titleMedium)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val widths = listOf(
                    110.dp, 90.dp, 210.dp, 320.dp, 210.dp,
                    140.dp, 110.dp, 230.dp, 220.dp, 220.dp,
                )
                val minimumTableWidth = widths.fold(0.dp) { total, width -> total + width }
                val tableWidth = maxOf(maxWidth, minimumTableWidth)
                Column(Modifier.horizontalScroll(rememberScrollState()).width(tableWidth)) {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .height(44.dp)
                            .background(MaterialTheme.colorScheme.surfaceVariant)
                            .padding(horizontal = 0.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        listOf("Date", "ID", "From", "Amount", "To", "Rate", "Commission", "Base amount", "Status", "Note")
                            .forEachIndexed { index, title -> ReportTableCell(title, widths[index], isHeader = true) }
                    }
                    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
                        items(result.transfers) { row ->
                            val sourceBase = if (currentMode) row.sourceAmountCurrent else row.sourceAmountBase
                            val targetBase = if (currentMode) row.targetAmountCurrent else row.targetAmountBase
                            val commission = if (currentMode) row.commissionAmountCurrent else row.commissionAmountBase
                            Column(Modifier.fillMaxWidth()) {
                                Row(
                                    Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    ReportTableCell(DateValidation.formatForDisplay(row.date), widths[0])
                                    ReportTableCell("#${row.transferId}", widths[1])
                                    ReportTableCell(row.fromWalletName.systemDisplayName(), widths[2])
                                    ReportTableCell(
                                        "${row.sourceAmount.regionAmount()} ${row.sourceCurrency} → ${row.targetAmount.regionAmount()} ${row.targetCurrency}",
                                        widths[3],
                                        textColor = MaterialTheme.colorScheme.primary,
                                    )
                                    ReportTableCell(row.toWalletName.systemDisplayName(), widths[4])
                                    ReportTableCell(row.historicalRate.regionNumber(), widths[5])
                                    ReportTableCell(
                                        if (row.commissionAmount.isPositive) "-${row.commissionAmount.regionAmount()} ${row.commissionCurrency}" else "-",
                                        widths[6],
                                        textColor = if (row.commissionAmount.isPositive) ledgerExpenseColor() else null,
                                    )
                                    ReportTableCell(
                                        ratedAmount(sourceBase, currentMode && row.sourceIncomplete) { "${it.regionAmount()} ${result.baseCurrency}" },
                                        widths[7],
                                        textColor = MaterialTheme.colorScheme.primary,
                                    )
                                    ReportTableCell(
                                        if (row.integrityStatus == "ok") "OK" else "Error: ${row.integrityMessage}",
                                        widths[8],
                                    )
                                    ReportTableCell(
                                        row.note,
                                        widths[9],
                                    )
                                }
                                HorizontalDivider(Modifier.fillMaxWidth())
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ReportTableCell(
    value: String,
    width: androidx.compose.ui.unit.Dp,
    isHeader: Boolean = false,
    alignEnd: Boolean = false,
    textColor: Color? = null,
) {
    Box(
        Modifier.width(width).padding(horizontal = 8.dp),
        contentAlignment = if (alignEnd) Alignment.CenterEnd else Alignment.CenterStart,
    ) {
        if (isHeader) {
            LText(
                value,
                fontWeight = androidx.compose.ui.text.font.FontWeight.Medium,
                color = textColor ?: Ledgera.colors.muted,
            )
        } else {
            Text(value, color = textColor ?: MaterialTheme.colorScheme.onSurface)
        }
    }
}

internal fun reportSignedAmount(value: Money): String = when {
    value.isPositive -> reportPositiveAmount(value)
    value.isNegative -> reportNegativeAmount(value)
    else -> value.regionAmount()
}

internal fun reportPositiveAmount(value: Money): String = "+${value.abs().regionAmount()}"

internal fun reportNegativeAmount(value: Money): String = "-${value.abs().regionAmount()}"

@Composable
internal fun reportAmountColor(value: Money): Color = when {
    value.isPositive -> ledgerIncomeColor()
    value.isNegative -> ledgerExpenseColor()
    else -> MaterialTheme.colorScheme.onSurface
}

@Composable
internal fun ReportTagChips(
    tagsText: String,
    tagColors: Map<String, String>,
    modifier: Modifier = Modifier,
) {
    val tags = tagsText.split(Regex("\\s+")).filter(String::isNotBlank)
    if (tags.isEmpty()) {
        Box(modifier)
        return
    }
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        tags.forEach { tag ->
            val chipColor = tagColors[tag.lowercase()]?.toComposeTagColor()
                ?: MaterialTheme.colorScheme.outline
            Box(
                Modifier
                    .clip(RoundedCornerShape(percent = 50))
                    .background(chipColor)
                    .padding(horizontal = LedgeraSpacing.sm, vertical = LedgeraSpacing.xxs),
            ) {
                Text(
                    "#$tag",
                    color = tagContentColorFor(chipColor),
                    style = MaterialTheme.typography.labelSmall,
                )
            }
        }
    }
}
