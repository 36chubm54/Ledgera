@file:OptIn(ExperimentalLayoutApi::class)

package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LText
import app.ledgera.localization.regionNumber
import app.ledgera.model.CloudDevice
import app.ledgera.model.RecoveryKeyState
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LedgeraCard
import app.ledgera.ui.SectionCard
import app.ledgera.ui.dialogWidth
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentEpochSeconds

/**
 * Settings card for the cloud account: sign in by an emailed code (or stay without an account),
 * then the account's devices, adding a device by code, signing out and deleting the account.
 */
@Composable
fun AccountSection(viewModel: AccountViewModel, fileActions: SettingsFileActions = NoSettingsFileActions) {
    if (!viewModel.available) {
        SectionCard("Account") {
            LText("Cloud sync works only with the first profile for now. Devices on the same network can sync this one directly.")
        }
        return
    }
    val state by viewModel.state.collectAsState()
    var confirmSignOut by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    var confirmDeleteRecovery by remember { mutableStateOf(false) }
    var deviceToRevoke by remember { mutableStateOf<CloudDevice?>(null) }
    val shortcutController = LocalShortcutController.current
    val dialogOpen = confirmSignOut || confirmDelete || confirmDeleteRecovery || deviceToRevoke != null ||
        state.pendingJoinCode != null || state.newRecoveryKey != null || state.askLedgerKey
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }

    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                LText("Account", style = MaterialTheme.typography.titleMedium)
                LText(
                    "Sign in to sync your devices through the cloud when they are not on one network. The server only keeps encrypted changes: it cannot read your ledger.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            if (state.stage == AccountStage.SIGNED_IN) {
                SignedInContent(
                    state = state,
                    viewModel = viewModel,
                    onSignOut = { confirmSignOut = true },
                    onDelete = { confirmDelete = true },
                    onRevoke = { deviceToRevoke = it },
                    onDeleteRecovery = { confirmDeleteRecovery = true },
                )
            } else {
                LText(
                    "Without an account your data stays on this device. Devices on the same network can still sync directly.",
                    style = MaterialTheme.typography.bodySmall,
                )
                AccountSignInForm(viewModel)
            }
        }
    }

    CloudJoinChoiceDialog(state, viewModel)
    RecoveryKeyDialog(state, viewModel, fileActions)
    if (state.askLedgerKey) {
        RecoveryKeyPrompt(
            title = "The recovery key of the ledger",
            message = "Your ledger is encrypted, so the cloud copy opens with the same recovery key: there is only one to keep. Enter it here.",
            action = "Save",
            busy = state.busy,
            error = state.error,
            onSubmit = viewModel::useLedgerKey,
            onCancel = viewModel::cancelLedgerKey,
        )
    }
    if (confirmDeleteRecovery) {
        ConfirmDeleteDialog(
            title = "Delete the recovery key?",
            message = "The server forgets its copy of the group key, and the key you saved stops working. Devices already in the group keep syncing.",
            confirmLabel = "Delete the key",
            onConfirm = { confirmDeleteRecovery = false; viewModel.deleteRecoveryKey() },
            onDismiss = { confirmDeleteRecovery = false },
        )
    }
    if (confirmSignOut) {
        ConfirmDeleteDialog(
            title = "Sign out of the cloud?",
            message = "This device stops syncing through the cloud. Your data stays on this device, and devices on the same network keep syncing directly.",
            confirmLabel = "Sign out",
            onConfirm = { confirmSignOut = false; viewModel.signOut() },
            onDismiss = { confirmSignOut = false },
        )
    }
    if (confirmDelete) {
        ConfirmDeleteDialog(
            title = "Delete the account?",
            message = "The server forgets the account, its devices and the changes it keeps. Every device is signed out. The data on your devices stays.",
            confirmLabel = "Delete account",
            onConfirm = { confirmDelete = false; viewModel.deleteAccount() },
            onDismiss = { confirmDelete = false },
        )
    }
    deviceToRevoke?.let { device ->
        RevokeDeviceDialog(
            onConfirm = { deviceToRevoke = null; viewModel.revokeDevice(device.id) },
            onDismiss = { deviceToRevoke = null },
        )
    }
}

