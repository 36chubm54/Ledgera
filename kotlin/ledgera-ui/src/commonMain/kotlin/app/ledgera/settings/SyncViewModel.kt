package app.ledgera.settings

import app.ledgera.bridge.LocalSyncEngine
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SyncAskWant
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncLoading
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
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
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

/** The device left its group: the key stops counting at once, also when secure storage does not delete it. */
fun SyncSettingsStore.discardGroupKey() {
    setGroupKeyDiscarded(true)
    deleteDiscardedKey()
}

/** One that stays is tried again at the next start. */
private fun SyncSettingsStore.deleteDiscardedKey() {
    runCatching {
        clearGroupKey()
        setGroupKeyDiscarded(false)
    }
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
    /** Sync is off and runs only while its page is open, to find devices to pair with. */
    val searching: Boolean = false,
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
    /** Joining by code, or [SyncViewModel.retryLoad]: how far the ledger is. */
    val loading: SyncLoading? = null,
    /** The person has stopped the load; the engine has not yet. */
    val cancelling: Boolean = false,
    /** A group is being entered: its device is in [peers] before the key is stored. */
    val entering: Boolean = false,
    /** Paired, but the ledger has not come over yet. */
    val unfinished: UnfinishedLoad? = null,
) {
    /** Paired devices but no group key: secure storage lost it or did not give it back at launch. */
    val keyLost: Boolean get() = status != null && !inGroup && !entering && peers.isNotEmpty()

    /** Nothing goes on until Ledgera is updated, here or on the other device. */
    val needsUpdate: SyncErrorCode?
        get() = status?.lastError?.takeIf { it == SyncErrorCode.UPDATE_APP || it == SyncErrorCode.PEER_OUTDATED }
}

/**
 * Local-network sync on this device: turning it on, pairing by code, exchanging now,
 * and noticing changes that arrived in the background so the other screens reload.
 */
