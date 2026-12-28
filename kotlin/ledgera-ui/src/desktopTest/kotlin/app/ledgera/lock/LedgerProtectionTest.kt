package app.ledgera.lock

import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.settings.BackupPassword
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

private const val LEDGER = "ledgera.db"
private const val KEY = "AAAA-BBBB-CCCC-DDDD-0000-1111"

class LedgerProtectionTest {
    private val engine = FakeLock(LedgerLock(LedgerFileKind.Plain))
    private val store = FakeStore()
    private var now = 1_000L
    private var updateCopies = 1
    private var updateCopiesStay = false

    private fun protection() = LedgerProtection(
        LEDGER,
        engine,
        store, store,
        forgetUpdateCopies = { if (updateCopiesStay) error("in use") else updateCopies = 0 },
        nowSeconds = { now },
    )

    private fun opens() = LedgerGate(LEDGER, engine, store, store).open() == LedgerDoor.Open

    @Test
    fun anEncryptedLedgerOpensByItselfAndItsOldCopiesAreGone() {
        val outcome = protection().apply(ProtectionChange.Encrypt(KEY))
        assertEquals(ProtectionOutcome("The ledger is encrypted"), outcome)
        assertTrue(opens())
        assertEquals(0, updateCopies)
        assertTrue(protection().encrypted)
    }

    @Test
    fun copiesThatStayedOpenAreMentioned() {
        updateCopiesStay = true
        val outcome = protection().apply(ProtectionChange.Encrypt(KEY))
        assertFalse(outcome.failed)
        assertTrue("could not be protected" in outcome.message)
        // Tried again at every opening until they are gone.
        protection().catchUp()
        assertTrue(store.plain)
        updateCopiesStay = false
        protection().catchUp()
        assertFalse(store.plain)
        assertEquals(0, updateCopies)
    }

    @Test
    fun aLostKeyFileIsNoticedUntilANewKeyIsMade() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted)
        store.ledgers["ledger-1"] = "ledger-key"
        store.rememberLedger(LEDGER, "ledger-1")
        store.setReminder(LEDGER, 0)
        assertTrue(opens())
        protection().catchUp()
        assertTrue(protection().keyFileLost)
        assertFalse(protection().reminderDue(), "there is no key to check")
        assertFalse(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertFalse(protection().keyFileLost)
        assertEquals(setOf("ledger-2"), store.ledgers.keys)
        assertTrue(opens())

        engine.lock = LedgerLock(LedgerFileKind.Encrypted)
        assertFalse(protection().apply(ProtectionChange.Decrypt).failed)
        assertTrue(store.ledgers.isEmpty())
        assertFalse(protection().keyFileLost)
    }

    @Test
    fun aKeyTheCloudDoesNotKnowIsMarkedUntilItDoes() {
        engine.conversionFails = true
        assertTrue(protection().apply(ProtectionChange.Encrypt(KEY, cloudHasKey = false)).failed)
        assertFalse(store.behind)
        engine.conversionFails = false
        assertFalse(protection().apply(ProtectionChange.Encrypt(KEY, cloudHasKey = false)).failed)
        assertTrue(protection().cloudBehind())
        engine.conversionFails = true
        assertTrue(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertTrue(protection().cloudBehind())
        engine.conversionFails = false
        assertFalse(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertFalse(protection().cloudBehind())
        assertFalse(protection().apply(ProtectionChange.Renew(KEY, cloudHasKey = false)).failed)
        assertTrue(protection().cloudBehind())
        protection().cloudHasLedgerKey()
        assertFalse(protection().cloudBehind())
    }

    @Test
    fun aStoreThatDoesNotKeepTheKeyLeavesTheLedgerPlain() {
        store.forgetful = true
        assertTrue(protection().apply(ProtectionChange.Encrypt(KEY)).failed)
        store.available = false
        assertTrue(protection().apply(ProtectionChange.Encrypt(KEY)).failed)
        assertEquals(LedgerFileKind.Plain, engine.lock.kind)
        assertEquals(1, updateCopies)
        assertTrue(store.people.isEmpty())
    }

    @Test
    fun aFailedConversionTakesItsKeysBack() {
        engine.conversionFails = true
        assertTrue(protection().apply(ProtectionChange.Encrypt(KEY)).failed)
        assertTrue(store.ledgers.isEmpty() && store.people.isEmpty())
        assertNull(store.remindAt)
    }

    @Test
    fun aNewKeyReplacesTheOldOneAndAFailureKeepsIt() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        store.ledgers["ledger-1"] = "ledger-key"
        store.people["person-1"] = "person-key"
        engine.conversionFails = true
        assertTrue(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertEquals(setOf("ledger-1"), store.ledgers.keys)
        assertTrue(opens())

        engine.conversionFails = false
        assertFalse(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertEquals(setOf("ledger-2"), store.ledgers.keys)
        assertEquals(setOf("person-2"), store.people.keys)
        assertTrue(opens())
    }

    @Test
    fun copiesThatStayedPlainAreProtectedAtTheNextOpening() {
        engine.backupsLeft = 1
        assertTrue("could not be protected" in protection().apply(ProtectionChange.Encrypt(KEY)).message)
        protection().catchUp()
        assertTrue(store.plain)
        engine.backupsLeft = 0
        protection().catchUp()
        assertFalse(store.plain)
        assertFalse(protection().apply(ProtectionChange.Decrypt).failed)
        engine.conversionFails = true
        assertTrue(protection().apply(ProtectionChange.Encrypt(KEY)).failed)
        assertFalse(store.plain)
    }

    @Test
    fun aFailedNewKeySaysWhenTheCloudHasItAlready() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        store.ledgers["ledger-1"] = "ledger-key"
        assertTrue(opens())
        engine.conversionFails = true
        val renew = ProtectionChange.Renew(KEY)
        assertTrue("still works" in protection().apply(renew).message)

        protection().cloudTookNewKey()
        assertTrue("the cloud already has the new one" in protection().apply(renew).message)
        store.forgetful = true
        assertTrue("the cloud already has the new one" in protection().apply(renew).message)
        // After a restart too, until both have the same key.
        assertTrue(protection().cloudAhead() != null)
        store.forgetful = false
        engine.conversionFails = false
        assertFalse(protection().apply(renew).failed)
        assertNull(protection().cloudAhead())
    }

    @Test
    fun aCrashAfterTheLedgerTookTheKeyLeavesNothingToTell() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        store.ledgers["ledger-1"] = "ledger-key"
        assertTrue(opens())
        protection().cloudTookNewKey()
        assertTrue(protection().cloudAhead() != null)
        store.rememberLedger(LEDGER, "ledger-2")
        assertNull(protection().cloudAhead())
    }

    @Test
    fun decryptingForgetsTheKeys() {
        protection().apply(ProtectionChange.Encrypt(KEY))
        assertFalse(protection().apply(ProtectionChange.Decrypt).failed)
        assertEquals(LedgerFileKind.Plain, engine.lock.kind)
        assertTrue(store.ledgers.isEmpty() && store.people.isEmpty() && store.paths.isEmpty())
        assertNull(store.remindAt)
    }

    @Test
    fun aLockedStoreDoesNotDecryptAnything() {
        protection().apply(ProtectionChange.Encrypt(KEY))
        store.available = false
        assertTrue(protection().apply(ProtectionChange.Decrypt).failed)
        assertEquals(LedgerFileKind.Encrypted, engine.lock.kind)
    }

    @Test
    fun theReminderComesOnceAfterAMonthAndStaysOnTheCardUntilTheCheck() {
        protection().apply(ProtectionChange.Encrypt(KEY))
        assertFalse(protection().reminderDue())
        now += LedgerProtection.REMIND_AFTER_SECONDS
        assertTrue(protection().takeReminder())
        assertFalse(protection().takeReminder())
        assertTrue(protection().reminderDue())
        protection().checkRecoveryKey("recovery")
        assertFalse(protection().reminderDue())
    }
}

