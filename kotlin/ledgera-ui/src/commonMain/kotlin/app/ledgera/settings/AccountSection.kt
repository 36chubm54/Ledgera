@file:OptIn(ExperimentalLayoutApi::class)

package app.ledgera.settings

import app.ledgera.ui.Expanding
import app.ledgera.ui.LedgerTextField
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LText
import app.ledgera.lock.ProtectionViewModel
import app.ledgera.lock.RecoveryKeyText
import app.ledgera.localization.regionNumber
import app.ledgera.model.CloudDevice
import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.SavedLedger
import app.ledgera.model.SyncErrorCode
import app.ledgera.profiles.DEFAULT_PROFILE_NAME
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
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.RecoveryKeyField
import app.ledgera.ui.SectionCard
import app.ledgera.ui.aboveKeyboard
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.formProperties
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentEpochSeconds

/**
 * Settings card for the cloud account: sign in by an emailed code (or stay without an account),
 * then the account's devices, adding a device by code, signing out and deleting the account.
 */
@Composable
fun AccountSection(
    viewModel: AccountViewModel,
    fileActions: SettingsFileActions,
    /** Asks for the recovery key of the encrypted ledger. */
    protection: ProtectionViewModel? = null,
) {
    val state by viewModel.state.collectAsState()
    var confirmSignOut by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    var confirmErase by remember { mutableStateOf(false) }
    var confirmSeparate by remember { mutableStateOf(false) }
    var confirmDeleteRecovery by remember { mutableStateOf(false) }
    var deviceToRevoke by remember { mutableStateOf<CloudDevice?>(null) }
    val shortcutController = LocalShortcutController.current
    val dialogOpen = confirmSignOut || confirmDelete || confirmDeleteRecovery || deviceToRevoke != null ||
        confirmErase || confirmSeparate || state.joinOpen || state.askJoinMode || state.newRecoveryKey != null ||
        state.askAccountKey || state.restoreOffer != null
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
            if (state.stage == AccountStage.PROFILE_OFF) {
                ProfileOffContent(state, viewModel, onSignOut = { confirmSignOut = true })
            } else if (state.stage == AccountStage.SIGNED_IN) {
                SignedInContent(
                    state = state,
                    viewModel = viewModel,
                    protection = protection,
                    onSignOut = { confirmSignOut = true },
                    onDelete = { confirmDelete = true },
                    onRevoke = { deviceToRevoke = it },
                    onDeleteRecovery = { confirmDeleteRecovery = true },
                    onErase = { confirmErase = true },
                    onSeparate = { confirmSeparate = true },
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

    if (state.joinOpen) CloudJoinDialog(state, viewModel::join, viewModel::cancelLoad, viewModel::closeJoin)
    CloudJoinChoiceDialog(state, viewModel)
    RestoreOfferDialog(state, viewModel)
    RecoveryKeyDialog(state, viewModel, fileActions)
    if (state.askAccountKey) {
        RecoveryKeyPrompt(
            title = "The recovery key of the account",
            message = "One recovery key opens every profile of the account. Enter the one you keep, and it will open this profile too.",
            action = "Save",
            busy = state.busy,
            error = state.error,
            onSubmit = viewModel::useAccountKey,
            onCancel = viewModel::cancelAccountKey,
        )
    }
    if (confirmErase) {
        ConfirmDeleteDialog(
            title = "Erase this profile from the cloud?",
            message = "The server forgets this profile, and the cloud goes off for it on all your devices. The data on the devices stays, and you can turn the cloud on again later.",
            confirmLabel = "Erase from the cloud",
            onConfirm = { confirmErase = false; viewModel.eraseFromCloud() },
            onDismiss = { confirmErase = false },
        )
    }
    if (confirmSeparate) {
        ConfirmDeleteDialog(
            title = "Sync this ledger separately?",
            message = "Choose this when the other device keeps another ledger, not this one. Both stay in the account and never mix. If it is the same ledger, pair the devices with a code instead.",
            confirmLabel = "Sync separately",
            onConfirm = { confirmSeparate = false; viewModel.separateLedger() },
            onDismiss = { confirmSeparate = false },
        )
    }
    if (confirmDeleteRecovery) {
        ConfirmDeleteDialog(
            title = "Delete the recovery key?",
            message = "The server forgets its copies of the group keys, and the key you saved stops working for every profile. Devices already in the group keep syncing.",
            confirmLabel = "Delete the key",
            onConfirm = { confirmDeleteRecovery = false; viewModel.deleteRecoveryKey() },
            onDismiss = { confirmDeleteRecovery = false },
        )
    }
    if (confirmSignOut) {
        ConfirmDeleteDialog(
            title = "Sign out of the cloud?",
            message = "This device stops syncing through the cloud, with all its profiles. Your data stays on this device, and devices on the same network keep syncing directly.",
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
    protection: ProtectionViewModel?,
    onSignOut: () -> Unit,
    onDelete: () -> Unit,
    onRevoke: (CloudDevice) -> Unit,
    onDeleteRecovery: () -> Unit,
    onErase: () -> Unit,
    onSeparate: () -> Unit,
) {
    val status = state.status
    LText("Signed in as ${state.email}", style = MaterialTheme.typography.bodyMedium)
    // Not running with an error: the error below says why.
    if (status?.running == true || state.error == null) {
        LText(
            when {
                status == null || !status.running -> "Cloud sync starts when sync between devices is on"
                !status.online -> "The cloud server is not reachable: changes wait on this device"
                else -> syncProgressText(status.syncing, status.lastSyncSeconds, currentEpochSeconds())
            },
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
    }
    if (state.showsJoinForm) {
        CloudJoinForm(state, viewModel)
    } else if (state.loading != null && !state.joinOpen) {
        CloudLoadRow(state, viewModel)
    } else if (status?.running == true) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = viewModel::syncNow, enabled = !state.busy) { LText("Exchange now") }
            TextButton(onClick = viewModel::openPairing, enabled = !state.busy && state.pairing == null) { LText("Add a device") }
            TextButton(onClick = viewModel::openJoin, enabled = !state.busy && state.pairing == null) { LText("Join a group") }
        }
    }
    state.pairing?.let { pairing ->
        HorizontalDivider()
        LText("Pairing code", style = MaterialTheme.typography.labelLarge)
        Text(formatPairingCode(pairing.code), fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium, fontSize = 28.sp)
        LText(
            "On the other device sign in to the same account, choose Join a group in the Account card and enter this code. Expires in ${state.pairingSecondsLeft} s",
            style = MaterialTheme.typography.bodySmall,
        )
        TextButton(onClick = viewModel::closePairing) { LText("Cancel") }
    }
    AccountFeedback(state)
    if (status?.lastError == SyncErrorCode.STALE_DEVICE && state.canSeparate) {
        TextButton(onClick = onSeparate, enabled = !state.busy) { LText("That device keeps another ledger") }
    }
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
        if (account.devices.size > 1) {
            LText(
                "Signing in does not share the ledger by itself: add each device with a pairing code or the recovery key.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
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
        RecoveryKeySection(state, viewModel, onDeleteRecovery, protection)
        if (account?.hasKeyBackup == true && viewModel.holdsProfiles) RestoreProfilesForm(state, viewModel)
    }
    HorizontalDivider()
    LText("This profile", style = MaterialTheme.typography.labelLarge)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = viewModel::turnOff, enabled = !state.busy) { LText("Turn off the cloud for it") }
        if (!state.needsPairing && status?.running == true) {
            TextButton(onClick = onErase, enabled = !state.busy) {
                LText("Erase from the cloud", color = MaterialTheme.colorScheme.error)
            }
        }
    }
    HorizontalDivider()
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = onSignOut, enabled = !state.busy) { LText("Sign out") }
        TextButton(onClick = onDelete, enabled = !state.busy) {
            LText("Delete account", color = MaterialTheme.colorScheme.error)
        }
    }
}

