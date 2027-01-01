package app.ledgera.operations

import app.ledgera.ui.ExpandingWith
import app.ledgera.ui.Expanding
import app.ledgera.ui.LedgerTextField
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.InputChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionAmount
import app.ledgera.localization.systemDisplayName
import app.ledgera.model.Money
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationTotals
import app.ledgera.model.WalletOption
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.PeriodAndWallet
import app.ledgera.ui.WalletSelector
import app.ledgera.ui.ledgerExpenseColor
import app.ledgera.ui.ledgerIncomeColor

/** From this many choices on, a filter menu has a search field. */
private const val SEARCHABLE_MENU_SIZE = 8

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun OperationFilters(
    filter: OperationFilter,
    /** What the list is narrowed to while a date of [filter] is still being typed. */
    inEffect: OperationFilter,
    wallets: List<WalletOption>,
    categories: List<String>,
    tags: List<String>,
    totals: OperationTotals?,
    /** What the mandatory template of the filter is called; null when it is deleted. */
    templateName: String?,
    /** On a phone the conditions open on demand: open, they take more than half of the screen. */
    collapsible: Boolean = false,
    onFilterChanged: (OperationFilter) -> Unit,
) {
    var open by rememberSaveable { mutableStateOf(false) }
    val conditions: @Composable () -> Unit = {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(
                    selected = filter.recordType == null,
                    onClick = { onFilterChanged(filter.copy(recordType = null)) },
                    label = { LText("All") },
                )
                FilterChip(
                    selected = filter.recordType == "income",
                    onClick = { onFilterChanged(filter.copy(recordType = "income")) },
                    label = { LText("Income") },
                )
                FilterChip(
                    selected = filter.recordType == "expense",
                    onClick = { onFilterChanged(filter.copy(recordType = "expense")) },
                    label = { LText("Expense") },
                )
                FilterMenu(
                    name = "Category",
                    anyLabel = "Any category",
                    selected = filter.category,
                    options = categories,
                    optionLabel = { it.systemDisplayName() },
                    onSelect = { onFilterChanged(filter.copy(category = it)) },
                )
                FilterMenu(
                    name = "Tag",
                    anyLabel = "Any tag",
                    selected = filter.tag,
                    options = tags,
                    optionLabel = { "#$it" },
                    onSelect = { onFilterChanged(filter.copy(tag = it, tagAnyCase = false)) },
                )
                FilterChip(
                    selected = filter.withoutTransfers,
                    onClick = { onFilterChanged(filter.withTransfers(filter.withoutTransfers)) },
                    label = { LText("Without transfers") },
                )
            }
            PeriodAndWallet(
                { field ->
                    LedgerDateField(
                        modifier = field,
                        value = filter.startDate.orEmpty(),
                        onValueChange = { onFilterChanged(filter.copy(startDate = it.ifBlank { null })) },
                        label = "From",
                        required = false,
                        allowFuture = true,
                    )
                },
                { field ->
                    // A budget may end after today, and its operations are listed for its whole term.
                    LedgerDateField(
                        modifier = field,
                        value = filter.endDate.orEmpty(),
                        onValueChange = { onFilterChanged(filter.copy(endDate = it.ifBlank { null })) },
                        label = "To",
                        required = false,
                        allowFuture = true,
                    )
                },
                { field ->
                    WalletSelector(
                        wallets,
                        filter.walletId,
                        { onFilterChanged(filter.copy(walletId = it.id)) },
                        field,
                        onAll = { onFilterChanged(filter.copy(walletId = null)) },
                    )
                },
            )
        }
    }
    // The gaps are inside of what opens, so they open with it.
    Column {
        if (collapsible) {
            JournalHeading(open) { open = !open }
            Expanding(open) { Box(Modifier.padding(top = 8.dp)) { conditions() } }
        } else {
            conditions()
        }
        ExpandingWith(FilterResult(filter, inEffect, totals, templateName).takeIf { filter != OperationFilter() }) { result ->
            Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterStrip(result.filter, result.inEffect, wallets, result.totals, result.templateName, onFilterChanged)
                if (result.filter.templateDecisionId != null) Caption("Earlier payments of this template may be missing here")
            }
        }
    }
}

private data class FilterResult(
    val filter: OperationFilter,
    val inEffect: OperationFilter,
    val totals: OperationTotals?,
    val templateName: String?,
)

/** On a phone on its side the "+" button stands over the end of this line, so the filters move to the heading. */
@Composable
internal fun JournalHeading(filtersOpen: Boolean, onToggleFilters: () -> Unit) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val sideways = maxWidth >= SidewaysWidth
    Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = if (sideways) Arrangement.spacedBy(LedgeraSpacing.sm) else Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LText("Journal", style = MaterialTheme.typography.titleMedium)
        TextButton(onClick = onToggleFilters) { LText(if (filtersOpen) "Hide filters" else "Filters") }
    }
}

private val SidewaysWidth = 480.dp

