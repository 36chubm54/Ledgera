@file:OptIn(ExperimentalLayoutApi::class)

package app.ledgera.settings

import app.ledgera.ui.Expanding
import androidx.compose.ui.draw.clip
import app.ledgera.ui.LedgerTextField
import androidx.compose.ui.text.style.TextOverflow
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.FormDialog
import app.ledgera.ui.SwitchLine
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.SoftwareKeyboardController
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncLoading
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncReach
import app.ledgera.model.SyncTableCount
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.ui.formProperties
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentEpochSeconds
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.AdaptiveRow
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.FormErrors
import app.ledgera.validation.epochSecondsOf
import app.ledgera.ui.LedgeraCard

/** Settings card for local-network sync between this user's devices. */
@Composable
fun SyncSection(viewModel: SyncViewModel) {
    val current by viewModel.state.collectAsState()
    val pairing by viewModel.pairing.collectAsState()
    // Nothing here may switch sync off or leave the group while a ledger is on its way.
    val state = if (pairing.transferring) current.copy(busy = true) else current
    var joinTarget by remember { mutableStateOf<SyncNearbyDevice?>(null) }
    var showJoinDialog by remember { mutableStateOf(false) }
    // The notice of the join before would close the window at once.
    val openJoin = { device: SyncNearbyDevice? -> viewModel.clearFeedback(); joinTarget = device; showJoinDialog = true }
    var confirmLeave by remember { mutableStateOf(false) }
    var confirmBulk by remember { mutableStateOf<BulkReplaced?>(null) }
    var peerToRevoke by remember { mutableStateOf<SyncPeer?>(null) }
    DisposableEffect(viewModel) {
        viewModel.beginSearch()
        onDispose { viewModel.endSearch() }
    }
    val shortcutController = app.ledgera.shortcuts.LocalShortcutController.current
    val dialogOpen = showJoinDialog || confirmLeave || peerToRevoke != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }

    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            SwitchLine(state.enabled, { if (it) viewModel.enable() else viewModel.disable() }, enabled = !state.busy) {
                LText("Sync between devices", style = MaterialTheme.typography.titleMedium)
                LText(
                    "Devices on the same network exchange changes directly, without a cloud. Data is encrypted with the group key.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            // Above the details: they push it out of sight once a device is paired.
            state.notice?.let { LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.success) }
            state.unfinished?.let { UnfinishedLoadRow(it, state, onRetry = viewModel::retryLoad, onCancel = viewModel::cancelLoad) }
            val status = state.status
            if (state.enabled || state.searching) {
                NearbyDevices(state, pairing, onConnect = viewModel::connect, onCancelLoad = viewModel::cancelLoad)
            }
            if (state.searching) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = viewModel::openPairing, enabled = !state.busy && state.pairing == null) { LText("Add a device") }
                    TextButton(onClick = { openJoin(null) }, enabled = !state.busy) { LText("Join a group") }
                }
            }
            if (state.enabled && status != null) {
                LText("This device: ${status.deviceName}", style = MaterialTheme.typography.bodySmall)
                if (status.fingerprint.isNotBlank()) {
                    LText("Certificate fingerprint: ${status.fingerprint}", style = MaterialTheme.typography.bodySmall)
                }
                LText(
                    syncPortText(status.port),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (status.port == DEFAULT_SYNC_PORT.toLong()) Color.Unspecified else Ledgera.colors.warning,
                )
                LText(
                    when {
                        state.peers.isNotEmpty() -> "Paired devices: ${state.peers.size}"
                        else -> "No paired devices yet"
                    },
                    style = MaterialTheme.typography.bodySmall,
                )
                if (!status.discoveryActive) {
                    LText(
                        "Nearby devices cannot be found automatically on this network. Enter the address of the other device.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.warning,
                    )
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = viewModel::exchangeAll, enabled = !state.busy && state.peers.isNotEmpty()) {
                        LText("Exchange with all devices")
                    }
                    TextButton(onClick = viewModel::openPairing, enabled = !state.busy && state.pairing == null) { LText("Add a device") }
                    TextButton(onClick = { openJoin(null) }, enabled = !state.busy) { LText("Join a group") }
                }
                if (state.peers.isNotEmpty()) {
                    SwitchLine(state.autoSync, viewModel::setAutoSync, enabled = !state.busy) {
                        LText("Sync automatically", style = MaterialTheme.typography.bodyMedium)
                        LText(
                            syncProgressText(status.syncing, status.lastSyncSeconds, currentEpochSeconds(), status.syncingLeft),
                            style = MaterialTheme.typography.bodySmall,
                            color = Ledgera.colors.muted,
                        )
                    }
                    LText(
                        "Receives changes from your devices and sends yours to them. Devices on one network also exchange on their own.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                    val waiting = state.peers.mapNotNull { it.pending }.maxOrNull() ?: 0
                    if (waiting > 0) {
                        LText("Waiting to be sent: $waiting", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.warning)
                    }
                    syncPendingText(status.pendingChanges, status.pendingClockAhead)?.let {
                        LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.warning)
                    }
                }
                state.pairing?.let { pairing ->
                    HorizontalDivider()
                    LText("Pairing code", style = MaterialTheme.typography.labelLarge)
                    Text(
                        formatPairingCode(pairing.code),
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Medium,
                        fontSize = 28.sp,
                    )
                    LText(
                        "On the other device choose Join a group and enter this code. Expires in ${state.pairingSecondsLeft} s",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    if (pairing.fingerprint.isNotBlank()) {
                        LText(
                            "Fingerprint of this device: ${pairing.fingerprint}. The other device shows the same one after joining.",
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    TextButton(onClick = viewModel::closePairing) { LText("Cancel") }
                }
            } else if (state.enabled) {
                LText("Starting sync…", style = MaterialTheme.typography.bodySmall)
            }
            if (state.keyLost) {
                LErrorText(KEY_LOST_MESSAGE, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
            }
            if (state.keyNotStored) {
                LText(
                    "Secure storage is unavailable: pairing will be lost when the app closes.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.warning,
                )
            }
            state.joinedFingerprint?.let { (name, fingerprint) ->
                LText(
                    "Fingerprint of $name: $fingerprint. It must match the fingerprint shown next to the code on that device; if not, leave the group and pair again.",
                    style = MaterialTheme.typography.bodySmall,
                )
                TextButton(onClick = viewModel::dismissJoinedFingerprint) { LText("Fingerprints match") }
            }
            (state.error ?: status?.lastError?.takeUnless { state.keyLost || state.unfinished != null && state.needsUpdate != null }?.let(::syncErrorText))?.let {
                LErrorText(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
            }

            if (showFirewallHint(state, currentEpochSeconds())) {
                LText(
                    "Not seeing your other devices? They have to be on the same network. On a computer, allow Ledgera through the firewall on private networks: UDP port 53318 and TCP port ${status?.port ?: DEFAULT_SYNC_PORT}.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }

            if (state.enabled && state.peers.isNotEmpty()) {
                HorizontalDivider()
                LText("Paired devices", style = MaterialTheme.typography.labelLarge)
                state.peers.forEach { peer ->
                    val result = state.lastResults.firstOrNull { it.deviceId == peer.deviceId }
                    PeerRow(
                        peer = peer,
                        error = result?.error,
                        busy = state.busy,
                        onExchange = { viewModel.exchangeWith(peer.deviceId) },
                        onRevoke = { peerToRevoke = peer },
                    )
                }
            }
            if (state.enabled && state.conflicts.isNotEmpty()) {
                HorizontalDivider()
                ReplacedEdits(
                    conflicts = state.conflicts,
                    total = state.conflictTotal,
                    busy = state.busy,
                    onRestore = viewModel::restoreConflict,
                    onDismiss = viewModel::dismissConflict,
                    onRestoreAll = { confirmBulk = BulkReplaced.Restore },
                    onDismissAll = { confirmBulk = BulkReplaced.Keep },
                )
            }
            if (state.inGroup) {
                TextButton(onClick = { confirmLeave = true }, enabled = !state.busy) { LText("Leave the sync group") }
            }
        }
    }

    OutgoingAskDialog(viewModel, onByCode = openJoin)
    if (showJoinDialog) {
        JoinSyncGroupDialog(
            device = joinTarget,
            busy = state.busy,
            loading = state.loading,
            cancelling = state.cancelling,
            onCancelLoad = viewModel::cancelLoad,
            error = state.error,
            onJoin = { address, code -> viewModel.join(address, code) },
            onDismiss = { showJoinDialog = false; joinTarget = null; viewModel.clearFeedback() },
        )
        // Close the dialog once the join has succeeded.
        LaunchedEffect(state.busy, state.notice) {
            // Not the collected state: it may still hold the notice cleared when the window opened.
            val notice = viewModel.state.value.notice
            if (!state.busy && notice != null && (notice.startsWith("Joined the group") || notice.startsWith("Connected to") || notice == LOAD_CANCELLED_NOTICE)) {
                showJoinDialog = false
                joinTarget = null
            }
        }
    }
    state.pendingJoin?.let {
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
    confirmBulk?.let { bulk ->
        val count = state.conflictTotal
        ConfirmDeleteDialog(
            title = if (bulk == BulkReplaced.Restore) "Restore all your versions?" else "Keep all as is?",
            message = if (bulk == BulkReplaced.Restore) {
                "Your versions of $count replaced edits come back as new edits and replace the current ones on every device."
            } else {
                "The ledger stays as it is now and $count replaced edits leave the list. They cannot be restored later."
            },
            confirmLabel = if (bulk == BulkReplaced.Restore) "Restore all mine" else "Keep all as is",
            onConfirm = {
                confirmBulk = null
                if (bulk == BulkReplaced.Restore) viewModel.restoreAllConflicts() else viewModel.dismissAllConflicts()
            },
            onDismiss = { confirmBulk = null },
        )
    }
    if (confirmLeave) {
        ConfirmDeleteDialog(
            title = "Leave the sync group?",
            message = "This device stops syncing, forgets its paired devices and signs out of the account. Your data stays on this device, and nothing changes for the others.",
            confirmLabel = "Leave",
            onConfirm = { confirmLeave = false; viewModel.leaveGroup() },
            onDismiss = { confirmLeave = false },
        )
    }
    peerToRevoke?.let { peer ->
        RevokeDeviceDialog(
            onConfirm = { peerToRevoke = null; viewModel.revokeDevice(peer.deviceId) },
            onDismiss = { peerToRevoke = null },
        )
    }
}

/** Devices found on the network that are not paired with this one: a tap connects. */
/** A button that is blocked while [working], yet the text on it is there to be read. */
@Composable
internal fun progressButtonColors(working: Boolean) = if (working) {
    ButtonDefaults.buttonColors(
        disabledContainerColor = MaterialTheme.colorScheme.secondaryContainer,
        disabledContentColor = MaterialTheme.colorScheme.onSecondaryContainer,
    )
} else {
    ButtonDefaults.buttonColors()
}

@Composable
private fun UnfinishedLoadRow(load: UnfinishedLoad, state: SyncUiState, onRetry: () -> Unit, onCancel: () -> Unit) {
    val needsUpdate = state.needsUpdate
    // On its way again: the button says how far it is.
    if (state.loading == null) LText(
        when {
            needsUpdate != null -> syncErrorText(needsUpdate)
            load.stopped -> "The ledger of ${load.name} has not arrived: its loading was cancelled."
            load.gives -> "Your ledger has not reached ${load.name}: the connection broke. Keep both devices on."
            else -> "The ledger of ${load.name} has not arrived: the connection broke. Keep both devices on."
        },
        style = MaterialTheme.typography.bodyMedium,
        color = Ledgera.colors.warning,
    )
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = onRetry, enabled = !state.busy, colors = progressButtonColors(state.loading != null)) {
            LText(state.loading?.let { loadingText(it.percent) } ?: "Retry")
        }
        if (state.loading != null && !load.gives) CancelLoadButton(state.cancelling, onCancel)
    }
}

/** The page being fetched is waited for, so the load may end a moment later. */
@Composable
internal fun CancelLoadButton(cancelling: Boolean, onCancel: () -> Unit) {
    TextButton(onClick = onCancel, enabled = !cancelling) { LText(if (cancelling) "Cancelling…" else "Cancel") }
}

@Composable
private fun NearbyDevices(
    state: SyncUiState,
    pairing: TapPairingState,
    onConnect: (SyncNearbyDevice) -> Unit,
    onCancelLoad: () -> Unit,
) {
    val peerIds = state.peers.map { it.deviceId }.toSet()
    val asking = pairing.asking
    // The device being connected keeps its row to the end: the button says how far it is.
    val nearby = state.nearby.filter { it.deviceId !in peerIds || it.deviceId == asking?.deviceId }.let { found ->
        if (asking == null || found.any { it.deviceId == asking.deviceId }) found else found + asking
    }
    val free = !state.busy && pairing.outgoing == null
    if (nearby.isEmpty() && state.peers.isNotEmpty()) return
    HorizontalDivider()
    LText("Nearby devices", style = MaterialTheme.typography.labelLarge)
    if (nearby.isEmpty()) {
        LText(
            "Looking for devices… Open this page in Ledgera on the other device too. Both must be on the same network.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
        LinearProgressIndicator(Modifier.fillMaxWidth())
        return
    }
    nearby.forEach { device ->
        Row(
            Modifier.fillMaxWidth()
                .clip(MaterialTheme.shapes.small)
                .clickable(enabled = free, role = Role.Button) { onConnect(device) }
                .padding(vertical = LedgeraSpacing.xs),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(device.name, fontWeight = FontWeight.Medium)
                LText(
                    when {
                        device.sameGroup -> "In your group"
                        device.pairingOpen -> "Showing a pairing code"
                        else -> "Not paired"
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            val ask = pairing.outgoing?.takeIf { device.deviceId == asking?.deviceId }
            Button(
                onClick = { onConnect(device) },
                enabled = free,
                colors = progressButtonColors(ask != null),
            ) { LText(ask?.let(::askingText) ?: "Connect") }
        }
        // Below the row: on a phone the two do not fit beside the name.
        val taking = pairing.outgoing as? OutgoingAsk.Transferring
        if (device.deviceId == asking?.deviceId && taking?.gives == false) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                CancelLoadButton(state.cancelling, onCancelLoad)
            }
        }
    }
}

/** The same for a device of the group and of the cloud account: it loses both. */
@Composable
internal fun RevokeDeviceDialog(onConfirm: () -> Unit, onDismiss: () -> Unit) {
    ConfirmDeleteDialog(
        title = "Revoke access for this device?",
        message = "For a lost or given-away device. It is signed out of the account, the sync key changes, and it never gets your changes again. Your other devices then join again with a pairing code from this one.",
        confirmLabel = "Revoke",
        onConfirm = onConfirm,
        onDismiss = onDismiss,
    )
}

@Composable
private fun PeerRow(
    peer: SyncPeer,
    error: SyncErrorCode?,
    busy: Boolean,
    onExchange: () -> Unit,
    onRevoke: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    var expanded by remember(peer.deviceId) { mutableStateOf(false) }
    AdaptiveRow(
        Modifier.fillMaxWidth(),
        minLeadingWidth = 280.dp,
        leading = {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(peer.name.ifBlank { peer.deviceId.take(8) }, fontWeight = FontWeight.Medium)
                LText(
                    when (peer.reach) {
                        SyncReach.Direct -> "Online"
                        SyncReach.Inbound -> "Exchanges from its side"
                        SyncReach.Offline -> "Offline"
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = if (peer.reach == SyncReach.Offline) Ledgera.colors.muted else Ledgera.colors.success,
                )
                val pending = peer.pending ?: 0
                if (pending > 0) {
                    LText("Waiting to be sent: $pending", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.warning)
                }
                peer.lastExchangeAt?.let { at ->
                    Column {
                        // Plain text, not a button: a button's rounded shape cuts the letters when the line wraps.
                        LText(
                            "Last exchange: ${formatSyncTime(at)} · ↓ ${peer.lastReceived} · ↑ ${peer.lastSent}",
                            modifier = Modifier
                                .clip(MaterialTheme.shapes.extraSmall)
                                .clickable(role = Role.Button) { expanded = !expanded }
                                .padding(vertical = LedgeraSpacing.xs),
                            style = MaterialTheme.typography.bodySmall,
                            color = Ledgera.colors.muted,
                        )
                        Expanding(expanded) {
                            Column(Modifier.padding(top = 2.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                if (peer.lastReceived == 0L && peer.lastSent == 0L) {
                                    LText("Nothing changed", style = MaterialTheme.typography.bodySmall)
                                }
                                if (peer.lastReceivedByTable.isNotEmpty()) {
                                    LText(
                                        "Received: ${breakdown(peer.lastReceivedByTable) { localization.text(it) }}",
                                        style = MaterialTheme.typography.bodySmall,
                                    )
                                }
                                if (peer.lastSentByTable.isNotEmpty()) {
                                    LText(
                                        "Sent: ${breakdown(peer.lastSentByTable) { localization.text(it) }}",
                                        style = MaterialTheme.typography.bodySmall,
                                    )
                                }
                            }
                        }
                    }
                }
                error?.let {
                    LErrorText(syncErrorText(it), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                }
            }
        },
        trailing = {
            FlowRow {
                TextButton(onClick = onExchange, enabled = !busy) { LText("Exchange") }
                TextButton(onClick = onRevoke, enabled = !busy) { LText("Revoke") }
            }
        },
    )
}

private enum class BulkReplaced { Restore, Keep }

@Composable
private fun ReplacedEdits(
    conflicts: List<SyncConflict>,
    total: Long,
    busy: Boolean,
    onRestore: (Long) -> Unit,
    onDismiss: (Long) -> Unit,
    onRestoreAll: () -> Unit,
    onDismissAll: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    var shown by remember { mutableStateOf(REPLACED_EDITS_PAGE) }
    val count = maxOf(total, conflicts.size.toLong())
    LText(
        "Your edits replaced by later changes: $count",
        style = MaterialTheme.typography.labelLarge,
        color = Ledgera.colors.warning,
    )
    LText(
        "When two devices change the same entry, the later change wins. You can bring your version back.",
        style = MaterialTheme.typography.bodySmall,
        color = Ledgera.colors.muted,
    )
    if (count > 1) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = onDismissAll, enabled = !busy) { LText("Keep all as is") }
            TextButton(onClick = onRestoreAll, enabled = !busy) { LText("Restore all mine") }
        }
    }
    conflicts.take(shown).forEach { conflict ->
        AdaptiveRow(
            Modifier.fillMaxWidth(),
            minLeadingWidth = 280.dp,
            leading = {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    val section = localization.text(syncTableLabel(conflict.tableName))
                    val device = conflict.wonByName.ifBlank { localization.text("another device") }
                    LText(
                        "$section · replaced by $device · ${formatSyncTime(conflict.recordedAt)}",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                    if (conflict.lostLabel.isNotBlank()) {
                        LText("Your version: ${conflict.lostLabel}", style = MaterialTheme.typography.bodySmall)
                    }
                    val won = conflict.wonLabel
                    if (won == null) {
                        LText("Now: deleted", style = MaterialTheme.typography.bodySmall)
                    } else if (won.isNotBlank()) {
                        LText("Now: $won", style = MaterialTheme.typography.bodySmall)
                    }
                }
            },
            trailing = {
                FlowRow {
                    TextButton(onClick = { onRestore(conflict.id) }, enabled = !busy) { LText("Restore mine") }
                    TextButton(onClick = { onDismiss(conflict.id) }, enabled = !busy) { LText("Keep as is") }
                }
            },
        )
    }
    if (conflicts.size > shown) {
        TextButton(onClick = { shown += REPLACED_EDITS_PAGE }) { LText("Show more (${conflicts.size - shown})") }
    } else if (count > conflicts.size) {
        LText(
            "The newest ${conflicts.size} are shown. The buttons above handle all $count.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
    }
}

private const val REPLACED_EDITS_PAGE = 20

/** "Operations 3, Wallet 2", with section names from [label]. */
internal fun breakdown(counts: List<SyncTableCount>, label: (String) -> String): String =
    counts
        .groupBy { syncTableLabel(it.tableName) }
        .map { (section, items) -> "${label(section)} ${items.sumOf { it.count }}" }
        .joinToString(", ")

@Composable
internal fun JoinSyncGroupDialog(
    device: SyncNearbyDevice?,
    busy: Boolean,
    loading: SyncLoading?,
    cancelling: Boolean,
    onCancelLoad: () -> Unit,
    error: String?,
    onJoin: (address: String, code: String) -> Unit,
    onDismiss: () -> Unit,
) {
    var address by remember(device) { mutableStateOf(device?.address.orEmpty()) }
    var code by remember { mutableStateOf("") }
    val initialFocus = rememberInitialFocusRequester()
    // No code: connect to an already paired device at a typed address (VM with a forwarded port).
    val codeLength = code.count { it.isLetterOrDigit() }
    val valid = address.isNotBlank() && (codeLength == PAIRING_CODE_LENGTH || (device == null && codeLength == 0))
    // The form closes once the group answers, and the keyboard would stay over the page behind it.
    // It belongs to the window of the form, so the form has to put it away while it is still there.
    fun submit(keyboard: SoftwareKeyboardController?) {
        if (!valid || busy) return
        keyboard?.hide()
        onJoin(address, code)
    }
    FormDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        properties = formProperties(address, code),
        title = { LText(if (device == null) "Join a group" else "Join ${device.name}") },
        text = {
            val keyboard = LocalSoftwareKeyboardController.current
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(onDismiss, { submit(keyboard) }),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LText(
                    "On the device that already syncs, choose Add a device and type the code it shows.",
                    style = MaterialTheme.typography.bodySmall,
                )
                if (device == null) {
                    LedgerTextField(
                        address,
                        { address = it.trim() },
                        label = { LText("Device address", maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        supportingText = { LText("Example: 192.168.1.20 or 127.0.0.1:53320. For a device that is already paired, leave the code empty.") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth().shortcutTextInput(),
                    )
                }
                LedgerTextField(
                    code,
                    { code = it.uppercase().filter { ch -> ch.isLetterOrDigit() || ch == '-' || ch == ' ' }.take(12) },
                    label = { LText("Pairing code", maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus).shortcutTextInput(),
                )
                FormErrors(error)
            }
        },
        confirmButton = {
            val keyboard = LocalSoftwareKeyboardController.current
            Button(onClick = { submit(keyboard) }, enabled = valid && !busy) { LText(
                    when {
                        loading != null -> loadingText(loading.percent)
                        busy -> "Joining…"
                        else -> "Join"
                    },
                ) } },
        dismissButton = {
            if (loading != null) {
                CancelLoadButton(cancelling, onCancelLoad)
            } else {
                TextButton(onClick = onDismiss, enabled = !busy) { LText("Cancel") }
            }
        },
    )
}

private const val PAIRING_CODE_LENGTH = 10

/** "Syncing…", with what is left of a long exchange, "Synced just now", "Synced 5 min ago" or "Not synced yet". */
internal fun syncProgressText(syncing: Boolean, lastSyncSeconds: Long, nowSeconds: Long, left: Long = 0): String {
    if (syncing) return if (left > 0) "Syncing… Changes left: $left" else "Syncing…"
    if (lastSyncSeconds <= 0) return "Not synced yet"
    val minutes = (nowSeconds - lastSyncSeconds).coerceAtLeast(0) / 60
    return if (minutes < 1) "Synced just now" else "Synced $minutes min ago"
}

/**
 * Received changes that are not applied yet. A clock a day ahead is the user's to fix;
 * the rest wait for data they refer to and apply after a later exchange.
 */
internal fun syncPendingText(pending: Long, clockAhead: Long): String? {
    if (pending <= 0) return null
    if (clockAhead > 0) {
        return "Not applied yet: $pending. Another device's clock is more than a day ahead: fix the date on it."
    }
    return "Not applied yet: $pending. They wait for related entries and apply after the next exchange."
}

/**
 * A minute after sync started, nobody heard and no paired device reachable: most often a
 * firewall (Windows asks once, and "Cancel" blocks the ports for good) or a guest network.
 */
internal fun showFirewallHint(state: SyncUiState, nowSeconds: Long): Boolean {
    val status = state.status ?: return false
    return status.running &&
        state.startedAtSeconds > 0 &&
        nowSeconds - state.startedAtSeconds >= FIREWALL_HINT_AFTER_SECONDS &&
        state.nearby.isEmpty() &&
        state.peers.none { it.online }
}

private const val FIREWALL_HINT_AFTER_SECONDS = 60

internal fun formatPairingCode(code: String): String =
    if (code.length == PAIRING_CODE_LENGTH) code.take(5) + "-" + code.drop(5) else code

/** "2026-12-12T10:15:30Z" on this computer's clock, in the region's date format. */
internal fun formatSyncTime(value: String): String =
    epochSecondsOf(value)?.let(DateValidation::formatMoment) ?: value

private fun syncTableLabel(table: String): String = when (table) {
    "records" -> "Operations"
    "transfers" -> "Transfer"
    "wallets" -> "Wallet"
    "debts", "debt_payments" -> "Debt"
    "mandatory_expenses", "mandatory_decisions" -> "Mandatory"
    "budgets" -> "Budget"
    "assets", "asset_snapshots" -> "Asset"
    "goals" -> "Goals"
    "tags" -> "Tag"
    "distribution_items", "distribution_subitems", "distribution_snapshots" -> "Distribution"
    else -> table
}
