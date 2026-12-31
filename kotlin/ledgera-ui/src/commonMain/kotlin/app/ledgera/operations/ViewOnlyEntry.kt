package app.ledgera.operations

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.window.DialogProperties
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LText
import app.ledgera.model.OperationDraft
import app.ledgera.model.TransferDraft
import app.ledgera.model.WalletOption
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption
import app.ledgera.ui.FormDialog
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.displayDate

/** A line of an entry that is only looked at: the name of a field, a catalog key, and what is in it. */
internal data class EntryFact(val label: String, val value: String)

internal fun operationFacts(draft: OperationDraft, wallets: List<WalletOption>, localization: AppLocalization): List<EntryFact> =
    listOf(
        EntryFact("Type", localization.text(if (draft.type == "income") "Income" else "Expense")),
        EntryFact("Wallet", walletName(draft.walletId, wallets, localization)),
        EntryFact("Date", displayDate(draft.date)),
        EntryFact("Amount", "${draft.amountOriginal} ${draft.currency}"),
        EntryFact("Category", localization.systemName(draft.category)),
        EntryFact("Note", shownNote(draft.note)),
        EntryFact("Tags", draft.tagsText),
    ).filter { it.value.isNotBlank() }

internal fun transferFacts(draft: TransferDraft, wallets: List<WalletOption>, localization: AppLocalization): List<EntryFact> =
    listOf(
        EntryFact("From wallet", walletName(draft.fromWalletId, wallets, localization)),
        EntryFact("To wallet", walletName(draft.toWalletId, wallets, localization)),
        EntryFact("Date", displayDate(draft.date)),
        EntryFact("Amount", "${draft.amount} ${draft.currency}"),
        EntryFact("Note", draft.note),
    ).filter { it.value.isNotBlank() }

private fun walletName(id: Long, wallets: List<WalletOption>, localization: AppLocalization): String =
    wallets.firstOrNull { it.id == id }?.let { localization.systemName(it.name) }.orEmpty()

/** An entry of a profile in the archive. Its form would look as if it could be filled in. */
@Composable
internal fun ViewOnlyEntryDialog(facts: List<EntryFact>, onClose: () -> Unit) {
    FormDialog(
        onDismissRequest = onClose,
        properties = DialogProperties(),
        title = { LText("View only") },
        text = {
            SelectionContainer {
                Column(
                    Modifier.dialogWidth().verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                ) {
                    facts.forEach { fact ->
                        Column(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}) {
                            Caption(fact.label)
                            Text(fact.value, style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { LText("Close") } },
        dismissButton = {},
    )
}