/** Signed in, but this profile does not use the cloud. */
@Composable
private fun ProfileOffContent(state: AccountUiState, viewModel: AccountViewModel, onSignOut: () -> Unit) {
    LText("Signed in as ${state.email}", style = MaterialTheme.typography.bodyMedium)
    LText(
        "The cloud is off for this profile: it syncs only with devices on the same network.",
        style = MaterialTheme.typography.bodySmall,
        color = Ledgera.colors.muted,
    )
    AccountFeedback(state)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = viewModel::turnOn, enabled = !state.busy) { LText("Turn on the cloud for this profile") }
        OutlinedButton(onClick = onSignOut, enabled = !state.busy) { LText("Sign out") }
    }
}

/** Other profiles of the account that are not on this computer. */
@Composable
private fun RestoreProfilesForm(state: AccountUiState, viewModel: AccountViewModel) {
    var open by remember { mutableStateOf(false) }
    Column {
        Expanding(!open) {
            TextButton(onClick = { open = true }, enabled = !state.busy) { LText("Bring other profiles to this device") }
        }
        Expanding(open, Modifier.fillMaxWidth()) {
            Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) { RestoreKeyFields(state, viewModel) { open = false } }
        }
    }
}

@Composable
private fun RestoreKeyFields(state: AccountUiState, viewModel: AccountViewModel, onCancel: () -> Unit) {
    var recoveryKey by remember { mutableStateOf("") }
    LText(
        "Enter the recovery key to see the profiles of the account and choose which ones to bring here.",
        style = MaterialTheme.typography.bodySmall,
    )
    RecoveryKeyField(recoveryKey, busy = state.busy) { recoveryKey = it }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(
            onClick = { viewModel.restore(recoveryKey) },
            enabled = recoveryKey.length == RecoveryKeyText.LENGTH && !state.busy,
        ) { LText("Show the profiles") }
        TextButton(onClick = onCancel) { LText("Cancel") }
    }
}

