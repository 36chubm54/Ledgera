package app.ledgera.settings

import app.ledgera.bridge.LocalSyncEngine
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncPairing
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncPeerResult
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.validation.currentEpochSeconds
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Where the sync group key and the on/off choice live. The key belongs in the
 * operating system's secure storage; it is never written to the ledger database.
 */
interface SyncSettingsStore {
    /** The stored group key, or null. Throws when secure storage cannot be read. */
    fun loadGroupKey(): String?
    fun saveGroupKey(key: String)
    fun clearGroupKey()
    /**
     * True after the group was left until its key is deleted or replaced. Secure storage may
     * refuse to delete it: the key still there then no longer counts, after a restart too.
     */
    fun isGroupKeyDiscarded(): Boolean
    fun setGroupKeyDiscarded(discarded: Boolean)
    fun isEnabled(): Boolean
    fun setEnabled(enabled: Boolean)
    /** Exchange on its own (on by default); off = only the "Exchange" buttons. */
    fun isAutoSync(): Boolean = true
    fun setAutoSync(enabled: Boolean) {}
    /**
     * Id of this installation, created once and kept outside the ledger file. A copy of
     * the file opened elsewhere sees another id and syncs as a new device. Null skips the check.
     */
    fun installId(): String? = null
}

/** Keeps everything in memory: sync works for this session but is not remembered. */
class InMemorySyncSettingsStore(
    private var key: String? = null,
    private var enabled: Boolean = false,
    private var autoSync: Boolean = true,
) : SyncSettingsStore {
    private var keyDiscarded = false
    override fun isAutoSync(): Boolean = autoSync
    override fun setAutoSync(enabled: Boolean) { autoSync = enabled }
    override fun loadGroupKey(): String? = key
    override fun saveGroupKey(key: String) { this.key = key }
    override fun clearGroupKey() { key = null }
    override fun isGroupKeyDiscarded(): Boolean = keyDiscarded
    override fun setGroupKeyDiscarded(discarded: Boolean) { keyDiscarded = discarded }
    override fun isEnabled(): Boolean = enabled
    override fun setEnabled(enabled: Boolean) { this.enabled = enabled }
}

data class SyncUiState(
    val enabled: Boolean = false,
    /** Exchange on its own after edits and when a peer has news. */
    val autoSync: Boolean = true,
    val busy: Boolean = false,
    val status: SyncStatus? = null,
    val pairing: SyncPairing? = null,
    val pairingSecondsLeft: Long = 0,
    val nearby: List<SyncNearbyDevice> = emptyList(),
    val peers: List<SyncPeer> = emptyList(),
    val conflicts: List<SyncConflict> = emptyList(),
    /** All replaced edits still listed; [conflicts] holds only the newest 100. */
    val conflictTotal: Long = 0,
    val lastResults: List<SyncPeerResult> = emptyList(),
    /** True when this device holds a group key (it showed a code or joined a group). */
    val inGroup: Boolean = false,
    /** True when the key could not be kept in secure storage: sync works until the app closes. */
    val keyNotStored: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    /** After joining by code: the other device's name and short TLS fingerprint, to compare by eye. */
    val joinedFingerprint: Pair<String, String>? = null,
    /** When sync last started (Unix s), to tell a slow start from a network that hides other devices. */
    val startedAtSeconds: Long = 0,
    /** Joining a group with entries of its own: the address and code waiting for "merge or replace". */
    val pendingJoin: Pair<String, String>? = null,
) {
    /** Paired devices but no group key: secure storage lost it or did not give it back at launch. */
    val keyLost: Boolean get() = status != null && !inGroup && peers.isNotEmpty()
}

/**
 * Local-network sync on this device: turning it on, pairing by code, exchanging now,
 * and noticing changes that arrived in the background so the other screens reload.
 */
