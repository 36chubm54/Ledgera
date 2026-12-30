package app.ledgera.lock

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
        assertTrue(store.behind)
        engine.conversionFails = true
        assertTrue(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertTrue(store.behind)
        engine.conversionFails = false
        assertFalse(protection().apply(ProtectionChange.Renew(KEY)).failed)
        assertFalse(store.behind)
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
        protection().checkRecoveryKey(KEY)
        assertFalse(protection().reminderDue())
    }
}

class ProtectionViewModelTest {
    private val engine = FakeLock(LedgerLock(LedgerFileKind.Plain))
    private val cloud = FakeCloud()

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
        cloud.signedIn = false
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
        cloud.put("" to "cloud key")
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
        for ((signedIn, key) in listOf(false to null, true to null, true to "recovery")) {
            cloud.signedIn = signedIn
            key?.let { cloud.put("" to it) }
            val viewModel = viewModel()
            viewModel.renew()
            viewModel.next()
            viewModel.confirmNewKey(viewModel.newKey().answer())
            assertEquals(signedIn, assertIs<ProtectionChange.Renew>(viewModel.change.value).cloudHasKey)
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
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        cloud.put("" to "recovery")
        val viewModel = viewModel()
        viewModel.renew()
        viewModel.next()
        val answer = viewModel.newKey().answer()
        cloud.offline = true
        viewModel.confirmNewKey(answer)
        assertTrue(viewModel.state.value.error != null)
        assertNull(viewModel.change.value)
        cloud.offline = false
        viewModel.confirmNewKey(answer)
        assertEquals(KEY, cloud.keys[""])
        assertIs<ProtectionChange.Renew>(viewModel.change.value)
        // The program ended before the ledger got it: the card says so.
        assertEquals(RecoveryKeyMatch.CLOUD_NEWER, viewModel().keyMatch.value)
    }

    @Test
    fun oneWindowMakesTheTypedKeyTheOnlyOne() {
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES))
        cloud.put("" to "cloud key")
        val viewModel = viewModel()
        viewModel.oneKey()
        viewModel.useOneKey("other")
        assertTrue("opens neither" in viewModel.state.value.error.orEmpty())
        assertEquals(ProtectionDialog.OneKey, viewModel.state.value.dialog)
        viewModel.useOneKey("recovery")
        assertNull(viewModel.state.value.dialog)
        assertEquals("recovery", cloud.keys[""])
        assertNull(viewModel.change.value, "the ledger needs nothing")
        assertEquals(viewModel.state.value.notice, cloud.told)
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
        assertEquals("The recovery key is right: it opens this ledger", viewModel.state.value.notice)
        assertNull(runBlocking { viewModel.takeNotice() })
        cloud.put("" to "cloud key")
        viewModel.checkKey("recovery")
        assertTrue("not its copy in the cloud" in viewModel.state.value.error.orEmpty())
        viewModel.checkKey("cloud key")
        assertTrue("not this ledger" in viewModel.state.value.error.orEmpty())
        assertEquals(RecoveryKeyMatch.DIFFERENT, viewModel.keyMatch.value)
        assertEquals("cloud key", cloud.keys[""], "a check changes nothing")
        cloud.put("" to "recovery")
        viewModel.checkKey("recovery")
        assertTrue("and its copy in the cloud" in viewModel.state.value.notice.orEmpty())
        cloud.offline = true
        viewModel.checkKey("recovery")
        assertTrue("did not answer" in viewModel.state.value.notice.orEmpty())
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