/** The profiles a recovery key opened: which of them to bring to this computer. */
@Composable
fun RestoreOfferDialog(state: AccountUiState, viewModel: AccountViewModel) {
    val offer = state.restoreOffer ?: return
    val unnamed = LocalAppLocalization.current.text(DEFAULT_PROFILE_NAME)
    val chosen = remember(offer) { mutableStateListOf<SavedLedger>().apply {
            addAll(if (offer.onlyOne) offer.missing.take(1) else offer.missing)
        }
    }
    AlertDialog(
        onDismissRequest = { if (!state.busy) viewModel.cancelRestore() },
        properties = formProperties(chosen.toSet()),
        title = { LText("Profiles of the account") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            ) {
                if (offer.onlyOne) LText("Choose the profile to open on this device.")
                LText("The entries arrive when another device that has the profile open goes online.")
                offer.ledgers.forEach { ledger ->
                    val here = ledger.ledger in offer.here
                    val label = listOfNotNull(ledger.name.ifBlank { unnamed }, ledger.baseCurrency).joinToString(" · ")
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val described = Modifier.semantics { contentDescription = label }
                        if (offer.onlyOne) {
                            RadioButton(
                                selected = ledger in chosen,
                                onClick = {
                                    chosen.clear()
                                    chosen.add(ledger)
                                },
                                enabled = !here && !state.busy,
                                modifier = described,
                            )
                        } else {
                            Checkbox(
                                checked = ledger in chosen,
                                onCheckedChange = { if (it) chosen.add(ledger) else chosen.remove(ledger) },
                                enabled = !here && !state.busy,
                                modifier = described,
                            )
                        }
                        Column {
                            Text(label)
                            if (here) {
                                LText(
                                    "Already on this device",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = Ledgera.colors.muted,
                                )
                            }
                        }
                    }
                }
                FormErrors(state.error)
            }
        },
        confirmButton = {
            Button(
                onClick = { viewModel.confirmRestore(chosen.toList(), unnamed) },
                enabled = chosen.isNotEmpty() && !state.busy,
            ) { LText(if (state.busy) "Creating the profiles…" else "Bring here") }
        },
        dismissButton = { TextButton(onClick = viewModel::cancelRestore, enabled = !state.busy) { LText("Cancel") } },
    )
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
        val asksServer = state.defaultServer.isEmpty() || showServer
        Column {
            Expanding(!asksServer) { TextButton(onClick = { showServer = true }) { LText("Use your own server") } }
            Expanding(asksServer, Modifier.fillMaxWidth()) {
                LedgerTextField(
                    state.server,
                    viewModel::setServer,
                    label = { LText("Server address") },
                    supportingText = { LText("Your own Ledgera sync server, for example https://sync.example.com") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    enabled = !state.busy && state.stage == AccountStage.SIGNED_OUT,
                    modifier = Modifier.fillMaxWidth().shortcutTextInput(),
                )
            }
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
        LedgerTextField(
            state.email,
            viewModel::setEmail,
            label = { LText("Email") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = {
                defaultKeyboardAction(ImeAction.Done)
                if (state.email.isNotBlank()) viewModel.requestCode()
            }),
            enabled = !state.busy && state.stage == AccountStage.SIGNED_OUT,
            modifier = Modifier.fillMaxWidth().shortcutTextInput(),
        )
        if (state.stage == AccountStage.CODE_SENT) {
            LedgerTextField(
                code,
                { code = it.filter { ch -> ch.isDigit() }.take(6) },
                label = { LText("Code from the email") },
                supportingText = { LText("The code is valid for 10 minutes") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = {
                    defaultKeyboardAction(ImeAction.Done)
                    if (code.length == 6) viewModel.signIn(code)
                }),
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

/** In place of the button that began it: how far the ledger of the group is. */
@Composable
private fun CloudLoadRow(state: AccountUiState, viewModel: AccountViewModel) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = {}, enabled = false, colors = progressButtonColors(true)) { LText(loadingText(state.loading?.percent)) }
        CancelLoadButton(state.cancelling, viewModel::cancelLoad)
    }
}

/** On a new device of the account: the code another device of the account shows. */
@Composable
fun CloudJoinForm(state: AccountUiState, viewModel: AccountViewModel) {
    var code by remember { mutableStateOf("") }
    val valid = isWholePairingCode(code)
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
        PairingCodeField(code, busy = state.busy) { code = it }
        if (state.loading != null) {
            CloudLoadRow(state, viewModel)
        } else {
            Button(onClick = { viewModel.join(code) }, enabled = valid && !state.busy) {
                LText(if (state.busy) "Joining…" else "Join")
            }
        }
        if (state.account?.hasKeyBackup == true) {
            var recoveryKey by remember { mutableStateOf("") }
            LText(
                "No other device at hand? Enter your recovery key instead. The ledger arrives when another device of the account goes online.",
                style = MaterialTheme.typography.bodySmall,
            )
            RecoveryKeyField(recoveryKey, busy = state.busy) { recoveryKey = it }
            OutlinedButton(
                onClick = { viewModel.restore(recoveryKey) },
                enabled = recoveryKey.length == RecoveryKeyText.LENGTH && !state.busy,
            ) { LText("Restore with the key") }
        }
        TextButton(onClick = { confirmNewGroup = true }, enabled = !state.busy) { LText("Start a new group") }
    }
}

