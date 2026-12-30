package app.ledgera.lock

import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.use
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

private const val PATH = "ledgera.db"
internal val NAMES = LedgerKeyNames(ledger = "ledger-1", person = "person-1")

internal class FakeLock(var lock: LedgerLock) : LedgerLockEngine {
    var replacedWith: String? = "nothing"
    var refusal: Exception? = null
    var ledgerKey = "ledger-key"
    /** The recovery key that opens the ledger. */
    var recoveryKey = "recovery"
    var backupsLeft = 0
    var conversionFails = false

    override fun lock(ledger: String) = lock
    override fun unlock(ledger: String, key: String) = key == ledgerKey
    override fun unlockAsPerson(ledger: String, personKey: String) =
        LedgerKeys(NAMES, "ledger-key", "person-key").takeIf { personKey == "person-key" }
    override fun recover(ledger: String, recoveryKey: String): LedgerKeys {
        if (recoveryKey != this.recoveryKey) throw LedgerRecoveryException("Wrong recovery key")
        return LedgerKeys(NAMES, "ledger-key", "person-key")
    }
    override fun replaceLocked(ledger: String, backup: String?, secret: String?) {
        refusal?.let { throw it }
        if (backup == "copy.ledgera" && secret != "password") throw BackupSecretException(wrong = secret != null)
        replacedWith = backup
    }

    override fun newRecoveryKey() = "AAAA-BBBB-CCCC-DDDD-0000-1111"
    override fun newKeys(recoveryKey: String) = object : LedgerNewKeys {
        private val typed = recoveryKey
        override val keys = LedgerKeys(LedgerKeyNames("ledger-2", "person-2"), "key of $recoveryKey", "person of $recoveryKey")
        override fun encrypt(ledger: String) = put(LedgerFileKind.Plain)
        override fun change(ledger: String) = put(LedgerFileKind.Encrypted)
        private fun put(expected: LedgerFileKind) {
            check(lock.kind == expected && !conversionFails)
            lock = LedgerLock(LedgerFileKind.Encrypted, listOf(keys.names))
            ledgerKey = keys.ledgerKey
            this@FakeLock.recoveryKey = typed
        }
    }
    override fun newKeysOfPerson(known: String, personKey: String) = error("one ledger only")
    override fun followers(ledgers: List<String>) = emptyList<LedgerFollower>()
    override fun follow(follower: LedgerFollower, personKey: String, newPersonKey: String) = Unit
    override fun decrypt(ledger: String) {
        check(!conversionFails)
        lock = LedgerLock(LedgerFileKind.Plain)
    }
    override fun protectBackups(ledger: String) = backupsLeft
    override fun removeUnfinished(ledger: String) = Unit
}

internal class FakeStore(var available: Boolean = true) : LedgerKeyStore, LedgerMarks {
    /** Takes a key and does not have it afterwards. */
    var forgetful = false
    val ledgers = mutableMapOf<String, String>()
    val people = mutableMapOf<String, String>()
    val paths = mutableMapOf<String, String>()

    private fun <T> asked(answer: () -> T): T = if (available) answer() else error("Secure storage unavailable")
    override fun ledgerKey(id: String) = asked { ledgers[id] }
    override fun saveLedgerKey(id: String, key: String) = asked { if (!forgetful) ledgers[id] = key }
    override fun personKey(id: String) = asked { people[id] }
    override fun savePersonKey(id: String, key: String) = asked { people[id] = key }
    override fun rememberedLedger(ledger: String) = paths[ledger]
    override fun rememberLedger(ledger: String, id: String?) { if (id == null) paths.remove(ledger) else paths[ledger] = id }
    override fun deleteLedgerKey(id: String) = asked { ledgers.remove(id); Unit }
    override fun deletePersonKey(id: String) = asked { people.remove(id); Unit }
    override fun isAvailable() = available
    var remindAt: Long? = null
    override fun reminder(ledger: String) = remindAt
    override fun setReminder(ledger: String, at: Long?) { remindAt = at }
    var cloudMark: String? = null
    override fun cloudKey() = cloudMark
    override fun setCloudKey(mark: String?) { cloudMark = mark }
    var behind = false
    override fun cloudBehind() = behind
    override fun setCloudBehind(behind: Boolean) { this.behind = behind }
    var plain = false
    override fun plainCopies(ledger: String) = plain
    override fun setPlainCopies(ledger: String, left: Boolean) { plain = left }
}