class SyncViewModel(
    private val engine: LocalSyncEngine,
    private val store: SyncSettingsStore,
    private val deviceName: String,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    private val onChangesReceived: suspend () -> Unit = {},
    /** How often the status is polled while sync runs; null polls only on demand (tests). */
    private val pollIntervalMillis: Long? = 2_000,
    /** Secure storage may start a process or wait for a keychain: keep it off the UI thread. */
    private val storeDispatcher: CoroutineDispatcher = Dispatchers.Default,
) : CloudSyncHost {
    private val mutableState = MutableStateFlow(SyncUiState())
    val state: StateFlow<SyncUiState> = mutableState.asStateFlow()

    private var groupKey: String? = null
    private var seenChanges = 0L
    private var pollJob: Job? = null

    /** Called once at launch: resumes sync if it was on when the app closed. */
    fun start() {
        val enabled = runCatching { store.isEnabled() }.getOrDefault(false)
        if (!enabled) return
        mutableState.update { it.copy(enabled = true) }
        launchSafely { startService() }
    }

    /** Turns automatic exchanges on or off; the "Exchange" buttons always work. */
    fun setAutoSync(enabled: Boolean) {
        runCatching { store.setAutoSync(enabled) }
        mutableState.update { it.copy(autoSync = enabled) }
        if (state.value.status != null) launchSafely { engine.setAutoSync(enabled) }
    }

    fun enable() {
        runCatching { store.setEnabled(true) }
        mutableState.update { it.copy(enabled = true, error = null, notice = null) }
        launchSafely { startService() }
    }

    fun disable() {
        runCatching { store.setEnabled(false) }
        stopPolling()
        launchSafely {
            engine.stopSync()
            mutableState.value = SyncUiState(
                enabled = false,
                autoSync = state.value.autoSync,
                inGroup = groupKey != null,
                keyNotStored = state.value.keyNotStored,
            )
        }
    }

    /** Stops exchanges while the app closes to be updated; [start] resumes them if it stays open. */
    suspend fun pauseForUpdate() {
        stopPolling()
        runCatching { engine.stopSync() }
    }

    fun openPairing() = launchSafely(busy = true) {
        // Otherwise a new group would start and its key would replace the one still stored.
        recoverKey()
        val pairing = engine.openSyncPairing()
        rememberKey(pairing.groupKey)
        mutableState.update {
            it.copy(pairing = pairing, pairingSecondsLeft = pairing.expiresInSeconds, notice = null, error = null)
        }
    }

    fun closePairing() = launchSafely {
        engine.closeSyncPairing()
        mutableState.update { it.copy(pairing = null, pairingSecondsLeft = 0) }
    }

    /**
     * Joins the group of the device at [address] that shows [code]. A missing port means the default.
     * Without a code it connects to an already paired device at [address] (for example a virtual
     * machine behind NAT with a forwarded port), remembers that address and syncs with it.
     */
    fun join(address: String, code: String) = launchSafely(busy = true) {
        val target = normalizeSyncAddress(address)
        require(target.isNotEmpty()) { "[sync:address_required]" }
        val paired = code.none { it.isLetterOrDigit() }
        // A new group and entries of this device's own: ask whether to merge or replace them first.
        if (!paired && state.value.peers.isEmpty() && runCatching { engine.ledgerHasEntries() }.getOrDefault(false)) {
            mutableState.update { it.copy(pendingJoin = target to code) }
            return@launchSafely
        }
        completeJoin(target, if (paired) "" else code, replace = false)
    }

    /** Answer to "merge or replace": [replace] saves a backup of this ledger's entries, then takes the group's. */
    fun confirmJoin(replace: Boolean) {
        val (target, code) = state.value.pendingJoin ?: return
        mutableState.update { it.copy(pendingJoin = null) }
        launchSafely(busy = true) { completeJoin(target, code, replace) }
    }

    fun cancelJoin() {
        mutableState.update { it.copy(pendingJoin = null) }
    }

    private suspend fun completeJoin(target: String, code: String, replace: Boolean) {
        val paired = code.isEmpty()
        val result = if (replace) engine.joinSyncGroupReplacing(target, code) else engine.joinSyncGroup(target, code)
        rememberKey(result.groupKey)
        val backup = result.backupPath
        val notice = when {
            paired -> "Connected to ${result.peerName}"
            backup != null -> "Joined the group of ${result.peerName}. Your previous entries were saved to $backup"
            else -> "Joined the group of ${result.peerName}"
        }
        val fingerprint = result.peerFingerprint.takeIf { !paired && it.isNotBlank() }
        mutableState.update { it.copy(notice = notice, joinedFingerprint = fingerprint?.let { result.peerName to it }) }
        refreshNow()
    }

    /** "Exchange with all devices": receive their changes, then send this device's. */
    fun exchangeAll() = launchSafely(busy = true) {
        if (!recoverKey()) return@launchSafely
        val results = engine.syncNow()
        val failed = results.firstOrNull { it.error != null }
        val waiting = results.firstOrNull { it.waitsForPeer }
        val received = results.sumOf { it.received }
        val sent = results.sumOf { it.sent }
        mutableState.update {
            it.copy(
                lastResults = results,
                notice = when {
                    results.isEmpty() -> "No paired devices are reachable"
                    failed != null -> null
                    received > 0 || sent > 0 -> "Exchange finished: received $received, sent $sent"
                    waiting != null -> waitingNotice(waiting.name)
                    else -> "Everything is up to date"
                },
                error = failed?.error?.let(::friendlySyncError),
            )
        }
        refreshNow()
    }

    /** "Exchange" on one paired device. */
    fun exchangeWith(deviceId: String) = launchSafely(busy = true) {
        if (!recoverKey()) return@launchSafely
        val result = engine.syncWithPeer(deviceId)
        mutableState.update { current ->
            current.copy(
                lastResults = current.lastResults.filterNot { it.deviceId == deviceId } + result,
                notice = when {
                    result.error != null -> null
                    result.waitsForPeer -> waitingNotice(result.name)
                    result.received > 0 || result.sent > 0 ->
                        "${result.name}: received ${result.received}, sent ${result.sent}"
                    else -> "${result.name}: already up to date"
                },
                error = result.error?.let(::friendlySyncError),
            )
        }
        refreshNow()
    }

    /** Puts this device's replaced version back; it reaches the other devices with the next exchange. */
    fun restoreConflict(id: Long) = launchSafely(busy = true) {
        engine.restoreSyncConflict(id)
        mutableState.update { it.copy(notice = "Your version is back and will reach your other devices") }
        refreshNow()
        onChangesReceived()
    }

    /** Keeps the version in the ledger and drops the replaced edit from the list. */
    fun dismissConflict(id: Long) = launchSafely {
        engine.dismissSyncConflict(id)
        mutableState.update { current ->
            current.copy(
                conflicts = current.conflicts.filterNot { it.id == id },
                conflictTotal = (current.conflictTotal - 1).coerceAtLeast(0),
            )
        }
    }

    /** "Keep all as is": the ledger stays as it is and the list empties. */
    fun dismissAllConflicts() = launchSafely(busy = true) {
        engine.dismissAllSyncConflicts()
        mutableState.update { it.copy(conflicts = emptyList(), conflictTotal = 0) }
        refreshNow()
    }

    /** "Restore all mine": this device's newest replaced version of every entry comes back. */
    fun restoreAllConflicts() = launchSafely(busy = true) {
        val (restored, failed) = engine.restoreAllSyncConflicts()
        val notice = if (failed > 0) {
            "Restored: $restored. Not restored, the entries were deleted since: $failed"
        } else {
            "Restored: $restored. Your versions will reach your other devices"
        }
        mutableState.update { it.copy(notice = notice) }
        refreshNow()
        onChangesReceived()
    }

    private fun waitingNotice(name: String) =
        "$name cannot be reached from here: changes go when it connects"

    fun forgetPeer(deviceId: String) = launchSafely(busy = true) {
        engine.forgetSyncPeer(deviceId)
        refreshNow()
    }

    /**
     * Revokes a lost or given-away device: it is forgotten and the group moves to a new key it
     * never gets. The other devices join again with a pairing code from this one.
     */
    fun revokeDevice(deviceId: String) = launchSafely(busy = true) {
        val key = engine.revokeSyncDevice(deviceId)
        rememberKey(key)
        refreshNow()
        mutableState.update { it.copy(notice = REVOKED_NOTICE) }
    }

    /**
     * Leaves the group: forgets every peer, drops the key and restarts sync without one,
     * so this device can join another group or start a new one.
     */
    fun leaveGroup() = launchSafely(busy = true) {
        runCatching { engine.syncPeers() }.getOrDefault(emptyList()).forEach { engine.forgetSyncPeer(it.deviceId) }
        engine.stopSync()
        groupKey = null
        withContext(storeDispatcher) {
            store.setGroupKeyDiscarded(true)
            deleteDiscardedKey()
        }
        mutableState.update {
            it.copy(inGroup = false, keyNotStored = false, pairing = null, peers = emptyList(), lastResults = emptyList())
        }
        if (state.value.enabled) startService()
        mutableState.update { it.copy(notice = "Left the sync group") }
    }

    fun clearFeedback() {
        mutableState.update { it.copy(error = null, notice = null) }
    }

    // ----- for cloud sync, which runs on top of this service -----

    override fun isRunning(): Boolean = state.value.status?.running == true

    /** Turns sync on (remembered, as the switch does) and waits until the service runs. */
    override suspend fun ensureRunning() {
        if (isRunning()) return
        // Sync is starting already (launch resumes it): wait for that instead of starting twice.
        if (state.value.enabled) {
            withTimeoutOrNull(SERVICE_START_WAIT_MILLIS) { state.first { it.status != null || it.error != null } }
            if (isRunning()) return
        }
        runCatching { store.setEnabled(true) }
        mutableState.update { it.copy(enabled = true, error = null) }
        startService()
    }

    override fun hasGroupKey(): Boolean = groupKey != null

    /**
     * Starts a group on this device: the first device of a cloud account has no other device to
     * pair with. The key comes from a pairing window that closes at once.
     */
    override suspend fun createGroupKey() {
        if (groupKey != null) return
        recoverKey()
        if (groupKey != null) return
        val pairing = engine.openSyncPairing()
        runCatching { engine.closeSyncPairing() }
        rememberKey(pairing.groupKey)
        refreshNow()
    }

    /** The group key a cloud pairing brought: kept like one from a local pairing. */
    override suspend fun adoptGroupKey(key: String) {
        rememberKey(key)
        refreshNow()
    }

    override suspend fun ledgerHasEntries(): Boolean = runCatching { engine.ledgerHasEntries() }.getOrDefault(false)

    fun dismissJoinedFingerprint() {
        mutableState.update { it.copy(joinedFingerprint = null) }
    }

    /** Polls status, nearby devices, peers and conflicts once. */
    suspend fun refreshNow() {
        val status = engine.syncStatus()
        if (status == null) {
            mutableState.update { it.copy(status = null, pairing = null, nearby = emptyList()) }
            return
        }
        if (status.changesReceived < seenChanges) seenChanges = 0
        val arrived = status.changesReceived > seenChanges
        seenChanges = status.changesReceived
        val nearby = runCatching { engine.nearbySyncDevices() }.getOrDefault(state.value.nearby)
        val peers = runCatching { engine.syncPeers() }.getOrDefault(state.value.peers)
        val conflicts = runCatching { engine.syncConflicts() }.getOrDefault(state.value.conflicts)
        val conflictTotal = runCatching { engine.syncConflictCount() }.getOrDefault(state.value.conflictTotal)
            .coerceAtLeast(conflicts.size.toLong())
        mutableState.update { current ->
            val pairingClosed = current.pairing != null && !status.pairingOpen
            val newPeer = pairingClosed && peers.size > current.peers.size
            current.copy(
                status = status,
                pairing = if (status.pairingOpen) current.pairing else null,
                pairingSecondsLeft = if (status.pairingOpen) status.pairingExpiresInSeconds else 0,
                nearby = nearby,
                peers = peers,
                conflicts = conflicts,
                conflictTotal = conflictTotal,
                notice = if (newPeer) "Device paired" else current.notice,
            )
        }
        if (arrived) onChangesReceived()
    }

    fun close() {
        stopPolling()
    }

    private suspend fun startService() {
        val keyResult = withContext(storeDispatcher) { runCatching { groupKey ?: loadStoredKey() } }
        groupKey = keyResult.getOrNull()
        val autoSync = runCatching { store.isAutoSync() }.getOrDefault(true)
        val installId = withContext(storeDispatcher) { runCatching { store.installId() }.getOrNull() }
        val status = engine.startSync(
            SyncStartRequest(deviceName = deviceName, groupKey = groupKey, autoSync = autoSync, installId = installId),
        )
        seenChanges = status.changesReceived
        mutableState.update {
            it.copy(
                enabled = true,
                autoSync = autoSync,
                startedAtSeconds = currentEpochSeconds(),
                status = status,
                inGroup = groupKey != null,
                keyNotStored = it.keyNotStored || keyResult.isFailure,
            )
        }
        refreshNow()
        startPolling()
    }

    /**
     * Asks secure storage once more for a key it did not give at launch (a keyring still locked then).
     * False when this device is paired and the key is still missing: the card explains what to do.
     */
    private suspend fun recoverKey(): Boolean {
        if (!state.value.keyLost) return true
        val key = withContext(storeDispatcher) { runCatching { loadStoredKey() }.getOrNull() } ?: return false
        engine.stopSync()
        groupKey = key
        mutableState.update { it.copy(keyNotStored = false) }
        startService()
        return true
    }

    /** The key in secure storage, unless it belongs to a group this device left. */
    private fun loadStoredKey(): String? {
        if (!store.isGroupKeyDiscarded()) return store.loadGroupKey()
        deleteDiscardedKey()
        return null
    }

    /** Deletes the key of a group this device left; one that stays is tried again at the next start. */
    private fun deleteDiscardedKey() {
        runCatching {
            store.clearGroupKey()
            store.setGroupKeyDiscarded(false)
        }
    }

    private suspend fun rememberKey(key: String) {
        // A key that could not be stored before gets another try: secure storage may work by now.
        if (key == groupKey && !state.value.keyNotStored) return
        groupKey = key
        val saved = withContext(storeDispatcher) {
            runCatching {
                store.saveGroupKey(key)
                store.setGroupKeyDiscarded(false)
            }.isSuccess
        }
        mutableState.update { it.copy(inGroup = true, keyNotStored = !saved) }
    }

    private fun startPolling() {
        val interval = pollIntervalMillis ?: return
        if (pollJob?.isActive == true) return
        pollJob = scope.launch {
            while (isActive) {
                delay(interval)
                try {
                    refreshNow()
                } catch (error: CancellationException) {
                    throw error
                } catch (_: Throwable) {
                    // A failed poll is retried on the next tick; the status carries the error.
                }
            }
        }
    }

    private fun stopPolling() {
        pollJob?.cancel()
        pollJob = null
    }

    private fun launchSafely(busy: Boolean = false, block: suspend () -> Unit) {
        if (busy) mutableState.update { it.copy(busy = true, error = null, notice = null) }
        scope.launch {
            try {
                block()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                mutableState.update { it.copy(error = friendlySyncError(error.message.orEmpty()), notice = null) }
            } finally {
                if (busy) mutableState.update { it.copy(busy = false) }
            }
        }
    }
}