/** A chip that opens the list of values for one condition. */
@Composable
private fun FilterMenu(
    name: String,
    anyLabel: String,
    selected: String?,
    options: List<String>,
    optionLabel: @Composable (String) -> String,
    onSelect: (String?) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    Box {
        FilterChip(
            selected = selected != null,
            onClick = {
                query = ""
                expanded = true
            },
            enabled = options.isNotEmpty() || selected != null,
            label = {
                if (selected == null) {
                    LText(name)
                } else {
                    Text(
                        optionLabel(selected),
                        modifier = Modifier.widthInChip(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            },
            trailingIcon = { Text("▾", style = MaterialTheme.typography.bodySmall) },
        )
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            modifier = Modifier.heightIn(max = 360.dp),
        ) {
            if (options.size >= SEARCHABLE_MENU_SIZE) {
                val searchFocus = remember { FocusRequester() }
                LedgerTextField(
                    value = query,
                    onValueChange = { query = it },
                    label = { LText("Search") },
                    singleLine = true,
                    modifier = Modifier
                        .width(280.dp)
                        .padding(horizontal = 8.dp)
                        .focusRequester(searchFocus)
                        .shortcutTextInput(),
                )
                // The menu composes in its own popup: ask for the focus once the field is there.
                LaunchedEffect(Unit) { searchFocus.requestFocus() }
            }
            if (selected != null) {
                DropdownMenuItem(
                    text = { LText(anyLabel) },
                    onClick = {
                        expanded = false
                        onSelect(null)
                    },
                )
            }
            val shown = options
                .map { option -> option to optionLabel(option) }
                .filter { (_, label) -> label.contains(query.trim(), ignoreCase = true) }
            if (shown.isEmpty()) {
                DropdownMenuItem(text = { LText("Nothing found") }, onClick = {}, enabled = false)
            }
            shown.forEach { (option, label) ->
                DropdownMenuItem(
                    text = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    onClick = {
                        expanded = false
                        onSelect(option)
                    },
                )
            }
        }
    }
}

/**
 * What the journal is narrowed to and what the listed operations add up to, so a part of
 * the journal is not taken for the whole of it.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FilterStrip(
    filter: OperationFilter,
    inEffect: OperationFilter,
    wallets: List<WalletOption>,
    totals: OperationTotals?,
    templateName: String?,
    onFilterChanged: (OperationFilter) -> Unit,
) {
    FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        val removeLabel = LocalAppLocalization.current.text("Remove condition")
        inEffect.conditions().forEach { condition ->
            InputChip(
                selected = false,
                onClick = { onFilterChanged(filter.without(condition)) },
                label = {
                    Text(
                        conditionLabel(condition, inEffect, wallets, templateName),
                        modifier = Modifier.widthInChip(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
                trailingIcon = {
                    Text("×", modifier = Modifier.semantics { contentDescription = removeLabel })
                },
            )
        }
        TextButton(onClick = { onFilterChanged(OperationFilter()) }) { LText("Reset filter") }
        if (totals != null) {
            LText("Operations: ${totals.count}", color = Ledgera.colors.muted)
            val income = !totals.income.isZero
            val expense = !totals.expense.isZero
            if (income) TotalAmount("Income", totals.income, ledgerIncomeColor())
            if (expense) TotalAmount("Expenses", totals.expense, ledgerExpenseColor())
            if (income && expense) {
                TotalAmount(
                    "Difference",
                    totals.net,
                    if (totals.net.isNegative) ledgerExpenseColor() else ledgerIncomeColor(),
                )
            }
        }
    }
}

@Composable
private fun TotalAmount(name: String, amount: Money, color: Color) {
    Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs), verticalAlignment = Alignment.CenterVertically) {
        LText(name, color = Ledgera.colors.muted)
        Text(
            "${amount.regionAmount()} ${amount.currency}",
            color = color,
            style = MaterialTheme.typography.titleSmall,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun conditionLabel(
    condition: OperationCondition,
    filter: OperationFilter,
    wallets: List<WalletOption>,
    templateName: String?,
): String {
    val localization = LocalAppLocalization.current
    return when (condition) {
        OperationCondition.Period -> when {
            filter.endDate == null -> localization.text("Since ${filter.startDate}")
            filter.startDate == null -> localization.text("Until ${filter.endDate}")
            else -> "${filter.startDate} – ${filter.endDate}"
        }
        OperationCondition.Type -> localization.text(if (filter.recordType == "income") "Income" else "Expenses")
        OperationCondition.Wallet ->
            wallets.firstOrNull { it.id == filter.walletId }?.name?.systemDisplayName() ?: localization.text("Wallet")
        OperationCondition.Category -> filter.category.orEmpty().systemDisplayName()
        OperationCondition.Tag -> "#${filter.tag}"
        OperationCondition.NoTransfers -> localization.text("Without transfers")
        OperationCondition.NoMandatory -> localization.text("Without mandatory payments")
        OperationCondition.Template ->
            templateName?.let { "${localization.text("Template")}: $it" } ?: localization.text("Template")
    }
}

/** A long name ends with an ellipsis instead of pushing the other chips away. */
private fun Modifier.widthInChip(): Modifier = this.widthIn(max = 220.dp)
