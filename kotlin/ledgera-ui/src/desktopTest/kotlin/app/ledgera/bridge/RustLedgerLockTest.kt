package app.ledgera.bridge

import app.ledgera.lock.BackupSecretException
import app.ledgera.lock.FakeStore
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerGate
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.LedgerRecoveryException
import app.ledgera.lock.ProtectionChange
import java.nio.file.Files
import kotlin.io.path.writeBytes
import kotlin.io.path.writeText
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking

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
            assertEquals(emptyList(), locked.names)
            assertFalse(RustLedgerLock.unlock(path, "00".repeat(32)))
            assertFailsWith<LedgerRecoveryException> { RustLedgerLock.recover(path, "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA") }

            RustLedgerLock.replaceLocked(path, backup = null, secret = null)
            assertEquals(LedgerFileKind.Missing, RustLedgerLock.lock(path).kind)
            assertEquals(1, folder.toFile().list().orEmpty().count { it.startsWith("ledgera.db.locked-") })
        } finally {
            folder.toFile().deleteRecursively()
        }
    }

    @Test
    fun aRealLedgerIsEncryptedCopiedGivenAnotherKeyAndDecrypted() = runBlocking {
        val folder = Files.createTempDirectory("ledgera-protection")
        try {
            val path = folder.resolve("ledgera.db").toString()
            val store = FakeStore()
            fun change(change: ProtectionChange) = assertFalse(
                LedgerProtection(path, RustLedgerLock, store, store, forgetUpdateCopies = {}, nowSeconds = { 0 }).apply(change).failed,
            )
            suspend fun <T> opened(use: suspend (RustEngineAdapter) -> T): T {
                assertEquals(LedgerDoor.Open, LedgerGate(path, RustLedgerLock, store, store).open())
                val engine = RustEngineAdapter(path)
                return try { use(engine) } finally { engine.close() }
            }
            RustLedgerLock.lock(path)
            opened { }
            val first = RustLedgerLock.newRecoveryKey()
            change(ProtectionChange.Encrypt(first))
            assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(path).kind)

            val copy = folder.resolve("copy.ledgera").toString()
            opened { engine ->
                val made = engine.exportFullBackup(copy, "long enough")
                assertEquals(made.checksum, engine.previewFullBackup(copy).checksum)
            }
            change(ProtectionChange.Renew(RustLedgerLock.newRecoveryKey()))
            opened { engine ->
                assertFalse(assertFailsWith<BackupSecretException> { engine.previewFullBackup(copy) }.wrong)
                assertTrue(assertFailsWith<BackupSecretException> { engine.previewFullBackup(copy, "a guess") }.wrong)
                engine.previewFullBackup(copy, "long enough")
                engine.importFullBackup(copy, first)
            }
            assertFailsWith<LedgerRecoveryException> { RustLedgerLock.recover(path, first) }

            change(ProtectionChange.Decrypt)
            assertEquals(LedgerFileKind.Plain, RustLedgerLock.lock(path).kind)
            assertTrue(store.ledgers.isEmpty())
            opened { }
        } finally {
            folder.toFile().deleteRecursively()
        }
    }

    @Test
    fun theCopiesNextToTheLedgerAreListedAndSaved() = runBlocking {
        val folder = Files.createTempDirectory("ledgera-copies")
        val engine = RustEngineAdapter(folder.resolve("ledgera.db").toString())
        try {
            assertEquals(emptyList(), engine.automaticBackups())
            Files.createDirectory(folder.resolve("backups"))
            val made = folder.resolve("backups/ledgera-before-sync-1767200000.json").toString()
            engine.exportFullBackup(made)
            val copy = engine.automaticBackups().single()
            assertEquals(1767200000L to false, copy.madeAt to copy.protected)
            val target = folder.resolve("saved.json").toString()
            engine.saveAutomaticBackup(copy.path, target)
            assertEquals(engine.previewFullBackup(made).checksum, engine.previewFullBackup(target).checksum)
        } finally {
            engine.close()
            folder.toFile().deleteRecursively()
        }
    }

    @Test
    fun aBackupThatFailsSaysWhyInTheWordsOfTheEngine() = runBlocking {
        val folder = Files.createTempDirectory("ledgera-damaged")
        val engine = RustEngineAdapter(folder.resolve("ledgera.db").toString())
        try {
            val damaged = folder.resolve("copy.json").also { it.writeText("{\"version\": 1, \"wall") }.toString()
            val nowhere = folder.resolve("missing/copy.json").toString()
            fun reason(failure: Throwable) = failure.message.orEmpty().lineSequence().first()

            val refusal = "The file is damaged or is not a Ledgera backup"
            assertEquals(refusal, reason(assertFailsWith<IllegalStateException> { engine.previewFullBackup(damaged) }))
            assertEquals(refusal, reason(assertFailsWith<IllegalStateException> { engine.importFullBackup(damaged) }))
            assertEquals(
                "The file could not be read",
                reason(assertFailsWith<IllegalStateException> { engine.previewFullBackup(nowhere) }),
            )
            assertEquals(
                "The file could not be saved",
                reason(assertFailsWith<IllegalStateException> { engine.exportFullBackup("$damaged/copy.json", null) }),
            )
        } finally {
            engine.close()
            folder.toFile().deleteRecursively()
        }
    }
}