@Composable
private fun SignedInContent(
    state: AccountUiState,
    viewModel: AccountViewModel,
    onSignOut: () -> Unit,
    onDelete: () -> Unit,
    onRevoke: (CloudDevice) -> Unit,
    onDeleteRecovery: () -> Unit,
) {
    val status = state.status
    LText("Signed in as ${state.email}", style = MaterialTheme.typography.bodyMedium)
    LText(
        when {
            status == null || !status.running -> "Cloud sync starts when sync between devices is on"
            !status.online -> "The cloud server is not reachable: changes wait on this device"
            else -> syncProgressText(status.syncing, status.lastSyncSeconds, currentEpochSeconds())
        },
        style = MaterialTheme.typography.bodySmall,
        color = Ledgera.colors.muted,
    )
    if (state.needsPairing) {
        CloudJoinForm(state, viewModel)
    } else if (status?.running == true) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = viewModel::syncNow, enabled = !state.busy) { LText("Exchange now") }
            TextButton(onClick = viewModel::openPairing, enabled = !state.busy && state.pairing == null) { LText("Add a device") }
        }
    }
    state.pairing?.let { pairing ->
        HorizontalDivider()
        LText("Pairing code", style = MaterialTheme.typography.labelLarge)
        Text(formatPairingCode(pairing.code), fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium, fontSize = 28.sp)
        LText(
            "On the other device sign in to the same account and enter this code. Expires in ${state.pairingSecondsLeft} s",
            style = MaterialTheme.typography.bodySmall,
        )
        TextButton(onClick = viewModel::closePairing) { LText("Cancel") }
    }
    AccountFeedback(state)
    val account = state.account
    if (account != null && account.devices.isNotEmpty()) {
        HorizontalDivider()
        LText("Devices of the account: ${account.devices.size} of ${account.maxDevices}", style = MaterialTheme.typography.labelLarge)
        account.devices.forEach { device ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(device.name.ifBlank { device.id.take(8) }, fontWeight = FontWeight.Medium)
                    LText(
                        if (device.current) "This device" else "Last seen ${formatCloudTime(device.lastSeenSeconds)}",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                }
                // Only a device of the group can give it a new key.
                if (!device.current && !state.needsPairing) {
                    TextButton(onClick = { onRevoke(device) }, enabled = !state.busy) { LText("Revoke") }
                }
            }
        }
        if (account.quotaBytes > 0) {
            LText(
                "Cloud space used: ${megabytes(account.usedBytes)} of ${megabytes(account.quotaBytes)} MB",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
        }
    }
    if (!state.needsPairing && status?.running == true) {
        HorizontalDivider()
        RecoveryKeySection(state, viewModel, onDeleteRecovery)
    }
    HorizontalDivider()
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = onSignOut, enabled = !state.busy) { LText("Sign out") }
        TextButton(onClick = onDelete, enabled = !state.busy) {
            LText("Delete account", color = MaterialTheme.colorScheme.error)
        }
    }
}

/**
 * Email and code fields, shared by the Account card and the first-launch wizard. The server field
 * shows only when this build has no server of its own (beta) or the user opens it.
 */
