package app.ledgera.shell

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.dialogWidth
import kotlinx.coroutines.delay

/** An ordinary exit or change of profile takes a moment: no dialog flashes up unless a save holds it. */
private const val CLOSING_DIALOG_DELAY_MILLIS = 300L

/**
 * Covers the window, with any form open in it, while the ledger is handed to an update, gets other
 * protection gives way to another profile
 * or the app waits for a save to end. Forms stay as they are underneath.
 */
@Composable
fun LedgerBusyDialog(activity: LedgerActivity) {
    if (activity == LedgerActivity.Open) return
    var shown by remember(activity) { mutableStateOf(activity != LedgerActivity.Closing && activity != LedgerActivity.Switching) }
    LaunchedEffect(activity) {
        delay(CLOSING_DIALOG_DELAY_MILLIS)
        shown = true
    }
    if (!shown) return
    AlertDialog(
        onDismissRequest = {},
        text = {
            Row(
                Modifier.dialogWidth(LedgeraDialogWidth.confirm),
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CircularProgressIndicator(Modifier.size(24.dp))
                LText(
                    when (activity) {
                        LedgerActivity.PreparingUpdate -> "Preparing the update…"
                        LedgerActivity.ChangingProtection -> "Changing the protection of the ledger. Do not turn off the computer…"
                        LedgerActivity.Switching -> "Opening the profile…"
                        else -> "Finishing what was started…"
                    },
                )
            }
        },
        confirmButton = {},
    )
}