class ProtectionViewModelTest {
    private val engine = FakeLock(LedgerLock(LedgerFileKind.Plain))
    private val cloud = FakeCloud()

    private class FakeCloud(var state: RecoveryKeyState? = null, var offline: Boolean = false) : CloudRecovery {
        var saved: String? = null
        private fun reach() { if (offline) throw SyncException(SyncErrorCode.SERVER_UNREACHABLE) }
        override suspend fun cloudRecoveryState() = reach().let { state }
        override suspend fun checkCloudRecovery(recoveryKey: String) {
            reach()
            if (recoveryKey != "cloud key") throw SyncException(SyncErrorCode.RECOVERY_WRONG)
        }
        override suspend fun saveCloudRecovery(recoveryKey: String) {
            reach()
            saved = recoveryKey
        }
    }

    private val store = FakeStore()

    private fun viewModel() = ProtectionViewModel(
        LedgerProtection(LEDGER, engine, store, store, forgetUpdateCopies = {}, nowSeconds = { 0 }),
        cloud,
        CoroutineScope(Dispatchers.Unconfined),
        Dispatchers.Unconfined,
    )

    private fun ProtectionViewModel.newKey() = assertIs<ProtectionDialog.NewKey>(state.value.dialog)

    private fun ProtectionDialog.NewKey.answer() = key.split('-')[group - 1]

    @Test
    fun nothingIsEncryptedUntilTheKeyIsTypedBack() {
        val viewModel = viewModel()
        viewModel.enable()
        viewModel.next()
        val dialog = viewModel.newKey()
        viewModel.confirmNewKey("ZZZZ")
        assertTrue(viewModel.state.value.error != null)
        assertNull(viewModel.change.value)
        viewModel.confirmNewKey(dialog.answer().lowercase().replace('0', 'o').replace('1', 'l'))
        val change = assertIs<ProtectionChange.Encrypt>(viewModel.change.value)
        assertEquals(KEY, change.recoveryKey)
        assertFalse(change.cloudHasKey, "nobody is signed in")
        assertNull(viewModel.state.value.dialog)
    }