@Composable
fun AccountSignInForm(viewModel: AccountViewModel) {
    val state by viewModel.state.collectAsState()
    var code by remember { mutableStateOf("") }
    var showServer by remember { mutableStateOf(false) }
    val uriHandler = LocalUriHandler.current
    val localization = LocalAppLocalization.current
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (state.defaultServer.isEmpty() || showServer) {
            OutlinedTextField(
                state.server,
                viewModel::setServer,
                label = { LText("Server address") },
                supportingText = { LText("Your own Ledgera sync server, for example https://sync.example.com") },
                singleLine = true,
                enabled = !state.busy && state.stage == AccountStage.SIGNED_OUT,
                modifier = Modifier.fillMaxWidth().shortcutTextInput(),
            )
        } else {
            TextButton(onClick = { showServer = true }) { LText("Use your own server") }
        }
        val googleUrl = state.googleUrl
        if (googleUrl != null) {
            LText("Finish signing in in the browser that opened. Ledgera waits up to 5 minutes.")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = { runCatching { uriHandler.openUri(googleUrl) } }) { LText("Open the page again") }
                TextButton(onClick = viewModel::cancelGoogleSignIn) { LText("Cancel") }
            }
        } else {
            OutlinedButton(
                onClick = {
                    viewModel.signInWithGoogle(
                        openBrowser = uriHandler::openUri,
                        signedInText = localization.text("You are signed in to Ledgera. You can close this tab."),
                        failedText = localization.text("Signing in to Ledgera did not finish. Go back to the app and try again."),
                    )
                },
                enabled = !state.busy && state.stage == AccountStage.SIGNED_OUT,
                modifier = Modifier.fillMaxWidth(),
            ) { LText("Continue with Google") }
        }
        LText("Or get a sign-in code by email:", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        OutlinedTextField(
            state.email,
            viewModel::setEmail,
            label = { LText("Email") },
            singleLine = true,
            enabled = !state.busy && state.stage == AccountStage.SIGNED_OUT,
            modifier = Modifier.fillMaxWidth().shortcutTextInput(),
        )
        if (state.stage == AccountStage.CODE_SENT) {
            OutlinedTextField(
                code,
                { code = it.filter { ch -> ch.isDigit() }.take(6) },
                label = { LText("Code from the email") },
                supportingText = { LText("The code is valid for 10 minutes") },
                singleLine = true,
                enabled = !state.busy,
                modifier = Modifier.fillMaxWidth().shortcutTextInput(),
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Button(onClick = { viewModel.signIn(code) }, enabled = !state.busy && code.length == 6) {
                    LText(if (state.busy) "Signing in…" else "Sign in")
                }
                TextButton(onClick = viewModel::requestCode, enabled = !state.busy && state.resendInSeconds == 0L) {
                    LText(if (state.resendInSeconds > 0) "Send again in ${state.resendInSeconds} s" else "Send again")
                }
                TextButton(onClick = { code = ""; viewModel.changeEmail() }, enabled = !state.busy) { LText("Change email") }
            }
        } else {
            Button(onClick = viewModel::requestCode, enabled = !state.busy && state.email.isNotBlank()) {
                LText(if (state.busy) "Sending…" else "Send a code")
            }
        }
        LText(
            "Signing in with Apple comes in a later version.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
        AccountFeedback(state)
    }
}

