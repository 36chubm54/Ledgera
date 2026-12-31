package app.ledgera.mandatory

import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import app.ledgera.localization.inputText
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionAmount
import app.ledgera.localization.systemDisplayName
import app.ledgera.model.PaymentState
import app.ledgera.model.WalletOption
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.Caption
import app.ledgera.ui.DestructiveButton
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.WalletBadge
import app.ledgera.ui.WalletSelector
import app.ledgera.ui.aboveKeyboard
import app.ledgera.ui.dialogWidth
import app.ledgera.validation.DateValidation

private val PendingListMaxHeight = 440.dp

/** The auto-payments that wait: book the checked ones, skip some for good or leave it all for later. */
@Composable
fun PendingPaymentsDialog(viewModel: PendingPaymentsViewModel, onShowRecord: (Long) -> Unit) {
    val state by viewModel.state.collectAsState()
    AlertDialog(
        onDismissRequest = viewModel::close,
        // A click beside the dialog must not throw away what was typed.
        modifier = Modifier.aboveKeyboard(),
        properties = DialogProperties(dismissOnClickOutside = false).aboveKeyboard(),
        title = { LText("Auto-payments are waiting") },
        text = {
            Column(
                // The list opens by itself, so Enter meant for something else must not book money.
                Modifier.dialogWidth(LedgeraDialogWidth.wide)
                    .formKeyboardNavigation(viewModel::close, { viewModel.edit(null) }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                Caption("Nothing is booked until you confirm it. Unchecked payments stay in this list.")
                LazyColumn(Modifier.weight(1f, fill = false).fillMaxWidth().heightIn(max = PendingListMaxHeight)) {
                    items(state.rows, key = { it.key }) { row ->
                        Column {
                            PendingPaymentLine(row, state, viewModel, onShowRecord)
                            HorizontalDivider()
                        }
                    }
                }
                LText(
                    "Selected: ${state.readyCount} · ${state.readyTotal.regionAmount()} ${state.baseCurrency}",
                    style = MaterialTheme.typography.titleSmall,
                )
                FormErrors(state.error)
            }
        },
        confirmButton = {
            Button(onClick = viewModel::book, enabled = !state.inProgress && state.readyCount > 0) {
                LText("Book selected")
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::close, enabled = !state.inProgress) { LText("Later") }
        },
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PendingPaymentLine(
    row: PendingPaymentRow,
    state: PendingPaymentsUiState,
    viewModel: PendingPaymentsViewModel,
    onShowRecord: (Long) -> Unit,
) {
    val editing = state.editedKey == row.key
    val name = row.first.note.ifBlank { row.first.category.systemDisplayName() }
    val wallet = state.wallets.firstOrNull { it.id == row.walletId }
    Row(
        Modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.sm),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        Checkbox(
            checked = row.checked,
            onCheckedChange = { viewModel.setChecked(row.key, it) },
            enabled = !state.inProgress,
            modifier = Modifier.semantics { contentDescription = name },
        )
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
                Column(Modifier.weight(1f)) {
                    Text(name, style = MaterialTheme.typography.titleSmall)
                    Caption(row.first.category.systemDisplayName())
                }
                Text(row.amountText(), style = MaterialTheme.typography.titleSmall, maxLines = 1)
            }
            LText(row.dateText(), style = MaterialTheme.typography.bodySmall)
            PendingPaymentStatus(row, wallet, onShowRecord)
            when {
                editing -> PendingPaymentFields(row, state, viewModel)
                state.skipKey == row.key -> SkipQuestion(row, state.inProgress, viewModel)
            }
            FlowRow {
                TextButton(
                    onClick = { viewModel.edit(if (editing) null else row.key) },
                    enabled = !state.inProgress,
                ) { LText(if (editing) "Done" else "Edit") }
                if (state.skipKey != row.key) {
                    TextButton(onClick = { viewModel.requestSkip(row.key) }, enabled = !state.inProgress) {
                        LText("Skip")
                    }
                }
            }
        }
    }
}