class SyncViewModel(
    private val engine: LocalSyncEngine,
    private val store: SyncSettingsStore,
    private val deviceName: String,
    scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    /** How often the status is polled while sync runs; null polls only on demand (tests). */
    pollIntervalMillis: Long? = 2_000,
    /** How often a question of another device is looked for, and the answer to this one's; null as above. */
    askIntervalMillis: Long? = 700,
    /** Secure storage may start a process or wait for a keychain: keep it off the UI thread. */
    private val storeDispatcher: CoroutineDispatcher = Dispatchers.Default,
    private val profiles: ProfileGroups = NoOtherProfiles,
    private val searchRetryMillis: Long = 2_000,
) : CloudSyncHost {
    private val mutableState = MutableStateFlow(SyncUiState())
    val state: StateFlow<SyncUiState> = mutableState.asStateFlow()

    private var groupKey: String? = null
    private var starting: Job? = null
    /** The number and the currency of the ledger, as last kept for the time when another one is open. */
    private var remembered: Pair<String, String?>? = null
    private var stopped = false
    private var cloud: CloudSyncListener? = null
    private val tasks = SyncTasks(
        scope = scope,
        pollIntervalMillis = pollIntervalMillis,
        poll = ::poll,
        onBusy = { busy ->
            mutableState.update { if (busy) it.copy(busy = true, error = null, notice = null) else it.copy(busy = false) }
        },
        onError = { code -> mutableState.update { it.copy(error = syncErrorText(code), notice = null) } },
    )

    /** Whether sync starts, stops or stays: one at a time. */
    private val switching = Mutex()
    private var pageOpen = false

    /** Why the last search did not start, as it stands on the page. */
    private var searchError: String? = null

    private val tap = TapPairing(
        engine = engine,
        host = object : TapPairingHost {
            override suspend fun tellOtherLedgers() = this@SyncViewModel.tellOtherLedgers()

            private var oldKey: String? = null

            override suspend fun beforeLeaving() {
                oldKey = groupKey ?: runCatching { engine.syncGroupKey() }.getOrNull()
                cloud?.onLeavingGroup()
            }

            override suspend fun afterLeaving(entered: Boolean) {
                // Whatever broke off: what counts is the group this device is in now.
                val now = runCatching { engine.syncGroupKey() }.getOrNull()
                cloud?.onGroupLeft(entered || (now != null && now != oldKey))
            }

            override suspend fun paired(groupKey: String, notice: String, unfinished: UnfinishedLoad?) {
                rememberKey(groupKey)
                mutableState.update { it.copy(notice = notice, error = null, unfinished = unfinished) }
                refreshNow()
            }

            override suspend fun entering(
                show: (SyncLoading) -> Unit,
                work: suspend LocalSyncEngine.() -> SyncJoinResult,
            ) = enterGroup(show, work = work)

            override val cancellingLoad: Boolean get() = state.value.cancelling

            override suspend fun loadEnded(load: UnfinishedLoad) {
                mutableState.update { it.copy(unfinished = load) }
                refreshNow()
            }
        },
        launch = { block -> launchSafely { block() } },
    )
    private val askTasks = SyncTasks(scope, askIntervalMillis, poll = tap::follow, onBusy = {}, onError = {})

    /** Pairing by one tap, from both sides. */
    val pairing: StateFlow<TapPairingState> = tap.state

    /** Called once at launch: resumes sync if it was on when the app closed. */
    fun start() {
        val enabled = runCatching { store.isEnabled() }.getOrDefault(false)
        if (!enabled) return
        mutableState.update { it.copy(enabled = true) }
        starting = tasks.launch { startService() }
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
        launchSafely {
            switching.withLock { if (state.value.searching) keepRunning() else startService() }
        }
    }

    fun disable() {
        runCatching { store.setEnabled(false) }
        launchSafely { switching.withLock { switchOff() } }
    }

    private suspend fun switchOff() {
        engine.stopSync()
        mutableState.value = SyncUiState(
            enabled = false,
            autoSync = state.value.autoSync,
            inGroup = groupKey != null,
            keyNotStored = state.value.keyNotStored,
        )
        // Last: this may run inside the poll itself.
        askTasks.stopPolling()
        tasks.stopPolling()
    }

    /**
     * The sync page is open: devices nearby are looked for, and this one can be found. With sync off
     * that lasts as long as the page, unless a device is paired meanwhile. A device that is in a group
     * was switched off by the person and stays off.
     */
    fun beginSearch() {
        pageOpen = true
        launchSafely {
            if (!state.value.enabled && !withContext(storeDispatcher) { runCatching { store.isEnabled() }.getOrDefault(false) }) {
                // Secure storage that cannot be read gives no key either: pairing then lasts until the app closes.
                val key = withContext(storeDispatcher) { runCatching { groupKey ?: loadStoredKey() }.getOrNull() }
                if (key != null) return@launchSafely
                startSearch()
            }
            if (isRunning()) {
                tellOtherLedgers()
                engine.lookAroundForSync()
            }
        }
    }

    /** The ledger may be busy, with an import for one: tried again while the page is open. */
    private suspend fun startSearch() {
        while (true) {
            try {
                switching.withLock { if (pageOpen && !stopped && !isRunning()) startService(searching = true) }
                break
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                val message = syncErrorText(syncErrorCode(error))
                searchError = message
                mutableState.update { it.copy(error = message, notice = null) }
            }
            delay(searchRetryMillis)
            if (!pageOpen || stopped) return
        }
        // It works now: what kept it from starting is no news any more.
        val old = searchError ?: return
        if (!isRunning()) return
        searchError = null
        mutableState.update { if (it.error == old) it.copy(error = null) else it }
    }

    fun endSearch() {
        pageOpen = false
        launchSafely { settleSearch() }
    }

    /** Ends a search nobody looks at any more, unless a device is being paired. */
    private suspend fun settleSearch() = switching.withLock {
        if (state.value.searching && !pageOpen && !tap.busy) switchOff()
    }

    /** Sync that ran only for the search stays on, as the switch would turn it on. */
    private suspend fun keepRunning() {
        if (!state.value.searching) return
        withContext(storeDispatcher) { runCatching { store.setEnabled(true) } }
        mutableState.update { it.copy(enabled = true, searching = false) }
    }

    fun connect(device: SyncNearbyDevice) {
        dropCancelledNotice()
        tap.connect(device)
    }

    fun chooseLedger(want: SyncAskWant) = tap.choose(want)

    fun confirmPairingNumber() = tap.confirmNumber()

    fun cancelAsking() = tap.cancel()

    fun answerAsk(allow: Boolean) = tap.answer(allow)

    fun hideAsk() = tap.hideIncoming()

    /** One look at both sides of a pairing by one tap; the loop does it while sync runs. */
    internal suspend fun followAsks() = tap.follow()

    /**
     * The ledger is about to close: polling ends, and so does a start still waiting for secure
     * storage, which would otherwise bring sync up after [stopService]. What the user began goes on.
     */
    fun hold() {
        tasks.hold()
        askTasks.hold()
        starting?.cancel()
    }

    /** The app is in front of the person again; the system may have paused it or changed its network. */
    suspend fun wake() {
        if (isRunning()) runCatching { engine.wakeSync() }
    }

    suspend fun stopService() {
        stopped = true
        runCatching { engine.stopSync() }
    }

    /** The ledger stays open after [hold]; [resume]: sync had been started before. */
    fun release(resume: Boolean) {
        tasks.release()
        askTasks.release()
        if (!resume) return
        if (stopped || !isRunning()) {
            start()
        } else {
            tasks.startPolling()
            askTasks.startPolling()
        }
        stopped = false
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
        if (target.isEmpty()) throw SyncException(SyncErrorCode.ADDRESS_REQUIRED)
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
        if (!paired) tellOtherLedgers()
        val (result, stopped) = try {
            val joined = enterGroup(::showLoading) {
                if (replace) joinSyncGroupReplacing(target, code) else joinSyncGroup(target, code)
            }
            (joined ?: return) to state.value.cancelling
        } finally {
            mutableState.update { it.copy(loading = null) }
        }
        val notice = when {
            paired -> connectedNotice(result.peerName)
            else -> joinedNotice(result.peerName, result.backupPath)
        }
        val fingerprint = result.peerFingerprint.takeIf { !paired && it.isNotBlank() }
        mutableState.update {
            it.copy(
                notice = notice,
                joinedFingerprint = fingerprint?.let { result.peerName to it },
                unfinished = if (result.unfinished) UnfinishedLoad(result.peerDeviceId, result.peerName, stopped = stopped) else it.unfinished,
            )
        }
        refreshNow()
    }

    /** See [TapPairingHost.entering]. [tell]: that the load was stopped is said here. */
    private suspend fun enterGroup(
        show: (SyncLoading) -> Unit,
        tell: Boolean = true,
        work: suspend LocalSyncEngine.() -> SyncJoinResult,
    ): SyncJoinResult? {
        dropCancelledNotice()
        mutableState.update { it.copy(entering = true, cancelling = false) }
        try {
            var stored = false
            val result = engine.followingLoad(
                show = { loading ->
                    show(loading)
                    stopIfAsked()
                    // To the end, also when the load is over meanwhile.
                    if (!stored) {
                        withContext(NonCancellable) {
                            engine.syncGroupKey()?.let {
                                rememberKey(it)
                                stored = true
                            }
                        }
                    }
                },
                work = work,
            )
            rememberKey(result.groupKey)
            return result
        } catch (error: Throwable) {
            if (syncErrorCode(error) != SyncErrorCode.LOAD_CANCELLED) throw error
            withContext(NonCancellable) { backToOldGroup(tell) }
            return null
        } finally {
            mutableState.update { it.copy(entering = false) }
        }
    }

    /** The load was stopped, and the engine is in the group it was in before, if in any. */
    private suspend fun backToOldGroup(tell: Boolean) {
        val key = engine.syncGroupKey()
        if (key != null) {
            rememberKey(key)
        } else {
            forgetKey()
        }
        if (tell) mutableState.update { it.copy(notice = LOAD_CANCELLED_NOTICE, error = null) }
        refreshNow()
    }

    /** It was about the load before this one. */
    private fun dropCancelledNotice() = mutableState.update { if (it.notice == LOAD_CANCELLED_NOTICE) it.copy(notice = null) else it }

    /** "Cancel" while the ledger of another device is being loaded here. */
    override fun cancelLoad() {
        mutableState.update { it.copy(cancelling = true) }
        launchSafely { engine.cancelSyncLoad() }
    }

    /** "Cancel" may come before the engine has begun the load, and it hears only later ones. */
    private suspend fun stopIfAsked() {
        if (state.value.cancelling) engine.cancelSyncLoad()
    }

    private fun showLoading(loading: SyncLoading) = mutableState.update { it.copy(loading = loading) }

    /** The line broke during the first load: begins it again. */
    fun retryLoad() {
        val load = state.value.unfinished ?: return
        dropCancelledNotice()
        mutableState.update { it.copy(cancelling = false) }
        launchSafely(busy = true) {
            val result = try {
                engine.followingLoad({ showLoading(it); stopIfAsked() }) { syncWithPeer(load.deviceId) }
            } finally {
                mutableState.update { it.copy(loading = null) }
            }
            val done = result.error == null && !result.waitsForPeer
            val stopped = result.error == SyncErrorCode.LOAD_CANCELLED
            mutableState.update {
                it.copy(
                    unfinished = if (done) null else it.unfinished?.copy(stopped = stopped),
                    notice = when {
                        done -> "Everything is up to date"
                        result.waitsForPeer -> waitingNotice(load.name)
                        else -> null
                    },
                    error = result.error?.takeIf { !stopped }?.let(::syncErrorText),
                )
            }
            refreshNow()
        }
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
                error = failed?.error?.let(::syncErrorText),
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
                error = result.error?.let(::syncErrorText),
            )
        }
        refreshNow()
    }

    /** Puts this device's replaced version back; it reaches the other devices with the next exchange. */
    fun restoreConflict(id: Long) = launchSafely(busy = true) {
        engine.restoreSyncConflict(id)
        mutableState.update { it.copy(notice = "Your version is back and will reach your other devices") }
        refreshNow()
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
    }

    private fun waitingNotice(name: String) =
        "$name cannot be reached from here: changes go when it connects"

    /** Revokes a lost or given-away device; see [revokeFromGroup]. */
    fun revokeDevice(deviceId: String) = launchSafely(busy = true) {
        val notice = revokeFromGroup(deviceId)
        mutableState.update { it.copy(notice = notice) }
    }

    /**
     * Leaves the group, and the cloud with this profile: this device forgets its peers and its key, so it can join
     * another group or start a new one. Its ledger stays, and nothing changes for the others.
     */
    fun leaveGroup() = launchSafely(busy = true) {
        cloud?.onLeavingGroup()
        var left = false
        try {
            engine.leaveSyncGroup()
            left = true
        } finally {
            withContext(NonCancellable) { cloud?.onGroupLeft(left) }
        }
        forgetKey()
        mutableState.update {
            it.copy(
                pairing = null,
                peers = emptyList(),
                lastResults = emptyList(),
                notice = "Left the sync group",
            )
        }
        if (state.value.enabled) refreshNow()
    }

    private suspend fun forgetKey() {
        groupKey = null
        withContext(storeDispatcher) { store.discardGroupKey() }
        mutableState.update { it.copy(inGroup = false, keyNotStored = false) }
    }

    fun clearFeedback() {
        mutableState.update { it.copy(error = null, notice = null) }
    }

    // ----- for cloud sync, which runs on top of this service -----

    override fun isRunning(): Boolean = state.value.status?.running == true

    /** Turns sync on (remembered, as the switch does) and waits until the service runs. */
    override suspend fun ensureRunning() {
        if (isRunning()) return keepRunning()
        // Sync is starting already (launch resumes it): wait for that instead of starting twice.
        if (state.value.enabled) {
            withTimeoutOrNull(SERVICE_START_WAIT_MILLIS) { state.first { it.status != null || it.error != null } }
            if (isRunning()) return
        }
        runCatching { store.setEnabled(true) }
        mutableState.update { it.copy(enabled = true, error = null) }
        startService()
    }

    override fun listen(listener: CloudSyncListener) {
        cloud = listener
    }

    override fun hasGroupKey(): Boolean = groupKey != null

    override fun keyMissing(): Boolean = state.value.keyLost || state.value.keyNotStored

    override fun openLedger(): ProfileGroup? = state.value.status?.let {
        ProfileGroup(OPEN_PROFILE, profiles.openName(), it.ledger, it.baseCurrency, groupKey, inCloud = true)
    }

    override suspend fun otherLedgers(): List<ProfileGroup> =
        withContext(storeDispatcher) { runCatching { profiles.others() }.getOrDefault(emptyList()) }

    override suspend fun tellOtherLedgers() = engine.knowOtherLedgers(otherLedgers())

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

    override suspend fun startNewGroup() {
        rememberKey(engine.startSyncGroup())
        withContext(storeDispatcher) { profiles.revokesDone() }
        refreshNow()
    }

    override suspend fun revokeFromGroup(deviceId: String): String {
        engine.revokeSyncDevice(deviceId)?.let { rememberKey(it) }
        val elsewhere = otherLedgers().any { it.groupKey != null }
        withContext(storeDispatcher) {
            profiles.revoked(deviceId)
            profiles.revokesDone()
        }
        refreshNow()
        cloud?.onRevoked(deviceId)
        val recoveryVoid = cloud?.onKeyReplaced() == true
        return when {
            elsewhere && recoveryVoid -> REVOKED_IN_PROFILES_WITH_RECOVERY_NOTICE
            elsewhere -> REVOKED_IN_PROFILES_NOTICE
            recoveryVoid -> REVOKED_WITH_RECOVERY_NOTICE
            else -> REVOKED_NOTICE
        }
    }

    /** The group key a cloud pairing brought: kept like one from a local pairing. */
    override suspend fun entering(show: (SyncLoading) -> Unit, enter: suspend () -> SyncJoinResult): SyncJoinResult? =
        enterGroup(show, tell = false) { enter() }

    override suspend fun adoptGroupKey(key: String) {
        rememberKey(key)
        refreshNow()
    }

    override suspend fun ledgerHasEntries(): Boolean = runCatching { engine.ledgerHasEntries() }.getOrDefault(false)

    fun dismissJoinedFingerprint() {
        mutableState.update { it.copy(joinedFingerprint = null) }
    }

    private suspend fun poll() {
        refreshNow()
        if (state.value.searching && !pageOpen) settleSearch()
    }

    /** Polls status, nearby devices, peers and conflicts once. */
    suspend fun refreshNow() {
        val status = engine.syncStatus()
        if (status == null) {
            mutableState.update { it.copy(status = null, pairing = null, nearby = emptyList()) }
            return
        }
        val nearby = runCatching { engine.nearbySyncDevices() }.getOrDefault(state.value.nearby)
        val peers = runCatching { engine.syncPeers() }.getOrDefault(state.value.peers)
        val conflicts = runCatching { engine.syncConflicts() }.getOrDefault(state.value.conflicts)
        if (status.ledger to status.baseCurrency != remembered) {
            remembered = status.ledger to status.baseCurrency
            withContext(storeDispatcher) { profiles.remember(status.ledger, status.baseCurrency) }
        }
        val conflictTotal = runCatching { engine.syncConflictCount() }.getOrDefault(state.value.conflictTotal)
            .coerceAtLeast(conflicts.size.toLong())
        mutableState.update { current ->
            val pairingClosed = current.pairing != null && !status.pairingOpen
            val newPeer = pairingClosed && peers.size > current.peers.size
            val gone = current.peers.filter { old -> peers.none { it.deviceId == old.deviceId } }
            current.copy(
                status = status,
                pairing = if (status.pairingOpen) current.pairing else null,
                pairingSecondsLeft = if (status.pairingOpen) status.pairingExpiresInSeconds else 0,
                nearby = nearby,
                peers = peers,
                conflicts = conflicts,
                conflictTotal = conflictTotal,
                unfinished = current.unfinished?.takeIf { load -> peers.any { it.deviceId == load.deviceId && !load.arrived(it) } },
                notice = when {
                    newPeer -> DEVICE_PAIRED_NOTICE
                    current.notice != null && gone.any { tellsOf(current.notice, it) } -> null
                    else -> current.notice
                },
            )
        }
    }

    private suspend fun startService(searching: Boolean = false) {
        val keyResult = withContext(storeDispatcher) { runCatching { groupKey ?: loadStoredKey() } }
        groupKey = keyResult.getOrNull()
        val followed = keyResult.isSuccess && followRevokes()
        val autoSync = runCatching { store.isAutoSync() }.getOrDefault(true)
        val installId = withContext(storeDispatcher) { runCatching { store.installId() }.getOrNull() }
        val status = engine.startSync(
            SyncStartRequest(deviceName = deviceName, groupKey = groupKey, autoSync = autoSync, installId = installId),
        )
        mutableState.update {
            it.copy(
                enabled = it.enabled || !searching,
                searching = searching && !it.enabled,
                autoSync = autoSync,
                startedAtSeconds = currentEpochSeconds(),
                status = status,
                inGroup = groupKey != null,
                keyNotStored = it.keyNotStored || keyResult.isFailure,
            )
        }
        if (followed) mutableState.update { it.copy(notice = REVOKED_ELSEWHERE_NOTICE) }
        refreshNow()
        tasks.startPolling()
        askTasks.startPolling()
    }

    /**
     * Devices were revoked while another profile was open: this one gets a new key before anything is
     * sent with the old one. True when it did. Sync does not start when this fails.
     */
    private suspend fun followRevokes(): Boolean {
        val due = withContext(storeDispatcher) { runCatching { profiles.revokesDue() }.getOrDefault(emptyList()) }
        if (due.isEmpty()) return false
        val key = groupKey
        if (key != null) {
            try {
                engine.followRevokes(key, due)?.let { rememberKey(it) }
            } catch (left: SyncException) {
                // The group moved on without this device: the key it holds opens nothing any more.
                if (left.code == SyncErrorCode.KEY_CHANGED) return false
                throw left
            }
        }
        withContext(storeDispatcher) { profiles.revokesDone() }
        return key != null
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
        store.deleteDiscardedKey()
        return null
    }

    private suspend fun rememberKey(key: String) {
        keepRunning()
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

    private fun launchSafely(busy: Boolean = false, block: suspend () -> Unit) {
        tasks.launch(busy, block)
    }
}

