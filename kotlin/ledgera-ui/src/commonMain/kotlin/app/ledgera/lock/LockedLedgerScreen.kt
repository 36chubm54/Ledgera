package app.ledgera.lock

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import app.ledgera.localization.LText
import app.ledgera.settings.BackupSecretDialog
import app.ledgera.settings.RECOVERY_KEY_LENGTH
import app.ledgera.settings.recoveryKeyInput
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.rememberShortcutController
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.FormErrors
import app.ledgera.ui.SectionCard
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.dialogWidth

/** Takes the place of the app while the ledger is encrypted and its key is not at hand. */
@Composable
fun LockedLedgerScreen(
    viewModel: LockedLedgerViewModel,
    /** Ways out that lead to another ledger. */
    others: @Composable () -> Unit = {},
    pickBackup: () -> String?,
) {
    // This screen stands outside the app shell, whose controller the form fields rely on.
    ProvideShortcutController(rememberShortcutController()) { LockedLedgerContent(viewModel, others, pickBackup) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LockedLedgerContent(viewModel: LockedLedgerViewModel, others: @Composable () -> Unit, pickBackup: () -> String?) {
    val state by viewModel.state.collectAsState()
    var recoveryKey by remember { mutableStateOf("") }
    var confirmNew by remember { mutableStateOf(false) }
    val complete = recoveryKey.count { it.isLetterOrDigit() } == RECOVERY_KEY_LENGTH

    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(LedgeraSpacing.xl).widthIn(max = LedgeraDialogWidth.wide),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xl),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                LText("The ledger is locked", style = MaterialTheme.typography.headlineSmall)
                LText(
                    if (state.storeFailed) {
                        "This ledger is encrypted, and the system password store that keeps its key did not answer. Unlock the store and try again."
                    } else {
                        "This ledger is encrypted, and its key is not in the system password store of this computer."
                    },
                    color = Ledgera.colors.muted,
                )
            }
            if (state.storeFailed) {
                Button(onClick = viewModel::tryAgain, enabled = !state.busy) { LText("Try again") }
            }
            FormErrors(state.error)
            SectionCard("Unlock with the recovery key") {
                if (state.recoverable) {
                    val unlock = { if (complete && !state.busy) viewModel.recover(recoveryKey) }
                    OutlinedTextField(
                        recoveryKey,
                        { recoveryKey = recoveryKeyInput(it) },
                        label = { LText("Recovery key") },
                        singleLine = true,
                        enabled = !state.busy,
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { unlock() }),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Button(onClick = unlock, enabled = complete && !state.busy) {
                        LText(if (state.unlocking) "Unlocking…" else "Unlock")
                    }
                } else {
                    LText("The recovery key cannot help: the key file (.key) that belongs next to the ledger is missing or damaged. If you have a copy of it, put it back and try again.")
                    if (!state.storeFailed) {
                        OutlinedButton(onClick = viewModel::tryAgain, enabled = !state.busy) { LText("Try again") }
                    }
                }
            }
            others()
            // A ledger of the archive is not replaced by another one.
            WhenEditable {
                SectionCard("Continue without the key") {
                    LText("The locked ledger is not deleted: it stays in the same folder under another name. Sync is turned off for the new one, and you will have to sign in to your account again.")
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    ) {
                        OutlinedButton(
                            onClick = { pickBackup()?.trim()?.takeIf { it.isNotEmpty() }?.let(viewModel::restore) },
                            enabled = !state.busy,
                        ) { LText("Restore from backup") }
                        OutlinedButton(onClick = { confirmNew = true }, enabled = !state.busy) { LText("Start a new ledger") }
                    }
                }
            }
        }
    }
    state.protectedBackup?.let { backup ->
        BackupSecretDialog(
            busy = state.busy,
            error = state.backupError,
            onSubmit = { viewModel.restore(backup, it) },
            onCancel = viewModel::cancelRestore,
        )
    }
    if (confirmNew) {
        AlertDialog(
            onDismissRequest = { confirmNew = false },
            title = { LText("Start a new ledger?") },
            text = {
                LText(
                    "It will be empty. The locked ledger stays in the same folder under another name.",
                    modifier = Modifier.dialogWidth(LedgeraDialogWidth.confirm),
                )
            },
            confirmButton = {
                Button(onClick = { confirmNew = false; viewModel.startNew() }) { LText("Start a new ledger") }
            },
            dismissButton = { TextButton(onClick = { confirmNew = false }) { LText("Cancel") } },
        )
    }
}
