package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncPeer
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LedgeraCard

/** Settings card for local-network sync between this user's devices. */
@Composable
fun SyncSection(viewModel: SyncViewModel) {
    val state by viewModel.state.collectAsState()
    val localization = LocalAppLocalization.current
    var joinTarget by remember { mutableStateOf<SyncNearbyDevice?>(null) }
    var showJoinDialog by remember { mutableStateOf(false) }
    var confirmLeave by remember { mutableStateOf(false) }
    var peerToForget by remember { mutableStateOf<SyncPeer?>(null) }
    val shortcutController = app.ledgera.shortcuts.LocalShortcutController.current
    val dialogOpen = showJoinDialog || confirmLeave || peerToForget != null
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }

    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    LText("Sync between devices", style = MaterialTheme.typography.titleMedium)
                    LText(
                        "Devices on the same network exchange changes directly, without a cloud. Data is encrypted with the group key.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                }
                Switch(
                    checked = state.enabled,
                    onCheckedChange = { if (it) viewModel.enable() else viewModel.disable() },
                    enabled = !state.busy,
                )
            }
            val status = state.status
            if (state.enabled && status != null) {
                LText("This device: ${status.deviceName}", style = MaterialTheme.typography.bodySmall)
                if (status.fingerprint.isNotBlank()) {
                    LText("Certificate fingerprint: ${status.fingerprint}", style = MaterialTheme.typography.bodySmall)
                }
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
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = viewModel::syncNow, enabled = !state.busy && state.peers.isNotEmpty()) { LText("Sync now") }
                    TextButton(onClick = viewModel::openPairing, enabled = !state.busy && state.pairing == null) { LText("Add a device") }
                    TextButton(onClick = { joinTarget = null; showJoinDialog = true }, enabled = !state.busy) { LText("Join a group") }
                }
                state.pairing?.let { pairing ->
                    HorizontalDivider()
                    LText("Pairing code", style = MaterialTheme.typography.labelLarge)
                    Text(
                        formatPairingCode(pairing.code),
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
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
            if (state.keyNotStored) {
                LText(
                    "Secure storage is unavailable: pairing will be lost when the app closes.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.warning,
                )
            }
            state.notice?.let { LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.success) }
            state.joinedFingerprint?.let { (name, fingerprint) ->
                LText(
                    "Fingerprint of $name: $fingerprint. It must match the fingerprint shown next to the code on that device; if not, forget the device and pair again.",
                    style = MaterialTheme.typography.bodySmall,
                )
                TextButton(onClick = viewModel::dismissJoinedFingerprint) { LText("Fingerprints match") }
            }
            (state.error ?: status?.lastError?.let(::friendlySyncError))?.let {
                LErrorText(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
            }

            val peerIds = state.peers.map { it.deviceId }.toSet()
            val nearby = state.nearby.filter { it.deviceId !in peerIds }
            if (state.enabled && nearby.isNotEmpty()) {
                HorizontalDivider()
                LText("Nearby devices", style = MaterialTheme.typography.labelLarge)
                nearby.forEach { device ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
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
                        if (device.pairingOpen && !device.sameGroup) {
                            TextButton(onClick = { joinTarget = device; showJoinDialog = true }, enabled = !state.busy) { LText("Join") }
                        }
                    }
                }
            }
            if (state.enabled && state.peers.isNotEmpty()) {
                HorizontalDivider()
                LText("Paired devices", style = MaterialTheme.typography.labelLarge)
                state.peers.forEach { peer ->
                    val result = state.lastResults.firstOrNull { it.deviceId == peer.deviceId }
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(peer.name.ifBlank { peer.deviceId.take(8) }, fontWeight = FontWeight.Medium)
                            val lastSync = peer.lastSyncAt?.let { formatSyncTime(it) }
                            LText(
                                if (peer.online) "Online" else "Offline",
                                style = MaterialTheme.typography.bodySmall,
                                color = if (peer.online) Ledgera.colors.success else Ledgera.colors.muted,
                            )
                            if (lastSync != null) {
                                LText("Last sync: $lastSync", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
                            }
                            result?.error?.let {
                                LErrorText(friendlySyncError(it), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                            }
                        }
                        TextButton(onClick = { peerToForget = peer }, enabled = !state.busy) { LText("Forget") }
                    }
                }
            }
            if (state.enabled && state.conflicts.isNotEmpty()) {
                HorizontalDivider()
                LText(
                    "Overwritten versions: ${state.conflicts.size}",
                    style = MaterialTheme.typography.labelLarge,
                )
                LText(
                    "When two devices changed the same entry, the later change wins. Recent cases:",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
                state.conflicts.take(5).forEach { conflict ->
                    Text(
                        "${localization.text(syncTableLabel(conflict.tableName))} · ${formatSyncTime(conflict.recordedAt)}",
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
            if (state.inGroup) {
                TextButton(onClick = { confirmLeave = true }, enabled = !state.busy) { LText("Leave the sync group") }
            }
        }
    }

    if (showJoinDialog) {
        JoinSyncGroupDialog(
            device = joinTarget,
            busy = state.busy,
            error = state.error,
            onJoin = { address, code -> viewModel.join(address, code) },
            onDismiss = { showJoinDialog = false; joinTarget = null; viewModel.clearFeedback() },
        )
        // Close the dialog once the join has succeeded.
        LaunchedEffect(state.busy, state.notice) {
            val notice = state.notice
            if (!state.busy && notice != null && (notice.startsWith("Joined the group") || notice.startsWith("Connected to"))) {
                showJoinDialog = false
                joinTarget = null
            }
        }
    }
    if (confirmLeave) {
        ConfirmDeleteDialog(
            title = "Leave the sync group?",
            message = "This device stops syncing and forgets its paired devices. Your data stays on this device.",
            confirmLabel = "Leave",
            onConfirm = { confirmLeave = false; viewModel.leaveGroup() },
            onDismiss = { confirmLeave = false },
        )
    }
    peerToForget?.let { peer ->
        ConfirmDeleteDialog(
            title = "Forget this device?",
            message = "It stops receiving your changes until you pair it again.",
            confirmLabel = "Forget",
            onConfirm = { peerToForget = null; viewModel.forgetPeer(peer.deviceId) },
            onDismiss = { peerToForget = null },
        )
    }
}

@Composable
private fun JoinSyncGroupDialog(
    device: SyncNearbyDevice?,
    busy: Boolean,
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
    val submit: () -> Unit = { if (valid && !busy) onJoin(address, code) }
    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        title = { LText(if (device == null) "Join a group" else "Join ${device.name}") },
        text = {
            Column(
                Modifier.width(420.dp).formKeyboardNavigation(onDismiss, submit),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LText(
                    "On the device that already syncs, choose Add a device and type the code it shows.",
                    style = MaterialTheme.typography.bodySmall,
                )
                if (device == null) {
                    OutlinedTextField(
                        address,
                        { address = it.trim() },
                        label = { LText("Device address") },
                        supportingText = { LText("Example: 192.168.1.20 or 127.0.0.1:53320. For a device that is already paired, leave the code empty.") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth().shortcutTextInput(),
                    )
                }
                OutlinedTextField(
                    code,
                    { code = it.uppercase().filter { ch -> ch.isLetterOrDigit() || ch == '-' || ch == ' ' }.take(12) },
                    label = { LText("Pairing code") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus).shortcutTextInput(),
                )
                FormErrors(error)
            }
        },
        confirmButton = { Button(onClick = submit, enabled = valid && !busy) { LText(if (busy) "Joining…" else "Join") } },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !busy) { LText("Cancel") } },
    )
}

private const val PAIRING_CODE_LENGTH = 10

internal fun formatPairingCode(code: String): String =
    if (code.length == PAIRING_CODE_LENGTH) code.take(5) + "-" + code.drop(5) else code

/** "2026-12-12T10:15:30Z" becomes "2026-12-12 10:15". */
internal fun formatSyncTime(value: String): String =
    value.replace('T', ' ').take(16)

private fun syncTableLabel(table: String): String = when (table) {
    "records" -> "Operations"
    "transfers" -> "Transfer"
    "wallets" -> "Wallet"
    "debts", "debt_payments" -> "Debt"
    "mandatory_expenses" -> "Mandatory"
    "budgets" -> "Budget"
    "assets", "asset_snapshots" -> "Asset"
    "goals" -> "Goals"
    "tags" -> "Tag"
    "distribution_items", "distribution_subitems", "distribution_snapshots" -> "Distribution"
    else -> table
}
