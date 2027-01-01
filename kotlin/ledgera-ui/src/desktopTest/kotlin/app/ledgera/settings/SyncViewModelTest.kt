package app.ledgera.settings

import app.ledgera.bridge.LocalSyncEngine
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncPairing
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncPeerResult
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.model.SyncTableCount
import app.ledgera.shell.trayError
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SyncViewModelTest {
    private fun viewModel(
        engine: FakeSyncEngine,
        store: SyncSettingsStore = InMemorySyncSettingsStore(),
        profiles: ProfileGroups = NoOtherProfiles,
    ) = SyncViewModel(
        engine = engine,
        store = store,
        deviceName = "Desk",
        scope = CoroutineScope(Dispatchers.Unconfined),
        pollIntervalMillis = null,
        storeDispatcher = Dispatchers.Unconfined,
        profiles = profiles,
    )

    @Test
    fun startDoesNothingWhenSyncWasOff() {
        val engine = FakeSyncEngine()
        viewModel(engine).start()
        assertEquals(0, engine.starts.size)
    }

    @Test
    fun startResumesWithTheStoredKey() {
        val engine = FakeSyncEngine()
        val vm = viewModel(engine, InMemorySyncSettingsStore(key = "k1", enabled = true))
        vm.start()
        assertEquals("k1", engine.starts.single().groupKey)
        assertEquals("Desk", engine.starts.single().deviceName)
        assertTrue(vm.state.value.enabled)
        assertTrue(vm.state.value.inGroup)
    }

    @Test
    fun aLostKeyIsExplainedAndNothingIsExchanged() {
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Laptop", "192.168.1.5:53319", null, online = false)
        val vm = viewModel(engine, InMemorySyncSettingsStore(enabled = true))
        vm.start()
        assertTrue(vm.state.value.keyLost)
        assertEquals(KEY_LOST_MESSAGE, vm.state.value.trayError())

        vm.exchangeWith("p1") // the fake has no result for it: asking the engine would fail
        assertNull(vm.state.value.error)

        vm.join("192.168.1.5", "ABCDE-12345")
        assertFalse(vm.state.value.keyLost)
        assertTrue(vm.state.value.inGroup)
    }

    @Test
    fun aKeyringLockedAtLaunchIsAskedAgainBeforeANewGroupStarts() {
        val memory = InMemorySyncSettingsStore(key = "k1", enabled = true)
        var locked = true
        val store = object : SyncSettingsStore by memory {
            override fun loadGroupKey(): String? = if (locked) error("Secure storage is locked") else memory.loadGroupKey()
        }
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Laptop", "192.168.1.5:53319", null, online = false)
        val vm = viewModel(engine, store)
        vm.start()
        assertTrue(vm.state.value.keyLost)
        assertTrue(vm.state.value.keyNotStored)

        locked = false
        vm.exchangeAll()
        assertEquals(listOf(null, "k1"), engine.starts.map { it.groupKey })
        assertFalse(vm.state.value.keyLost)
        assertFalse(vm.state.value.keyNotStored)
        assertEquals("k1", memory.loadGroupKey())
    }

    @Test
    fun aKeyThatCouldNotBeStoredIsStoredByTheNextPairing() {
        val memory = InMemorySyncSettingsStore()
        var available = false
        val store = object : SyncSettingsStore by memory {
            override fun saveGroupKey(key: String) = if (available) memory.saveGroupKey(key) else error("Secure storage unavailable")
        }
        val vm = viewModel(FakeSyncEngine(), store)
        vm.enable()
        vm.openPairing()
        assertTrue(vm.state.value.keyNotStored)

        available = true
        vm.openPairing()
        assertFalse(vm.state.value.keyNotStored)
        assertEquals("new-key", memory.loadGroupKey())
    }

    @Test
    fun pairingStoresTheGroupKeyAndDisableIsRemembered() {
        val engine = FakeSyncEngine()
        val store = InMemorySyncSettingsStore()
        val vm = viewModel(engine, store)
        vm.enable()
        assertNull(engine.starts.single().groupKey)

        vm.openPairing()
        assertEquals("ABCDE12345", vm.state.value.pairing?.code)
        assertEquals("new-key", store.loadGroupKey())

        vm.disable()
        assertFalse(store.isEnabled())
        assertEquals(1, engine.stops)
        vm.enable()
        assertEquals("new-key", engine.starts.last().groupKey)
    }

    @Test
    fun joinAddsDefaultPortAndSavesKey() {
        val engine = FakeSyncEngine()
        val store = InMemorySyncSettingsStore()
        val vm = viewModel(engine, store)
        vm.enable()
        vm.join(" 192.168.1.20 ", "abcde-12345")
        assertEquals("192.168.1.20:53319", engine.joinedAddress)
        assertEquals("joined-key", store.loadGroupKey())
        assertEquals("Joined the group of Laptop", vm.state.value.notice)
        // Pairing by code shows the other device's fingerprint to compare by eye.
        assertEquals("Laptop" to "7F3A-91C2", vm.state.value.joinedFingerprint)
        vm.dismissJoinedFingerprint()
        assertEquals(null, vm.state.value.joinedFingerprint)
    }

    @Test
    fun joiningWithEntriesAsksToMergeOrReplace() {
        val engine = FakeSyncEngine(hasEntries = true)
        val vm = viewModel(engine, InMemorySyncSettingsStore())
        vm.enable()
        vm.join("192.168.1.20", "ABCDE12345")
        assertEquals(null, engine.joinedAddress, "nothing happens before the answer")
        assertEquals("192.168.1.20:53319" to "ABCDE12345", vm.state.value.pendingJoin)
        vm.confirmJoin(replace = false)
        assertNull(vm.state.value.pendingJoin)
        assertFalse(engine.replaced)
        assertEquals("Joined the group of Laptop", vm.state.value.notice)

        val replacing = FakeSyncEngine(hasEntries = true)
        val other = viewModel(replacing, InMemorySyncSettingsStore())
        other.enable()
        other.join("192.168.1.20", "ABCDE12345")
        other.confirmJoin(replace = true)
        assertTrue(replacing.replaced)
        assertEquals(
            "Joined the group of Laptop. Your previous entries were saved to C:/Ledgera/backups/ledgera-before-sync-1.json",
            other.state.value.notice,
        )
        // Connecting to an already paired device by address never asks.
        val paired = FakeSyncEngine(hasEntries = true)
        val third = viewModel(paired, InMemorySyncSettingsStore())
        third.enable()
        third.join("127.0.0.1:53320", "")
        assertNull(third.state.value.pendingJoin)
        assertEquals("127.0.0.1:53320", paired.joinedAddress)
    }

    @Test
    fun joinWithoutCodeConnectsToAPairedDeviceByAddress() {
        val engine = FakeSyncEngine()
        val vm = viewModel(engine, InMemorySyncSettingsStore())
        vm.enable()
        vm.join("127.0.0.1:53320", "")
        assertEquals("127.0.0.1:53320", engine.joinedAddress)
        assertEquals("", engine.joinedCode)
        assertEquals("Connected to Laptop", vm.state.value.notice)
        // Already paired: nothing to compare.
        assertEquals(null, vm.state.value.joinedFingerprint)
    }

    @Test
    fun theNoticeOfAPairedDeviceLeavesWithIt() = runBlocking {
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Desktop", "10.0.0.3:53319", null, true)
        val vm = viewModel(engine)
        vm.enable()
        vm.openPairing()
        engine.pairingOpen = false
        engine.peers += SyncPeer("p2", "Laptop", "10.0.0.2:53319", null, true)
        vm.refreshNow()
        assertEquals("Device paired", vm.state.value.notice)

        engine.peers.removeAll { it.deviceId == "p2" }
        vm.refreshNow()
        assertNull(vm.state.value.notice)
    }

    @Test
    fun aDeviceThatLeavesTakesNoOtherNoticeAway() = runBlocking {
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Desktop", "10.0.0.3:53319", null, true)
        engine.peers += SyncPeer("p2", "Laptop", "10.0.0.2:53319", null, true)
        val vm = viewModel(engine)
        vm.enable()
        vm.join("10.0.0.2:53319", "")
        assertEquals("Connected to Laptop", vm.state.value.notice)
        engine.peers.removeAll { it.deviceId == "p1" }
        vm.refreshNow()
        assertEquals("Connected to Laptop", vm.state.value.notice)
    }

    @Test
    fun wrongCodeIsShownAsAFriendlyMessage() {
        val engine = FakeSyncEngine(joinError = SyncException(SyncErrorCode.WRONG_CODE))
        val vm = viewModel(engine)
        vm.enable()
        vm.join("10.0.0.2:53319", "0000000000")
        assertEquals("Wrong pairing code", vm.state.value.error)
        assertFalse(vm.state.value.busy)
    }

    @Test
    fun exchangeAllReportsBothDirections() {
        val engine = FakeSyncEngine(results = listOf(SyncPeerResult("p1", "Laptop", 4, null, sent = 2)))
        val vm = viewModel(engine)
        vm.enable()
        vm.exchangeAll()
        assertEquals("Exchange finished: received 4, sent 2", vm.state.value.notice)
    }

    @Test
    fun exchangeWithAGuestThatConnectsByItselfIsNotAnError() {
        val engine = FakeSyncEngine()
        engine.peerResult = SyncPeerResult("p1", "Linux VM", 0, null, waitsForPeer = true)
        val vm = viewModel(engine)
        vm.enable()
        vm.exchangeWith("p1")
        assertNull(vm.state.value.error)
        assertEquals("Linux VM cannot be reached from here: changes go when it connects", vm.state.value.notice)
    }

    @Test
    fun exchangeWithOneDeviceReportsItsCounts() {
        val engine = FakeSyncEngine()
        engine.peerResult = SyncPeerResult("p1", "Laptop", 1, null, sent = 3)
        val vm = viewModel(engine)
        vm.enable()
        vm.exchangeWith("p1")
        assertEquals("Laptop: received 1, sent 3", vm.state.value.notice)
        engine.peerResult = SyncPeerResult("p1", "Laptop", 0, null)
        vm.exchangeWith("p1")
        assertEquals("Laptop: already up to date", vm.state.value.notice)
        assertEquals(1, vm.state.value.lastResults.size)
    }

    @Test
    fun restoringAReplacedEditPutsItBack() {
        val engine = FakeSyncEngine()
        engine.conflicts += SyncConflict("records", "u1", "h1", "h2", "2026-12-17T10:00:00Z", id = 7)
        val vm = viewModel(engine)
        vm.enable()
        assertEquals(1, vm.state.value.conflicts.size)
        vm.restoreConflict(7)
        assertEquals(listOf(7L), engine.restored)
        assertTrue(vm.state.value.conflicts.isEmpty())
        assertEquals("Your version is back and will reach your other devices", vm.state.value.notice)
    }

    @Test
    fun keepingAReplacedEditHidesIt() {
        val engine = FakeSyncEngine()
        engine.conflicts += SyncConflict("records", "u1", "h1", "h2", "2026-12-17T10:00:00Z", id = 7)
        val vm = viewModel(engine)
        vm.enable()
        vm.dismissConflict(7)
        assertTrue(vm.state.value.conflicts.isEmpty())
    }

    @Test
    fun replacedEditsAreHandledAllAtOnce() {
        val engine = FakeSyncEngine()
        repeat(3) { engine.conflicts += SyncConflict("records", "u$it", "h1", "h2", "2026-12-17T10:00:00Z", id = it.toLong()) }
        engine.extraConflicts = 2_997
        val vm = viewModel(engine)
        vm.enable()
        assertEquals(3_000, vm.state.value.conflictTotal)
        vm.restoreAllConflicts()
        assertEquals("Restored: 3000. Your versions will reach your other devices", vm.state.value.notice)
        assertEquals(0, vm.state.value.conflictTotal)

        repeat(2) { engine.conflicts += SyncConflict("records", "v$it", "h1", "h2", "2026-12-17T10:00:00Z", id = 10L + it) }
        runBlocking { vm.refreshNow() }
        assertEquals(2, vm.state.value.conflictTotal)
        vm.dismissAllConflicts()
        assertTrue(vm.state.value.conflicts.isEmpty())
        assertEquals(0, vm.state.value.conflictTotal)
    }

    @Test
    fun breakdownGroupsTablesBySection() {
        val text = breakdown(
            listOf(SyncTableCount("records", 3), SyncTableCount("debts", 1), SyncTableCount("debt_payments", 2)),
        ) { it }
        assertEquals("Debt 3, Operations 3", text.split(", ").sorted().joinToString(", "))
    }

    @Test
    fun leavingTheGroupForgetsPeersAndKey() {
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Laptop", "10.0.0.2:53319", null, true)
        val store = InMemorySyncSettingsStore(key = "k1", enabled = true)
        val vm = viewModel(engine, store)
        vm.start()
        vm.leaveGroup()
        assertEquals(1, engine.left)
        assertNull(store.loadGroupKey())
        assertTrue(vm.state.value.peers.isEmpty())
        assertFalse(vm.state.value.inGroup)
    }

    @Test
    fun aKeyThatCannotBeDeletedDoesNotBringTheGroupBack() {
        val memory = InMemorySyncSettingsStore(key = "k1", enabled = true)
        var locked = false
        val store = object : SyncSettingsStore by memory {
            override fun clearGroupKey() = if (locked) error("Secure storage is locked") else memory.clearGroupKey()
        }
        val engine = FakeSyncEngine()
        val vm = viewModel(engine, store)
        vm.start()
        assertTrue(vm.state.value.inGroup)

        locked = true
        vm.leaveGroup()
        assertEquals("k1", memory.loadGroupKey())
        assertEquals(1, engine.left)
        assertFalse(vm.state.value.inGroup)

        // Nor does the next launch take it back; once storage works, the key is deleted.
        val next = viewModel(engine, store)
        next.start()
        assertNull(engine.starts.last().groupKey)
        assertFalse(next.state.value.inGroup)
        locked = false
        viewModel(engine, store).start()
        assertNull(memory.loadGroupKey())

        // A new group's key is stored and used as usual.
        next.openPairing()
        viewModel(engine, store).start()
        assertEquals("new-key", engine.starts.last().groupKey)
    }

    @Test
    fun aNewGroupReplacesAKeyThatCouldNotBeDeleted() {
        val memory = InMemorySyncSettingsStore(key = "k1", enabled = true)
        val store = object : SyncSettingsStore by memory {
            override fun clearGroupKey() = error("Secure storage refused")
        }
        val engine = FakeSyncEngine()
        val vm = viewModel(engine, store)
        vm.start()
        vm.leaveGroup()
        vm.openPairing()
        viewModel(engine, store).start()
        assertEquals("new-key", engine.starts.last().groupKey)
    }

    @Test
    fun aDeviceRevokedInAnotherProfileLosesThisOneBeforeAnythingIsSent() {
        val engine = FakeSyncEngine()
        val store = InMemorySyncSettingsStore(key = "k1", enabled = true)
        val profiles = FakeGroups(due = mutableListOf("lost"))
        viewModel(engine, store, profiles).start()
        assertEquals(listOf("k1" to listOf("lost")), engine.followed)
        assertEquals("followed-key", engine.starts.single().groupKey, "sync starts with the new key only")
        assertEquals("followed-key", store.loadGroupKey())
        assertTrue(profiles.due.isEmpty())
    }

    @Test
    fun aRevokeThatCouldNotBeFollowedKeepsSyncOffUntilTheNextTry() {
        val engine = FakeSyncEngine().apply { followFails = true }
        val profiles = FakeGroups(due = mutableListOf("lost"))
        val store = InMemorySyncSettingsStore(key = "k1", enabled = true)
        viewModel(engine, store, profiles).start()
        assertTrue(engine.starts.isEmpty(), "the revoked device still has the old key")
        assertEquals(listOf("lost"), profiles.due)
        engine.followFails = false
        viewModel(engine, store, profiles).start()
        assertEquals("followed-key", engine.starts.single().groupKey)
    }

    @Test
    fun aDeviceItsGroupLeftOutStartsAnywayToSaySo() {
        val engine = FakeSyncEngine().apply { leftOut = true }
        val profiles = FakeGroups(due = mutableListOf("lost"))
        viewModel(engine, InMemorySyncSettingsStore(key = "k1", enabled = true), profiles).start()
        assertEquals("k1", engine.starts.single().groupKey)
        assertEquals(listOf("lost"), profiles.due)
    }

    @Test
    fun aRevokeIsKeptForTheOtherProfiles() {
        val engine = FakeSyncEngine()
        val profiles = FakeGroups(others = listOf(ProfileGroup("spain", "Spain", "n1", "EUR", "k9", inCloud = false)))
        val vm = viewModel(engine, InMemorySyncSettingsStore(key = "k1", enabled = true), profiles)
        vm.start()
        vm.revokeDevice("p1")
        assertEquals(listOf("p1"), profiles.revoked)
        assertTrue(profiles.due.isEmpty(), "this profile has its new key")
        assertTrue("other profiles" in vm.state.value.notice!!)
    }

    @Test
    fun revokingADeviceKeepsTheNewKey() {
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Lost laptop", "10.0.0.2:53319", null, true)
        engine.peers += SyncPeer("p2", "Desktop", "10.0.0.3:53319", null, true)
        val store = InMemorySyncSettingsStore(key = "k1", enabled = true)
        val vm = viewModel(engine, store)
        vm.start()
        vm.revokeDevice("p1")
        assertEquals(listOf("p1"), engine.revoked)
        assertEquals("k2", store.loadGroupKey())
        assertEquals(listOf("p2"), vm.state.value.peers.map { it.deviceId })
        assertEquals(REVOKED_NOTICE, vm.state.value.notice)
    }

    @Test
    fun addressesAndCodesAreNormalized() {
        assertEquals("host:53319", normalizeSyncAddress("host"))
        assertEquals("host:1234", normalizeSyncAddress("host:1234"))
        assertEquals("[fe80::1]:53319", normalizeSyncAddress("[fe80::1]:53319"))
        assertEquals("[fe80::1]:53319", normalizeSyncAddress("fe80::1"))
        assertEquals("ABCDE-12345", formatPairingCode("ABCDE12345"))
    }

    @Test
    fun autoSyncIsOnByDefaultAndTheChoiceIsRemembered() {
        val engine = FakeSyncEngine()
        val store = InMemorySyncSettingsStore(key = "k1", enabled = true)
        val vm = viewModel(engine, store)
        vm.start()
        assertTrue(engine.starts.single().autoSync)
        assertTrue(vm.state.value.autoSync)

        vm.setAutoSync(false)
        assertFalse(store.isAutoSync())
        assertFalse(vm.state.value.autoSync)
        assertEquals(listOf(false), engine.autoSyncCalls)

        vm.disable()
        vm.enable()
        assertFalse(engine.starts.last().autoSync)
        assertFalse(vm.state.value.autoSync)
    }

    @Test
    fun syncProgressTextShowsSyncingOrMinutesSinceTheLastExchange() {
        assertEquals("Syncing…", syncProgressText(syncing = true, lastSyncSeconds = 100, nowSeconds = 1_000))
        assertEquals("Syncing… Changes left: 1200", syncProgressText(syncing = true, lastSyncSeconds = 100, nowSeconds = 1_000, left = 1200))
        assertEquals("Not synced yet", syncProgressText(syncing = false, lastSyncSeconds = 0, nowSeconds = 1_000))
        assertEquals("Synced just now", syncProgressText(syncing = false, lastSyncSeconds = 970, nowSeconds = 1_000))
        assertEquals("Synced 5 min ago", syncProgressText(syncing = false, lastSyncSeconds = 700, nowSeconds = 1_000))
        assertEquals("Synced just now", syncProgressText(syncing = false, lastSyncSeconds = 1_100, nowSeconds = 1_000))
    }

    @Test
    fun anUnusualPortIsNamedAsPartOfTheAddress() {
        assertEquals("Sync port: 53319", syncPortText(53319))
        assertTrue("uses port 50123" in syncPortText(50123))
    }

    @Test
    fun firewallHintWaitsAMinuteAndGoesAwayOnceADeviceIsHeard() {
        val running = SyncStatus(
            running = true, deviceId = "me", deviceName = "Laptop", port = 53319, paired = true,
            pairingOpen = false, pairingExpiresInSeconds = 0, discoveryActive = true, lastError = null,
        )
        val alone = SyncUiState(enabled = true, status = running, startedAtSeconds = 1_000)
        assertFalse(showFirewallHint(alone, nowSeconds = 1_030))
        assertTrue(showFirewallHint(alone, nowSeconds = 1_060))
        val heard = alone.copy(nearby = listOf(SyncNearbyDevice("d2", "Desktop", "10.0.0.2:53319", sameGroup = true, pairingOpen = false)))
        assertFalse(showFirewallHint(heard, nowSeconds = 1_060))
        assertFalse(showFirewallHint(alone.copy(status = null), nowSeconds = 1_060))
    }

    @Test
    fun syncPendingTextNamesTheClockWhenThatHoldsChangesBack() {
        assertNull(syncPendingText(pending = 0, clockAhead = 0))
        assertEquals(
            "Not applied yet: 3. They wait for related entries and apply after the next exchange.",
            syncPendingText(pending = 3, clockAhead = 0),
        )
        assertEquals(
            "Not applied yet: 3. Another device's clock is more than a day ahead: fix the date on it.",
            syncPendingText(pending = 3, clockAhead = 1),
        )
    }
}