@Composable
private fun ColumnScope.PendingPaymentStatus(
    row: PendingPaymentRow,
    wallet: WalletOption?,
    onShowRecord: (Long) -> Unit,
) {
    val localization = LocalAppLocalization.current
    Row(
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        wallet?.let { WalletBadge(it, 20.dp) }
        Text(
            wallet?.name?.systemDisplayName() ?: localization.text("Unknown wallet"),
            style = MaterialTheme.typography.bodySmall,
        )
        row.balanceAfter?.takeIf { row.checked }?.let { balance ->
            val amount = "${balance.regionAmount()} ${balance.currency}"
            Caption(if (row.readyCount > 0) "Balance after: $amount" else "Balance: $amount")
        }
    }
    row.similar?.let { similar ->
        Row(
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LText(
                "Looks already entered: ${DateValidation.formatForDisplay(similar.date)} · ${similar.category.systemDisplayName()}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.tertiary,
                modifier = Modifier.weight(1f, fill = false),
            )
            TextButton(onClick = { onShowRecord(similar.id) }) { LText("Show record") }
        }
    }
    row.problem?.let { problem ->
        LErrorText(
            if (row.readyCount > 0) {
                "Can be booked now: ${row.readyCount} of ${row.payments.size}"
            } else {
                problem.message()
            },
            color = MaterialTheme.colorScheme.error,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun PendingPaymentFields(
    row: PendingPaymentRow,
    state: PendingPaymentsUiState,
    viewModel: PendingPaymentsViewModel,
) {
    val amount = @Composable { modifier: Modifier ->
        SingleLineField(
            value = row.amount,
            onValueChange = { viewModel.setAmount(row.key, it) },
            label = "Amount",
            modifier = modifier,
        )
    }
    val date = @Composable { modifier: Modifier ->
        if (!row.isGroup) {
            LedgerDateField(
                value = row.date,
                onValueChange = { viewModel.setDate(row.key, it) },
                label = "Date",
                modifier = modifier,
                allowFuture = false,
            )
        }
    }
    if (LocalPhoneLayout.current) {
        // Half a line of a phone, less the checkbox, shows only the year of a date.
        amount(Modifier.fillMaxWidth())
        date(Modifier.fillMaxWidth())
    } else {
        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            amount(Modifier.weight(1f))
            date(Modifier.weight(1f))
        }
    }
    WalletSelector(state.wallets, row.walletId, { viewModel.setWallet(row.key, it.id) })
    Caption("The template stays as it is.")
}

@Composable
private fun SkipQuestion(row: PendingPaymentRow, inProgress: Boolean, viewModel: PendingPaymentsViewModel) {
    LText(
        if (row.isGroup) {
            "Skip these ${row.payments.size} payments for good? They will not be offered again on any device."
        } else {
            "Skip this payment for good? It will not be offered again on any device."
        },
        style = MaterialTheme.typography.bodySmall,
    )
    Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
        DestructiveButton(onClick = viewModel::confirmSkip, label = "Skip", enabled = !inProgress)
        OutlinedButton(onClick = { viewModel.requestSkip(null) }, enabled = !inProgress) { LText("Cancel") }
    }
}

/** The amount to book, as typed when it is not a number yet. */
private fun PendingPaymentRow.amountText(): String {
    val currency = first.amountOriginal.currency
    val number = if (amount == first.amountOriginal.inputText()) first.amountOriginal.regionAmount() else amount
    return if (isGroup) "${payments.size} × $number $currency" else "$number $currency"
}

private fun PendingPaymentRow.dateText(): String =
    if (isGroup) {
        val from = DateValidation.formatForDisplay(first.plannedDate)
        val to = DateValidation.formatForDisplay(payments.last().plannedDate)
        "Planned for $from – $to"
    } else {
        "Planned for ${DateValidation.formatForDisplay(first.plannedDate)}"
    }

internal fun PaymentState.message(): String = when (this) {
    PaymentState.Ready -> ""
    PaymentState.InsufficientFunds ->
        "Not enough money in the wallet. Choose another wallet, change the amount or top it up."
    PaymentState.WalletUnavailable -> "This wallet is unavailable. Choose another one."
    PaymentState.InvalidDate -> "Enter a valid date that is not in the future"
    PaymentState.InvalidAmount -> "Amount must be a positive number"
    PaymentState.NoRate -> "No currency rate for this payment. Add one in Settings or change the date."
    PaymentState.AlreadyDecided -> "Already booked or skipped on another device"
}
