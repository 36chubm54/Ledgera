package app.ledgera.bridge

import app.ledgera.model.SyncStartRequest
import kotlinx.coroutines.runBlocking
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class RustSyncAdapterTest {
    @Test
    fun startPairStopThroughUniFfi() = runBlocking {
        val dbPath = Files.createTempDirectory("ledgera-sync-adapter").resolve("ledger.db").toString()
        val adapter = RustEngineAdapter(dbPath)
        try {
            val started = adapter.startSync(SyncStartRequest(deviceName = "Test desktop", groupKey = null, discovery = false))
            assertTrue(started.running)
            assertFalse(started.paired)
            assertTrue(started.port > 0)

            val pairing = adapter.openSyncPairing()
            assertEquals(10, pairing.code.length)
            assertTrue(pairing.groupKey.isNotBlank())
            // The short TLS fingerprint shown next to the code is this device's own.
            assertEquals(9, pairing.fingerprint.length)
            val status = adapter.syncStatus()!!
            assertEquals(pairing.fingerprint, status.fingerprint)
            // Showing a code is not pairing: no device has joined yet.
            assertFalse(status.paired)
            assertTrue(status.pairingOpen)
            assertEquals(emptyList(), adapter.syncPeers())
            assertEquals(emptyList(), adapter.syncConflicts())

            // Pairing by one tap: nobody asks, and nothing is being asked.
            adapter.lookAroundForSync()
            assertNull(adapter.askedToPair())
            assertNull(adapter.takeGivenGroup())
            adapter.cancelAsking()

            // Restart with the stored key: the device stays in its group.
            adapter.stopSync()
            assertNull(adapter.syncStatus())
            val restarted = adapter.startSync(SyncStartRequest("Test desktop", pairing.groupKey, discovery = false))
            assertTrue(restarted.running)
            assertFalse(restarted.paired)
            assertEquals(started.deviceId, restarted.deviceId)
        } finally {
            adapter.stopSync()
        }
    }
}