private class FakeGroups(
    val due: MutableList<String> = mutableListOf(),
    private val others: List<ProfileGroup> = emptyList(),
) : ProfileGroups {
    val revoked = mutableListOf<String>()
    override fun others() = others
    override fun revoked(deviceId: String) { revoked += deviceId; due += deviceId }
    override fun revokesDue() = due.toList()
    override fun revokesDone() = due.clear()
}

private class FakeSyncEngine(
    private val joinError: Throwable? = null,
    private val results: List<SyncPeerResult> = emptyList(),
    private val hasEntries: Boolean = false,
) : LocalSyncEngine {
    var replaced = false
    val starts = mutableListOf<SyncStartRequest>()
    var stops = 0
    var running = false
    var pairingOpen = false
    var joinedAddress: String? = null
    var joinedCode: String? = null
    val peers = mutableListOf<SyncPeer>()
    val conflicts = mutableListOf<SyncConflict>()
    val restored = mutableListOf<Long>()
    var peerResult: SyncPeerResult? = null
    val autoSyncCalls = mutableListOf<Boolean>()

    private fun status() = SyncStatus(
        running = running, deviceId = "me", deviceName = starts.lastOrNull()?.deviceName.orEmpty(), port = 53319,
        paired = peers.isNotEmpty(), pairingOpen = pairingOpen, pairingExpiresInSeconds = if (pairingOpen) 120 else 0,
        discoveryActive = true, lastError = null,
    )

    override suspend fun startSync(request: SyncStartRequest): SyncStatus {
        starts += request
        running = true
        return status()
    }
    override suspend fun stopSync() { stops++; running = false }
    override suspend fun setAutoSync(enabled: Boolean) { autoSyncCalls += enabled }
    override suspend fun syncStatus(): SyncStatus? = if (running) status() else null
    override suspend fun openSyncPairing(): SyncPairing {
        pairingOpen = true
        return SyncPairing("ABCDE12345", 120, "new-key")
    }
    override suspend fun closeSyncPairing() { pairingOpen = false }
    override suspend fun joinSyncGroup(address: String, code: String): SyncJoinResult {
        joinError?.let { throw it }
        joinedAddress = address
        joinedCode = code
        return SyncJoinResult("joined-key", "p1", "Laptop", 0, peerFingerprint = "7F3A-91C2")
    }
    override suspend fun joinSyncGroupReplacing(address: String, code: String): SyncJoinResult {
        replaced = true
        return joinSyncGroup(address, code).copy(backupPath = "C:/Ledgera/backups/ledgera-before-sync-1.json")
    }
    override suspend fun ledgerHasEntries(): Boolean = hasEntries
    override suspend fun syncNow(): List<SyncPeerResult> = results
    override suspend fun syncWithPeer(deviceId: String): SyncPeerResult = peerResult!!
    override suspend fun syncConflicts(): List<SyncConflict> = conflicts.toList()
    override suspend fun restoreSyncConflict(id: Long) {
        restored += id
        conflicts.removeAll { it.id == id }
    }
    var extraConflicts = 0L
    override suspend fun syncConflictCount(): Long = conflicts.size + extraConflicts
    override suspend fun dismissAllSyncConflicts(): Long {
        val count = syncConflictCount()
        conflicts.clear()
        extraConflicts = 0
        return count
    }
    override suspend fun restoreAllSyncConflicts(): Pair<Long, Long> {
        val count = syncConflictCount()
        conflicts.clear()
        extraConflicts = 0
        return count to 0L
    }
    override suspend fun dismissSyncConflict(id: Long) {
        conflicts.removeAll { it.id == id }
    }
    override suspend fun syncPeers(): List<SyncPeer> = peers.toList()
    var left = 0
    override suspend fun leaveSyncGroup() {
        left++
        peers.clear()
    }
    override suspend fun startSyncGroup(): String = "own-key"
    val followed = mutableListOf<Pair<String, List<String>>>()
    var followFails = false
    var leftOut = false
    override suspend fun followRevokes(groupKey: String, deviceIds: List<String>): String {
        if (followFails) error("the ledger is busy")
        if (leftOut) throw SyncException(SyncErrorCode.KEY_CHANGED)
        followed += groupKey to deviceIds
        return "followed-key"
    }
    val revoked = mutableListOf<String>()
    override suspend fun revokeSyncDevice(deviceId: String): String {
        revoked += deviceId
        peers.removeAll { it.deviceId == deviceId }
        return "k2"
    }
}