    @Test
    fun theRecoveryKeyOfTheCloudServesTheLedgerToo() {
        cloud.state = RecoveryKeyState.SAVED
        val viewModel = viewModel()
        viewModel.enable()
        viewModel.next()
        assertEquals(ProtectionDialog.CloudKey, viewModel.state.value.dialog)
        viewModel.useCloudKey("another key")
        assertTrue("Wrong recovery key" in viewModel.state.value.error.orEmpty())
        assertNull(viewModel.change.value)
        viewModel.useCloudKey("cloud key")
        val change = assertIs<ProtectionChange.Encrypt>(viewModel.change.value)
        assertEquals("cloud key", change.recoveryKey)
        assertTrue(change.cloudHasKey)
    }

    @Test
    fun theLedgerRemembersThatTheCloudCouldNotBeAsked() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        for ((state, known) in listOf(null to false, RecoveryKeyState.NONE to true, RecoveryKeyState.SAVED to true)) {
            cloud.state = state
            val viewModel = viewModel()
            viewModel.renew()
            viewModel.next()
            viewModel.confirmNewKey(viewModel.newKey().answer())
            assertEquals(known, assertIs<ProtectionChange.Renew>(viewModel.change.value).cloudHasKey)
        }
    }

    @Test
    fun aChangeThatDidNotBeginCanBeDecidedAgain() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        val viewModel = viewModel()
        viewModel.confirmDisable()
        assertEquals(ProtectionChange.Decrypt, viewModel.change.value)
        viewModel.notChanged()
        assertNull(viewModel.change.value)
        assertTrue("was not changed" in viewModel.state.value.error.orEmpty())
        viewModel.confirmDisable()
        assertEquals(ProtectionChange.Decrypt, viewModel.change.value)
    }

    @Test
    fun aLostKeyFileIsSaidAtEveryStart() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted)
        repeat(2) {
            assertTrue(viewModel().state.value.keyFileLost)
            assertTrue("Make a new one" in runBlocking { viewModel().takeNotice() }.orEmpty())
        }
    }

    @Test
    fun aNewKeyGoesToTheCloudFirst() {
        store.rememberLedger(LEDGER, "ledger-1")
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        cloud.state = RecoveryKeyState.SAVED
        val viewModel = viewModel()
        viewModel.renew()
        viewModel.next()
        val answer = viewModel.newKey().answer()
        cloud.offline = true
        viewModel.confirmNewKey(answer)
        assertTrue(viewModel.state.value.error != null)
        assertNull(viewModel.change.value)
        assertNull(store.ahead)
        cloud.offline = false
        viewModel.confirmNewKey(answer)
        assertEquals(KEY, cloud.saved)
        assertEquals("ledger-1", store.ahead)
        assertIs<ProtectionChange.Renew>(viewModel.change.value)
        // The program ended before the ledger got it: the card says so.
        assertTrue("the cloud already has the new one" in viewModel().state.value.error.orEmpty())
    }

    @Test
    fun checkingTellsWhetherTheKeyIsRight() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        val viewModel = viewModel()
        viewModel.check()
        viewModel.checkKey("other")
        assertTrue("Wrong recovery key" in viewModel.state.value.error.orEmpty())
        viewModel.checkKey("recovery")
        assertNull(viewModel.state.value.dialog)
        assertTrue(viewModel.state.value.notice != null)
        assertNull(runBlocking { viewModel.takeNotice() })
    }

    @Test
    fun theCardKeepsTheReminderUntilTheKeyIsChecked() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        store.setReminder(LEDGER, 0L - 1)
        assertTrue("still have" in runBlocking { viewModel().takeNotice() }.orEmpty())
        // Later starts: no notice any more, but the card still asks.
        val viewModel = viewModel()
        assertNull(runBlocking { viewModel.takeNotice() })
        viewModel.look()
        assertTrue(viewModel.state.value.reminder)
        viewModel.checkKey("other")
        assertTrue(viewModel.state.value.reminder)
        viewModel.checkKey("recovery")
        viewModel.look()
        assertFalse(viewModel.state.value.reminder)
    }

    @Test
    fun aPasswordHasEightCharactersAndIsTypedTwice() {
        assertEquals("The password needs at least 8 characters", BackupPassword.problem("short", "short"))
        assertEquals("The passwords are not the same", BackupPassword.problem("long enough", "long enoug"))
        assertNull(BackupPassword.problem("aaaaaaaa", "aaaaaaaa"))
        val emoji = "\uD83D\uDE00"
        assertTrue(BackupPassword.problem(emoji.repeat(4), emoji.repeat(4)) != null)
        assertNull(BackupPassword.problem(emoji.repeat(8), emoji.repeat(8)))
        assertTrue(BackupPassword.strength("aaaaaaaa").startsWith("Weak"))
        assertEquals("Strong password", BackupPassword.strength("correct horse battery"))
    }
}