/** On a new device of the account: the code another device of the account shows. */
@Composable
fun CloudJoinForm(state: AccountUiState, viewModel: AccountViewModel) {
    var code by remember { mutableStateOf("") }
    val valid = code.count { it.isLetterOrDigit() } == CLOUD_PAIRING_CODE_LENGTH
    var confirmNewGroup by remember { mutableStateOf(false) }
    val shortcutController = LocalShortcutController.current
    DisposableEffect(confirmNewGroup) {
        if (confirmNewGroup) shortcutController.openModal()
        onDispose { if (confirmNewGroup) shortcutController.closeModal() }
    }
    if (confirmNewGroup) {
        ConfirmDeleteDialog(
            title = "Start a new group?",
            message = "Only if your other devices are lost. They no longer exchange with this one until they join it with a pairing code.",
            confirmLabel = "Start a new group",
            onConfirm = { confirmNewGroup = false; viewModel.startNewGroup() },
            onDismiss = { confirmNewGroup = false },
        )
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LText(
            "Your account already has other devices. On one of them open Settings, choose Add a device in the Account card and enter the code it shows here.",
            style = MaterialTheme.typography.bodySmall,
        )
        OutlinedTextField(
            code,
            { code = it.uppercase().filter { ch -> ch.isLetterOrDigit() || ch == '-' || ch == ' ' }.take(12) },
            label = { LText("Pairing code") },
            singleLine = true,
            enabled = !state.busy,
            modifier = Modifier.fillMaxWidth().shortcutTextInput(),
        )
        Button(onClick = { viewModel.join(code) }, enabled = valid && !state.busy) {
            LText(if (state.busy) "Joining…" else "Join")
        }
        if (state.account?.hasKeyBackup == true) {
            var recoveryKey by remember { mutableStateOf("") }
            LText(
                "No other device at hand? Enter your recovery key instead. The ledger arrives when another device of the account goes online.",
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedTextField(
                recoveryKey,
                { recoveryKey = recoveryKeyInput(it) },
                label = { LText("Recovery key") },
                singleLine = true,
                enabled = !state.busy,
                modifier = Modifier.fillMaxWidth().shortcutTextInput(),
            )
            OutlinedButton(
                onClick = { viewModel.restore(recoveryKey) },
                enabled = recoveryKey.count { it.isLetterOrDigit() } == RECOVERY_KEY_LENGTH && !state.busy,
            ) { LText("Restore with the key") }
        }
        TextButton(onClick = { confirmNewGroup = true }, enabled = !state.busy) { LText("Start a new group") }
    }
}

/**
 * The account's recovery key: a copy of the group key on the server, wrapped with a key the user
 * keeps, so a new device can join when no other device is at hand. [onDelete] is null where
 * deleting is not offered (the first-launch wizard).
 */
@Composable
fun RecoveryKeySection(state: AccountUiState, viewModel: AccountViewModel, onDelete: (() -> Unit)?) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LText("Recovery key", style = MaterialTheme.typography.labelLarge)
        when (state.recoveryKeyState) {
            RecoveryKeyState.SAVED -> {
                LText(
                    if (state.ledgerProtected) {
                        "A recovery key is saved: with it a new device joins without another device at hand. A new key is made on the Data page, for the ledger and the cloud at once."
                    } else {
                        "A recovery key is saved: with it a new device joins without another device at hand. A new key replaces it."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = viewModel::createRecoveryKey, enabled = !state.busy) {
                        LText(if (state.ledgerProtected) "Enter the key again" else "Make a new key")
                    }
                    if (onDelete != null) {
                        TextButton(onClick = onDelete, enabled = !state.busy) {
                            LText("Delete the key", color = MaterialTheme.colorScheme.error)
                        }
                    }
                }
            }
            RecoveryKeyState.STALE -> {
                LText(
                    if (state.ledgerProtected) {
                        "The group has a new key, and the copy in the cloud no longer works. Enter your recovery key to save it again."
                    } else {
                        "The recovery key belongs to an older group key and no longer works: make a new one."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.warning,
                )
                Button(onClick = viewModel::createRecoveryKey, enabled = !state.busy) {
                    LText(if (state.ledgerProtected) "Enter the recovery key" else "Make a new key")
                }
            }
            else -> {
                LText(
                    "A recovery key lets a new device join when no other device of the account is at hand. Write it down or save it to a file.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
                OutlinedButton(onClick = viewModel::createRecoveryKey, enabled = !state.busy) {
                    LText(if (state.ledgerProtected) "Enter the recovery key" else "Create a recovery key")
                }
            }
        }
    }
}

/** A recovery key just made, shown once: copy it, save it to a file, then confirm it is kept. */
@Composable
fun RecoveryKeyDialog(state: AccountUiState, viewModel: AccountViewModel, fileActions: SettingsFileActions) {
    val key = state.newRecoveryKey ?: return
    AlertDialog(
        // Closing by a click outside would lose a key that is never shown again.
        onDismissRequest = {},
        title = { LText("Your recovery key") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                RecoveryKeyContent(
                    key = key,
                    warning = "Anyone with this key and access to your account can read your data.",
                    fileLines = listOf(
                        "Account: ${state.email}",
                        key,
                        "With this key a new device joins your account when no other device is at hand. Anyone with this key and access to your account can read your data: keep it safe.",
                    ),
                    fileActions = fileActions,
                    onSaved = viewModel::recoveryKeySaved,
                )
                state.notice?.let { LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.success) }
                state.error?.let {
                    LErrorText(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                }
            }
        },
        confirmButton = { Button(onClick = viewModel::dismissRecoveryKey) { LText("I saved it") } },
    )
}

/** A key on screen for the only time, with the ways to keep it. [fileLines]: what the file says under its title. */
@Composable
internal fun RecoveryKeyContent(
    key: String,
    warning: String,
    fileLines: List<String>,
    fileActions: SettingsFileActions,
    onSaved: (path: String?, error: String?) -> Unit,
) {
    val localization = LocalAppLocalization.current
    var copied by remember(key) { mutableStateOf(false) }
    SelectionContainer {
        Text(key, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium, fontSize = 22.sp)
    }
    LText(
        "Write it down or save it to a file, and keep it safe. It is shown only once: Ledgera does not keep it.",
        style = MaterialTheme.typography.bodyMedium,
    )
    LText(warning, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = { copied = fileActions.copyText(key) }) { LText(if (copied) "Copied" else "Copy") }
        OutlinedButton(onClick = {
            val text = (listOf("Ledgera recovery key") + fileLines)
                .joinToString("\n\n", postfix = "\n") { if (it == key) it else localization.text(it) }
            runCatching { fileActions.saveRecoveryKey(text) }
                .onSuccess { onSaved(it, null) }
                .onFailure {
                    onSaved(null, (it as? RecoveryKeyPlaceException)?.message ?: "The recovery key could not be saved to the file")
                }
        }) { LText("Save to file") }
    }
}

