@file:OptIn(ExperimentalLayoutApi::class)

package app.ledgera.settings

import androidx.compose.ui.window.DialogProperties
import app.ledgera.ui.LedgerTextField
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.ledgera.localization.LText
import app.ledgera.lock.ProtectionDialog
import app.ledgera.lock.ProtectionUiState
import app.ledgera.lock.ProtectionViewModel
import app.ledgera.lock.RecoveryKeyMatch
import app.ledgera.lock.RecoveryKeyText
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.FormErrors
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.SectionCard
import app.ledgera.ui.aboveKeyboard
import app.ledgera.ui.dialogWidth

/** Settings card for the encryption of the ledger file. */
@Composable
internal fun ProtectionSection(viewModel: ProtectionViewModel, fileActions: SettingsFileActions) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val dialogOpen = state.dialog != null && state.dialog != ProtectionDialog.OneKey
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }
    SectionCard("Ledger protection") {
        if (state.keyFileLost) {
            LText("The ledger file is encrypted. It opens by itself on this device only.")
            LText(
                "The key file next to the ledger is missing or damaged, so your recovery key does not open it any more. Make a new key: without it the ledger is lost together with this device.",
                color = Ledgera.colors.warning,
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                Button(onClick = viewModel::renew) { LText("Make a new key") }
                TextButton(onClick = viewModel::disable) {
                    LText("Turn off encryption", color = MaterialTheme.colorScheme.error)
                }
            }
        } else if (state.encrypted) {
            LText("The ledger file is encrypted. It opens by itself on this device, and anywhere else with your recovery key.")
            if (state.reminder) {
                LText(
                    "Do you still have the recovery key? Without it the ledger is lost together with this device.",
                    color = Ledgera.colors.warning,
                )
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                OutlinedButton(onClick = viewModel::check) { LText("Check the recovery key") }
                if (state.reminder) TextButton(onClick = viewModel::remindNoMore) { LText("Do not remind") }
                TextButton(onClick = viewModel::renew) { LText("Make a new key") }
                TextButton(onClick = viewModel::disable) {
                    LText("Turn off encryption", color = MaterialTheme.colorScheme.error)
                }
            }
        } else {
            LText("The ledger file is not encrypted: anyone who copies it can read it.")
            if (!state.storeAvailable) {
                LText(
                    noKeyStore(),
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.warning,
                )
            }
            Button(onClick = viewModel::enable, enabled = state.storeAvailable) { LText("Protect the ledger") }
        }
        if (state.encrypted) KeyMatchWarning(viewModel, enabled = !state.busy)
        if (state.dialog == null) ProtectionFeedback(state)
    }
    when (val dialog = state.dialog) {
        // Asked for on another page too.
        null, ProtectionDialog.OneKey -> Unit
        is ProtectionDialog.About -> AboutDialog(dialog.renew, state, viewModel)
        ProtectionDialog.AboutShared -> SharedKeyDialog(state, viewModel)
        is ProtectionDialog.NewKey -> NewKeyDialog(dialog, state, viewModel, fileActions)
        ProtectionDialog.CloudKey -> RecoveryKeyPrompt(
            title = "Enter your recovery key",
            message = "Your account already has a recovery key. The ledger will open with the same one, so there is only one to keep. Enter it whole.",
            action = "Encrypt",
            busy = state.busy,
            error = state.error,
            onSubmit = viewModel::useCloudKey,
            onCancel = viewModel::close,
        )
        ProtectionDialog.Check -> RecoveryKeyPrompt(
            title = "Check the recovery key",
            message = "Enter the key you saved. Nothing changes: Ledgera only tells you whether it opens this ledger and, if you are signed in, its copy in the cloud.",
            action = "Check",
            busy = state.busy,
            error = state.error,
            onSubmit = viewModel::checkKey,
            onCancel = viewModel::close,
        )
        ProtectionDialog.Disable -> ConfirmDeleteDialog(
            title = "Turn off encryption?",
            message = "Anyone who copies the ledger file will be able to read it. Protected copies made so far stay protected and open with the recovery key, so keep it.",
            confirmLabel = "Turn off encryption",
            onConfirm = viewModel::confirmDisable,
            onDismiss = viewModel::close,
        )
    }
}

/** Says when the ledger and the cloud may have different recovery keys. Returns false when there is nothing to say. */
@Composable
internal fun KeyMatchWarning(viewModel: ProtectionViewModel, enabled: Boolean): Boolean {
    val match by viewModel.keyMatch.collectAsState()
    val warning = match.warning ?: return false
    LText(warning, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.warning)
    if (match.needsKey) Button(onClick = viewModel::oneKey, enabled = enabled) { LText("Enter the recovery key") }
    if (match == RecoveryKeyMatch.NEW_KEY_UNUSED) TextButton(onClick = viewModel::newKeyUnusedRead) { LText("Got it") }
    return true
}

/** Asks for the recovery key that is to open both the ledger and the cloud, over whatever page asked. */
@Composable
internal fun OneRecoveryKeyDialog(viewModel: ProtectionViewModel) {
    val state by viewModel.state.collectAsState()
    if (state.dialog != ProtectionDialog.OneKey) return
    val shortcutController = LocalShortcutController.current
    DisposableEffect(Unit) {
        shortcutController.openModal()
        onDispose { shortcutController.closeModal() }
    }
    RecoveryKeyPrompt(
        title = "One recovery key for everything",
        message = "Enter the key you keep. Ledgera finds out what it opens, the encrypted ledger or the copy in the cloud, and moves the other one to it. If it opens neither, nothing changes.",
        action = "Use this key",
        busy = state.busy,
        error = state.error,
        onSubmit = viewModel::useOneKey,
        onCancel = viewModel::close,
    )
}