private const val DEFAULT_SYNC_PORT = 53319
private const val SERVICE_START_WAIT_MILLIS = 15_000L

/** "192.168.1.5" becomes "192.168.1.5:53319"; an address with a port is kept; bare IPv6 gets brackets. */
internal fun normalizeSyncAddress(address: String): String {
    val trimmed = address.trim()
    if (trimmed.isEmpty()) return ""
    return when {
        trimmed.startsWith("[") -> if (trimmed.contains("]:")) trimmed else "$trimmed:$DEFAULT_SYNC_PORT"
        trimmed.count { it == ':' } > 1 -> "[$trimmed]:$DEFAULT_SYNC_PORT"
        trimmed.contains(':') -> trimmed
        else -> "$trimmed:$DEFAULT_SYNC_PORT"
    }
}

/** Maps engine diagnostics to messages the localization catalogs know. */
internal fun friendlySyncError(message: String): String {
    // The engine ends every sync error with its code: `… [sync:wrong_code]`.
    val code = message.substringAfterLast(SYNC_ERROR_CODE_MARK, "").substringBefore(']')
    return when (code) {
        "address_required" -> "Device address is required"
        "wrong_code" -> "Wrong pairing code"
        "self_address" -> "This address leads to this device"
        "needs_code" -> "That device is not paired yet: enter its pairing code"
        "not_paired" -> "This device is not paired yet"
        "pairing_closed" -> "The other device is not showing a pairing code"
        "clock_skew" -> "Device clocks differ: check the date and time on both devices"
        "base_currency" -> "Devices use different base currencies: sync is not possible"
        "certificate" -> "The device's certificate is not confirmed by your sync group: it may not be your device"
        "insecure" -> "No secure connection to the device: update Ledgera on both devices"
        "unreachable" -> "The device is not reachable"
        "port_busy" -> "The sync port is busy: another copy of Ledgera may be running"
        "restore_deleted" -> "This edit refers to an entry deleted since and cannot be restored"
        "restore_expired" -> "This replaced edit is no longer kept"
        "key_changed" -> KEY_CHANGED_MESSAGE
        "update_app" ->
            "Another device runs a newer Ledgera, so sync is paused. Update Ledgera on this device; edits wait and nothing is lost."
        else -> {
            // Secure storage errors come from this app, not from the sync engine.
            val text = message.lowercase()
            if ("secure storage" in text || "keychain" in text || "credential" in text) {
                "The sync key could not be saved to secure storage"
            } else {
                "Sync failed"
            }
        }
    }
}

private const val SYNC_ERROR_CODE_MARK = "[sync:"

internal const val KEY_CHANGED_MESSAGE =
    "The other device changed the sync key: join its group again with a pairing code"

internal const val KEY_LOST_MESSAGE =
    "The sync key is missing on this device. Choose Add a device on your other device, then Join a group here and enter the code. Your entries stay."

internal const val REVOKED_NOTICE =
    "Access revoked. Join your other devices again with a pairing code from this one"