/** Asks for a whole recovery key. */
@Composable
internal fun RecoveryKeyPrompt(
    title: String,
    message: String,
    action: String,
    busy: Boolean,
    error: String?,
    onSubmit: (String) -> Unit,
    onCancel: () -> Unit,
) {
    var typed by remember { mutableStateOf("") }
    val initialFocus = rememberInitialFocusRequester()
    val submit = { if (!busy && typed.count { it.isLetterOrDigit() } == RECOVERY_KEY_LENGTH) onSubmit(typed) }
    AlertDialog(
        onDismissRequest = { if (!busy) onCancel() },
        title = { LText(title) },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation({ if (!busy) onCancel() }, submit),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                LText(message)
                OutlinedTextField(
                    typed,
                    { typed = recoveryKeyInput(it) },
                    label = { LText("Recovery key") },
                    singleLine = true,
                    // Not disabled: that would take the focus away before the next try.
                    readOnly = busy,
                    modifier = Modifier.focusOnOpen(initialFocus).fillMaxWidth().shortcutTextInput(),
                )
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(onClick = submit, enabled = !busy && typed.count { it.isLetterOrDigit() } == RECOVERY_KEY_LENGTH) {
                LText(if (busy) "Checking…" else action)
            }
        },
        dismissButton = { TextButton(onClick = onCancel, enabled = !busy) { LText("Cancel") } },
    )
}

@Composable
private fun AccountFeedback(state: AccountUiState) {
    if (state.receiving) {
        LText("Receiving the ledger…", style = MaterialTheme.typography.bodySmall)
    }
    if (state.tokenNotStored) {
        LText(
            "Secure storage is unavailable: you will have to sign in again after the app closes.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.warning,
        )
    }
    state.notice?.let { LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.success) }
    (state.error ?: state.status?.lastError?.let { syncErrorText(it, cloud = true) })?.let {
        LErrorText(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
    }
}

/** "Merge or replace" before a device with entries of its own joins the account's group. */
@Composable
fun CloudJoinChoiceDialog(state: AccountUiState, viewModel: AccountViewModel) {
    if (state.pendingJoinCode == null) return
    AlertDialog(
        onDismissRequest = viewModel::cancelJoin,
        title = { LText("This ledger already has entries") },
        text = {
            LText(
                "Merge them with the group's data, so every device gets them, or replace them with the group's data. Before replacing, your entries are saved to a backup file next to the ledger.",
                modifier = Modifier.verticalScroll(rememberScrollState()),
                style = MaterialTheme.typography.bodyMedium,
            )
        },
        confirmButton = {
            // No row around them: the dialog wraps its buttons one by one in a narrow window.
            TextButton(onClick = { viewModel.confirmJoin(replace = true) }) { LText("Replace with the group's data") }
            Button(onClick = { viewModel.confirmJoin(replace = false) }) { LText("Merge") }
        },
        dismissButton = { TextButton(onClick = viewModel::cancelJoin) { LText("Cancel") } },
    )
}

private const val CLOUD_PAIRING_CODE_LENGTH = 10
internal const val RECOVERY_KEY_LENGTH = 24

/** What a recovery key field keeps of the typed or pasted text. */
internal fun recoveryKeyInput(text: String): String =
    text.uppercase().filter { it.isLetterOrDigit() || it == '-' || it == ' ' }.take(36)

internal fun megabytes(bytes: Long): String {
    val tenths = (bytes * 10 + 524_288) / 1_048_576
    return "${tenths / 10}.${tenths % 10}".regionNumber()
}

/** Unix seconds on this computer's clock, in the region's date format. */
internal fun formatCloudTime(seconds: Long): String =
    if (seconds <= 0) "—" else DateValidation.formatMoment(seconds)
