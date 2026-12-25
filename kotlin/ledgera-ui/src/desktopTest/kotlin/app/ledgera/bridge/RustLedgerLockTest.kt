package app.ledgera.bridge

import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerRecoveryException
import java.nio.file.Files
import kotlin.io.path.writeBytes
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse

class RustLedgerLockTest {
    @Test
    fun theFileSaysWhetherItIsLocked() {
        val folder = Files.createTempDirectory("ledgera-lock")
        try {
            val ledger = folder.resolve("ledgera.db")
            val path = ledger.toString()
            assertEquals(LedgerFileKind.Missing, RustLedgerLock.lock(path).kind)

            ledger.writeBytes(Random(1).nextBytes(8192))
            val locked = RustLedgerLock.lock(path)
            assertEquals(LedgerFileKind.Encrypted, locked.kind)
            assertEquals(null, locked.names)
            assertFalse(RustLedgerLock.unlock(path, "00".repeat(32)))
            assertFailsWith<LedgerRecoveryException> { RustLedgerLock.recover(path, "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA") }

            RustLedgerLock.replaceLocked(path, backup = null)
            assertEquals(LedgerFileKind.Missing, RustLedgerLock.lock(path).kind)
            assertEquals(1, folder.toFile().list().orEmpty().count { it.startsWith("ledgera.db.locked-") })
        } finally {
            folder.toFile().deleteRecursively()
        }
    }
}