/**
 * The account's recovery key: a copy of the group key on the server, wrapped with a key the user
 * keeps, so a new device can join when no other device is at hand. [onDelete] is null where
 * deleting is not offered, and [protection] where the key of an encrypted ledger cannot be asked for
 * (the first-launch wizard).
 */
@Composable
fun RecoveryKeySection(
    state: AccountUiState,
    viewModel: AccountViewModel,
    onDelete: (() -> Unit)?,
    protection: ProtectionViewModel? = null,
) {
    // A person has one recovery key: with an encrypted ledger its own is asked for.
    val enterOrCreate = if (state.hasLedgerKey) protection?.let { it::oneKey } ?: {} else viewModel::createRecoveryKey
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LText("Recovery key", style = MaterialTheme.typography.labelLarge)
        if (state.hasLedgerKey && protection == null) {
            LText(
                "Your ledger is encrypted and has a recovery key. Later, in Settings, on the Synchronization page, enter it to open the cloud copy with it too.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
            return@Column
        }
        if (protection != null && KeyMatchWarning(protection, enabled = !state.busy)) return@Column
        if (state.keyWithoutThisProfile && !state.hasLedgerKey) {
            LText(
                "The recovery key of your account does not open this profile yet. Enter it, or make a new one for all profiles.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.warning,
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = viewModel::askAccountKey, enabled = !state.busy) { LText("Enter the recovery key") }
                TextButton(onClick = viewModel::createRecoveryKey, enabled = !state.busy) { LText("Make a new key") }
            }
            return@Column
        }
        when (state.recoveryKeyState) {
            RecoveryKeyState.SAVED -> {
                LText(
                    when {
                        state.ledgerProtected ->
                            "A recovery key is saved: with it a new device joins without another device at hand. A new key is made on the Data page, for the ledger and the cloud at once."
                        state.otherProtected ->
                            "A recovery key is saved: with it a new device joins without another device at hand. It also opens your encrypted profile: a new key is made there, on the Data page."
                        else ->
                            "A recovery key is saved: with it a new device joins without another device at hand. A new key replaces it."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = enterOrCreate, enabled = !state.busy) {
                        LText(if (state.hasLedgerKey) "Enter the key again" else "Make a new key")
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
                    if (state.hasLedgerKey) {
                        "The group has a new key, and the copy in the cloud no longer works. Enter your recovery key to save it again."
                    } else {
                        "The recovery key belongs to an older group key and no longer works: make a new one."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.warning,
                )
                Button(onClick = enterOrCreate, enabled = !state.busy) {
                    LText(if (state.hasLedgerKey) "Enter the recovery key" else "Make a new key")
                }
            }
            else -> {
                LText(
                    if (state.hasLedgerKey) {
                        "A recovery key lets a new device join when no other device of the account is at hand. You have one already, for the encrypted ledger: enter it, and it opens the cloud copy too."
                    } else {
                        "A recovery key lets a new device join when no other device of the account is at hand. Write it down or save it to a file."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
                OutlinedButton(onClick = enterOrCreate, enabled = !state.busy) {
                    LText(if (state.hasLedgerKey) "Enter the recovery key" else "Create a recovery key")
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
        OutlinedButton(onClick = {
            copied = fileActions.copySecret(key)
            if (!copied) onSaved(null, "The recovery key could not be copied")
        }) { LText(if (copied) "Copied" else "Copy") }
        OutlinedButton(onClick = {
            val text = (listOf("Ledgera recovery key") + fileLines)
                .joinToString("\n\n", postfix = "\n") { if (it == key) it else localization.text(it) }
            fileActions.saveRecoveryKey(text) { result ->
                result
                    .onSuccess { onSaved(it, null) }
                    .onFailure {
                        onSaved(null, (it as? RecoveryKeyPlaceException)?.message ?: "The recovery key could not be saved to the file")
                    }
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
    val submit = { if (!busy && typed.length == RecoveryKeyText.LENGTH) onSubmit(typed) }
    AlertDialog(
        onDismissRequest = { if (!busy) onCancel() },
        properties = formProperties(typed),
        title = { LText(title) },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation({ if (!busy) onCancel() }, submit),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                LText(message)
                RecoveryKeyField(typed, busy, Modifier.focusOnOpen(initialFocus)) { typed = it }
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(onClick = submit, enabled = !busy && typed.length == RecoveryKeyText.LENGTH) {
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

@Composable
private fun PairingCodeField(code: String, busy: Boolean, modifier: Modifier = Modifier, onChange: (String) -> Unit) {
    LedgerTextField(
        code,
        { onChange(it.uppercase().filter { ch -> ch.isLetterOrDigit() || ch == '-' || ch == ' ' }.take(12)) },
        label = { LText("Pairing code") },
        singleLine = true,
        enabled = !busy,
        modifier = modifier.fillMaxWidth().shortcutTextInput(),
    )
}

private fun isWholePairingCode(code: String) = code.count { it.isLetterOrDigit() } == CLOUD_PAIRING_CODE_LENGTH

/** The code of another device of the account, for a device that is in a group already. */
@Composable
internal fun CloudJoinDialog(state: AccountUiState, onJoin: (String) -> Unit, onCancelLoad: () -> Unit, onDismiss: () -> Unit) {
    val busy = state.busy
    val loading = state.loading
    var code by remember { mutableStateOf("") }
    val initialFocus = rememberInitialFocusRequester()
    val dismiss = { if (!busy) onDismiss() }
    val submit = { if (!busy && isWholePairingCode(code)) onJoin(code) }
    AlertDialog(
        onDismissRequest = dismiss,
        modifier = Modifier.aboveKeyboard(),
        properties = formProperties(code).aboveKeyboard(),
        title = { LText("Join a group") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(dismiss, submit),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            ) {
                LText(
                    "On the other device open Settings, choose Add a device in the Account card and enter the code it shows here.",
                    style = MaterialTheme.typography.bodySmall,
                )
                PairingCodeField(code, busy, Modifier.focusOnOpen(initialFocus)) { code = it }
                LText(
                    "This profile will sync with that group. Devices it synced with before stay in the old group until they join the new one.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
                FormErrors(state.error)
            }
        },
        confirmButton = {
            Button(onClick = submit, enabled = !busy && isWholePairingCode(code), colors = progressButtonColors(loading != null)) {
                LText(
                    when {
                        loading != null -> loadingText(loading.percent)
                        busy -> "Joining…"
                        else -> "Join"
                    },
                )
            }
        },
        dismissButton = {
            if (loading != null) {
                CancelLoadButton(state.cancelling, onCancelLoad)
            } else {
                TextButton(onClick = onDismiss, enabled = !busy) { LText("Cancel") }
            }
        },
    )
}

/** "Merge or replace" before a device with entries of its own joins the account's group. */
@Composable
fun CloudJoinChoiceDialog(state: AccountUiState, viewModel: AccountViewModel) {
    if (!state.askJoinMode) return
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

internal fun megabytes(bytes: Long): String {
    val tenths = (bytes * 10 + 524_288) / 1_048_576
    return "${tenths / 10}.${tenths % 10}".regionNumber()
}

/** Unix seconds on this computer's clock, in the region's date format. */
internal fun formatCloudTime(seconds: Long): String =
    if (seconds <= 0) "—" else DateValidation.formatMoment(seconds)