class LedgerGateTest {
    private val engine = FakeLock(LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES)))
    private val store = FakeStore()
    private val gate = LedgerGate(PATH, engine, store, store)

    @Test
    fun aPlainLedgerDoesNotTouchThePasswordStore() {
        store.available = false
        for (kind in listOf(LedgerFileKind.Missing, LedgerFileKind.Plain)) {
            engine.lock = LedgerLock(kind)
            assertEquals(LedgerDoor.Open, gate.open())
        }
        engine.lock = LedgerLock(LedgerFileKind.Damaged)
        assertEquals(LedgerDoor.Damaged, gate.open())
    }

    @Test
    fun theStoredKeyOpensTheLedgerAlsoWithoutItsKeyFile() {
        store.ledgers["ledger-1"] = "ledger-key"
        assertEquals(LedgerDoor.Open, gate.open())
        engine.lock = LedgerLock(LedgerFileKind.Encrypted)
        assertEquals(LedgerDoor.Open, gate.open())
        store.paths.clear()
        assertEquals(LedgerDoor.Locked(recoverable = false, storeFailed = false), gate.open())
    }

    @Test
    fun thePersonKeyOpensALedgerSeenForTheFirstTimeAndItsKeyIsKept() {
        store.ledgers["ledger-1"] = "a key that no longer fits"
        store.people["person-1"] = "person-key"
        assertEquals(LedgerDoor.Open, gate.open())
        assertEquals("ledger-key", store.ledgers["ledger-1"])
    }

    @Test
    fun afterAnUnfinishedChangeOfKeysTheOneThatFitsIsFound() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(LedgerKeyNames("ledger-2", "person-2"), NAMES))
        store.ledgers["ledger-2"] = "a key for a file that was never put in place"
        store.ledgers["ledger-1"] = "ledger-key"
        assertEquals(LedgerDoor.Open, gate.open())
        assertEquals("ledger-1", store.paths[PATH])
    }

    @Test
    fun aSilentStoreIsNotAMissingKey() {
        assertEquals(LedgerDoor.Locked(recoverable = true, storeFailed = false), gate.open())
        store.available = false
        assertEquals(LedgerDoor.Locked(recoverable = true, storeFailed = true), gate.open())
    }

    @Test
    fun theRecoveryKeyPutsTheKeysBack() {
        assertFailsWith<LedgerRecoveryException> { gate.recover("other") }
        assertTrue(store.ledgers.isEmpty())
        assertTrue(gate.recover("recovery"))
        assertEquals(LedgerDoor.Open, gate.open())
        assertEquals("person-key", store.people["person-1"])
        store.available = false
        assertFalse(gate.recover("recovery"))
    }
}

class LockedLedgerViewModelTest {
    private val engine = FakeLock(LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES)))
    private val store = FakeStore()
    private val opened = mutableListOf<String?>()
    private var syncLeft = 0

    private fun viewModel() = LockedLedgerViewModel(
        gate = LedgerGate(PATH, engine, store, store),
        locked = LedgerDoor.Locked(recoverable = true, storeFailed = false),
        scope = CoroutineScope(Dispatchers.Unconfined),
        dispatcher = Dispatchers.Unconfined,
        leavingSync = { replace ->
            replace()
            syncLeft++
        },
        onOpen = { opened += it },
    )

    @Test
    fun aWrongRecoveryKeyKeepsTheScreen() {
        val viewModel = viewModel()
        viewModel.recover("other")
        assertEquals("Wrong recovery key", viewModel.state.value.error)
        assertFalse(viewModel.state.value.busy)
        assertTrue(opened.isEmpty())
    }

    @Test
    fun recoveryOpensTheLedgerAndSaysWhenTheKeyIsNotKept() {
        val viewModel = viewModel()
        viewModel.recover("recovery")
        store.available = false
        viewModel.recover("recovery")
        assertEquals(2, opened.size)
        assertEquals(null, opened[0])
        assertTrue(opened[1]!!.startsWith("The key could not be saved"))
        assertEquals(0, syncLeft)
    }

    @Test
    fun tryingAgainNoticesTheStore() {
        val viewModel = viewModel()
        store.available = false
        viewModel.tryAgain()
        assertTrue(viewModel.state.value.storeFailed)
        store.available = true
        store.ledgers["ledger-1"] = "ledger-key"
        viewModel.tryAgain()
        assertEquals(listOf<String?>(null), opened)
    }

    @Test
    fun aProtectedBackupAsksForItsPasswordAndLeavesTheLedgerUntilItIsRight() {
        val viewModel = viewModel()
        viewModel.restore("copy.ledgera")
        assertEquals("copy.ledgera", viewModel.state.value.protectedBackup)
        assertEquals(null, viewModel.state.value.backupError)
        viewModel.restore("copy.ledgera", "guess")
        assertEquals("Wrong password or recovery key. One mistyped character is enough: compare it with what you saved", viewModel.state.value.backupError)
        assertTrue(opened.isEmpty())
        viewModel.restore("copy.ledgera", "password")
        assertEquals("copy.ledgera", engine.replacedWith)
        assertEquals(1, opened.size)
    }

    @Test
    fun thePasswordDialogOpensOnTheLockedScreen() {
        val viewModel = viewModel()
        viewModel.restore("copy.ledgera")
        // The first composition throws what a later one would only report to the window.
        ImageComposeScene(900, 700) { LockedLedgerScreen(viewModel) { null } }.use { it.render(0) }
    }

    @Test
    fun aNewLedgerLeavesSyncOnlyOnceItIsThere() {
        val viewModel = viewModel()
        engine.refusal = IllegalStateException("rename failed")
        viewModel.restore("backup.json")
        assertEquals("The backup could not be restored. The locked ledger was not changed", viewModel.state.value.error)
        assertEquals(0, syncLeft)
        engine.refusal = null
        viewModel.restore("backup.json")
        assertEquals("backup.json", engine.replacedWith)
        viewModel.startNew()
        assertEquals(null, engine.replacedWith)
        assertEquals(2, syncLeft)
        assertEquals(2, opened.size)
    }
}