@Composable
private fun ProtectionFeedback(state: ProtectionUiState) {
    state.notice?.let { LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.success) }
    FormErrors(state.error)
}

// A phone keeps the ledger where only Ledgera reaches it and the key in the Android Keystore, so
// what is said of disks, accounts and password stores is only for a computer.

internal fun encryptionPromise(folderInReach: Boolean = LedgerFolderInReach): String =
    if (folderInReach) {
        "The ledger file will be encrypted. Someone who takes the device, the disk or a copy of the file cannot read it."
    } else {
        "The ledger file will be encrypted. Someone who takes the device or a copy of the file cannot read it."
    }

internal fun noKeyStore(folderInReach: Boolean = LedgerFolderInReach): String =
    if (folderInReach) {
        "Encryption needs a system password store to keep the key, and this system has none. On Linux install the secret-tool program (package libsecret-tools) and a keyring, then restart Ledgera."
    } else {
        "Encryption needs the secure storage of Android to keep the key, and it does not answer. Restart the device and try again."
    }

internal fun whatStaysReadable(folderInReach: Boolean = LedgerFolderInReach): List<String> = listOf(
    if (folderInReach) {
        "• This does not protect from someone at your unlocked device or a harmful program running under your account."
    } else {
        "• This does not protect from someone who holds your unlocked device or a harmful app that has taken full control of it."
    },
    if (folderInReach) {
        "• The old open file: on an SSD its traces may be recoverable for a while."
    } else {
        "• The old open file: its traces may stay in the storage of the device for a while. Other apps cannot reach them."
    },
    "• Other devices of your sync group: protect the ledger on each of them.",
    "• Copies you saved to other folders before: delete them yourself.",
)

/** What encryption does not do; said before every way of turning it on. */
@Composable
private fun WhatStaysReadable() {
    LText("Keep in mind", style = MaterialTheme.typography.titleSmall)
    whatStaysReadable().forEach { LText(it) }
}

@Composable
private fun AboutDialog(renew: Boolean, state: ProtectionUiState, viewModel: ProtectionViewModel) {
    val next = { if (!state.busy) viewModel.next() }
    AlertDialog(
        onDismissRequest = viewModel::close,
        title = { LText(if (renew) "Make a new recovery key?" else "Protect the ledger") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(viewModel::close, next),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (renew) {
                    LText("Do this when someone else may have seen the key. The ledger is encrypted anew, and the old key no longer opens it.")
                    LText("Copies made before still open with the old key: keep it for them, or delete them.")
                } else {
                    LText(encryptionPromise())
                    WhatStaysReadable()
                    LText("You will get a recovery key. If you lose both it and this device, nobody can open the ledger.")
                }
                FormErrors(state.error)
            }
        },
        confirmButton = { Button(onClick = next, enabled = !state.busy) { LText("Next") } },
        dismissButton = { TextButton(onClick = viewModel::close, enabled = !state.busy) { LText("Cancel") } },
    )
}

@Composable
private fun SharedKeyDialog(state: ProtectionUiState, viewModel: ProtectionViewModel) {
    val encrypt = { if (!state.busy) viewModel.encryptAsOthers() }
    AlertDialog(
        onDismissRequest = viewModel::close,
        title = { LText("Protect the ledger") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(viewModel::close, encrypt),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                LText(encryptionPromise())
                WhatStaysReadable()
                LText("Your other profile is encrypted already. This one will open with the same recovery key, so there is nothing new to keep.")
            }
        },
        confirmButton = { Button(onClick = encrypt, enabled = !state.busy) { LText("Encrypt") } },
        dismissButton = { TextButton(onClick = viewModel::close) { LText("Cancel") } },
    )
}

@Composable
private fun NewKeyDialog(
    dialog: ProtectionDialog.NewKey,
    state: ProtectionUiState,
    viewModel: ProtectionViewModel,
    fileActions: SettingsFileActions,
) {
    var typed by remember(dialog) { mutableStateOf("") }
    val complete = typed.length == RecoveryKeyText.GROUP && !state.busy
    val confirm = { if (complete) viewModel.confirmNewKey(typed) }
    AlertDialog(
        // Closing by a click outside would lose a key that is never shown again.
        onDismissRequest = {},
        modifier = Modifier.aboveKeyboard(),
        properties = DialogProperties().aboveKeyboard(),
        title = { LText("Your recovery key") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(viewModel::close, confirm),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                RecoveryKeyContent(
                    key = dialog.key,
                    warning = "Anyone with this key and a copy of the ledger can read it.",
                    fileLines = listOf(
                        dialog.key,
                        "This key opens your encrypted Ledgera ledger and its protected copies when the device that made them is not at hand. Anyone with this key and a copy of the ledger can read it: keep it safe.",
                    ),
                    fileActions = fileActions,
                    onSaved = viewModel::keySaved,
                )
                LText("To make sure you have it, type group ${dialog.group} of the key.")
                LedgerTextField(
                    typed,
                    { text -> typed = RecoveryKeyText.input(text, RecoveryKeyText.GROUP) },
                    label = { LText("Four characters") },
                    singleLine = true,
                    enabled = !state.busy,
                    modifier = Modifier.fillMaxWidth().shortcutTextInput(),
                )
                ProtectionFeedback(state)
            }
        },
        confirmButton = {
            Button(onClick = confirm, enabled = complete) { LText(if (dialog.renew) "Replace the key" else "Encrypt") }
        },
        dismissButton = { TextButton(onClick = viewModel::close, enabled = !state.busy) { LText("Cancel") } },
    )
}