/** An exchange on its own may have brought it meanwhile. */
private fun UnfinishedLoad.arrived(peer: SyncPeer): Boolean = if (gives) peer.pending == 0L else peer.lastSyncAt != null

internal const val DEFAULT_SYNC_PORT = 53319

internal const val LOAD_CANCELLED_NOTICE = "Loading was cancelled. This device is as it was before."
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

/** The port other devices reach this one on; another than the usual one has to be typed after the address. */
internal fun syncPortText(port: Long): String =
    if (port == DEFAULT_SYNC_PORT.toLong()) {
        "Sync port: $port"
    } else {
        "The usual sync port is taken, so this device uses port $port. On another device enter its address with this port."
    }

internal const val KEY_LOST_MESSAGE =
    "The sync key is missing on this device. Choose Add a device on your other device, then Join a group here and enter the code. Your entries stay."

internal const val REVOKED_NOTICE =
    "Access revoked. Join your other devices again with a pairing code from this one"

internal const val REVOKED_IN_PROFILES_NOTICE =
    "Access revoked. Join your other devices again with a pairing code from this one. Your other profiles are closed to it once you open them"

internal const val REVOKED_IN_PROFILES_WITH_RECOVERY_NOTICE =
    "Access revoked. Join your other devices again with a pairing code from this one. Your other profiles are closed to it once you open them. Your recovery key no longer works for this profile: enter it again in the Account card"

internal const val REVOKED_ELSEWHERE_NOTICE =
    "The device you revoked has lost access to this profile too. Join your other devices again with a pairing code from this one"

/** Stands for the open profile where only the others are told apart. */
internal const val OPEN_PROFILE = ""

internal const val REVOKED_WITH_RECOVERY_NOTICE =
    "Access revoked. Join your other devices again with a pairing code from this one. Your recovery key no longer works: make a new one in the Account card"
