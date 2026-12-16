package app.ledgera.settings

import app.ledgera.bridge.LocalSyncEngine
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncPairing
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncPeerResult
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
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
        onChanges: () -> Unit = {},
    ) = SyncViewModel(
        engine = engine,
        store = store,
        deviceName = "Desk",
        scope = CoroutineScope(Dispatchers.Unconfined),
        onChangesReceived = { onChanges() },
        pollIntervalMillis = null,
        storeDispatcher = Dispatchers.Unconfined,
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
    fun backgroundChangesReloadTheOtherScreens() = runBlocking {
        val engine = FakeSyncEngine()
        var reloads = 0
        val vm = viewModel(engine, onChanges = { reloads++ })
        vm.enable()
        vm.refreshNow()
        assertEquals(0, reloads)

        engine.changesReceived = 3
        vm.refreshNow()
        assertEquals(1, reloads)
        vm.refreshNow()
        assertEquals(1, reloads)
    }

    @Test
    fun wrongCodeIsShownAsAFriendlyMessage() {
        val engine = FakeSyncEngine(joinError = IllegalStateException("POST /v1/pair -> 403: wrong code"))
        val vm = viewModel(engine)
        vm.enable()
        vm.join("10.0.0.2:53319", "0000000000")
        assertEquals("Wrong pairing code", vm.state.value.error)
        assertFalse(vm.state.value.busy)
    }

    @Test
    fun syncNowReportsReceivedChanges() {
        val engine = FakeSyncEngine(results = listOf(SyncPeerResult("p1", "Laptop", 4, null)))
        val vm = viewModel(engine)
        vm.enable()
        vm.syncNow()
        assertEquals("Sync finished: 4 changes received", vm.state.value.notice)
    }

    @Test
    fun leavingTheGroupForgetsPeersAndKey() {
        val engine = FakeSyncEngine()
        engine.peers += SyncPeer("p1", "Laptop", "10.0.0.2:53319", null, true)
        val store = InMemorySyncSettingsStore(key = "k1", enabled = true)
        val vm = viewModel(engine, store)
        vm.start()
        vm.leaveGroup()
        assertEquals(listOf("p1"), engine.forgotten)
        assertNull(store.loadGroupKey())
        assertNull(engine.starts.last().groupKey)
        assertFalse(vm.state.value.inGroup)
    }

    @Test
    fun addressesAndErrorsAreNormalized() {
        assertEquals("host:53319", normalizeSyncAddress("host"))
        assertEquals("host:1234", normalizeSyncAddress("host:1234"))
        assertEquals("[fe80::1]:53319", normalizeSyncAddress("[fe80::1]:53319"))
        assertEquals("[fe80::1]:53319", normalizeSyncAddress("fe80::1"))
        assertEquals("The device is not reachable", friendlySyncError("cannot resolve 10.0.0.9:53319: timed out"))
        assertEquals("Sync failed", friendlySyncError("SqliteError: disk I/O error"))
        assertEquals(
            "The device's certificate is not confirmed by your sync group: it may not be your device",
            friendlySyncError("127.0.0.1:53319: the device's certificate is not confirmed by this sync group"),
        )
        assertEquals(
            "No secure connection to the device: update Ledgera on both devices",
            friendlySyncError("10.0.0.2:53319: no secure connection: received corrupt message"),
        )
        assertEquals(
            "That device is not paired yet: enter its pairing code",
            friendlySyncError("the device at this address is not paired yet: enter the pairing code"),
        )
        assertEquals("This device is not paired yet", friendlySyncError("this device is not paired yet: enter the pairing code"))
        assertEquals("ABCDE-12345", formatPairingCode("ABCDE12345"))
    }
}

private class FakeSyncEngine(
    private val joinError: Throwable? = null,
    private val results: List<SyncPeerResult> = emptyList(),
) : LocalSyncEngine {
    val starts = mutableListOf<SyncStartRequest>()
    var stops = 0
    var running = false
    var pairingOpen = false
    var changesReceived = 0L
    var joinedAddress: String? = null
    var joinedCode: String? = null
    val peers = mutableListOf<SyncPeer>()
    val forgotten = mutableListOf<String>()

    private fun status() = SyncStatus(
        running = running, deviceId = "me", deviceName = starts.lastOrNull()?.deviceName.orEmpty(), port = 53319,
        paired = peers.isNotEmpty(), pairingOpen = pairingOpen, pairingExpiresInSeconds = if (pairingOpen) 120 else 0,
        discoveryActive = true, lastError = null, changesReceived = changesReceived,
    )

    override suspend fun startSync(request: SyncStartRequest): SyncStatus {
        starts += request
        running = true
        changesReceived = 0
        return status()
    }
    override suspend fun stopSync() { stops++; running = false }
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
    override suspend fun syncNow(): List<SyncPeerResult> = results
    override suspend fun syncPeers(): List<SyncPeer> = peers.toList()
    override suspend fun forgetSyncPeer(deviceId: String) {
        forgotten += deviceId
        peers.removeAll { it.deviceId == deviceId }
    }
}
