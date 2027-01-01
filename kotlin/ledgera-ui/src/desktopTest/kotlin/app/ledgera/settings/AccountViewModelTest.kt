package app.ledgera.settings

import app.ledgera.bridge.CloudSyncEngine
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.model.CloudAccess
import app.ledgera.model.CloudAccount
import app.ledgera.model.CloudDevice
import app.ledgera.model.CloudPairing
import app.ledgera.model.CloudSignIn
import app.ledgera.model.CloudStatus
import app.ledgera.lock.FakeLock
import app.ledgera.lock.FakeStore
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerLock
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.NAMES
import app.ledgera.lock.LedgerLockEngine
import app.ledgera.lock.LedgerRecoveryException
import app.ledgera.lock.RecoveryKeyMatch
import app.ledgera.model.ProfileGroup
import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.SavedLedger
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncLoading
import app.ledgera.shell.NoSettingsFileActions
import app.ledgera.ui.inFormScene
import java.util.TimeZone
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AccountViewModelTest {
    private fun viewModel(
        engine: FakeCloudEngine,
        store: CloudSettingsStore = InMemoryCloudSettingsStore(),
        host: FakeHost = FakeHost(),
        protection: LedgerProtection? = null,
        restorer: ProfileRestorer? = null,
    ) = AccountViewModel(
        engine = engine,
        store = store,
        host = host,
        scope = CoroutineScope(Dispatchers.Unconfined),
        pollIntervalMillis = null,
        storeDispatcher = Dispatchers.Unconfined,
        receiveRetryMillis = 0,
        protection = protection,
        restorer = { restorer },
    )

    @Test
    fun googleSignInOpensTheBrowserAndSignsIn() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true)))
        val host = FakeHost(running = false, key = false)
        val store = InMemoryCloudSettingsStore(default = "https://relay.example")
        val vm = viewModel(engine, store, host)
        val opened = mutableListOf<String>()
        engine.onGoogleFinish = { assertEquals("https://accounts.google.com/x", vm.state.value.googleUrl) }
        vm.signInWithGoogle(opened::add, "done", "failed")
        assertEquals(listOf("https://accounts.google.com/x"), opened)
        assertEquals("https://relay.example", engine.googleServer)
        assertEquals("done" to "failed", engine.googlePage)
        assertTrue(host.running, "local-network sync runs under cloud sync")
        assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
        assertEquals("me@gmail.com", vm.state.value.email)
        assertEquals("token", store.loadDeviceToken())
        assertNull(vm.state.value.googleUrl)
        assertTrue(host.key)
        vm.hold()
    }

    @Test
    fun aCancelledGoogleSignInIsNotAnError() {
        val engine = FakeCloudEngine()
        engine.googleFailure = SyncErrorCode.GOOGLE_CANCELLED
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"))
        vm.signInWithGoogle({ error("no browser here") }, "done", "failed")
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        assertNull(vm.state.value.error)
        assertNull(vm.state.value.googleUrl)
        assertFalse(vm.state.value.busy)

        engine.googleFailure = SyncErrorCode.GOOGLE_DISABLED
        vm.signInWithGoogle({}, "done", "failed")
        assertEquals("This server does not offer signing in with Google", vm.state.value.error)
    }

    @Test
    fun anUpdateStopsTheCloudAndACalledOffOneBringsItBack() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true)))
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example", token = "token"))
        vm.start()
        assertTrue(engine.running)

        vm.hold()
        runBlocking { vm.stopService() }
        assertFalse(engine.running)

        vm.release(resume = true)
        runBlocking { vm.refreshNow() }
        assertTrue(engine.running)
        assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
        vm.hold()
    }

    @Test
    fun theCloudStartsLaterWhenTheAppStartsWithoutANetwork() {
        val engine = FakeCloudEngine()
        engine.startFailure = SyncErrorCode.SERVER_UNREACHABLE
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example", token = "token"))
        vm.start()
        assertEquals("The cloud server is not reachable", vm.state.value.error)
        assertFalse(engine.running)

        engine.startFailure = null
        runBlocking { vm.wake() }
        assertTrue(engine.running)
        assertNull(vm.state.value.error)
        vm.hold()
    }

    @Test
    fun withoutProfilesTheChosenLedgerGoesIntoTheOpenOne() {
        val engine = FakeCloudEngine(needsPairing = true)
        engine.copies = listOf(SavedLedger("one", "k1", "KZT", "Home"), SavedLedger("two", "k2", "KZT", "Work"))
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example", token = "token"))
        vm.start()
        assertFalse(vm.holdsProfiles)
        vm.restore(KEY)
        val offer = vm.state.value.restoreOffer!!
        assertTrue(offer.onlyOne)
        vm.confirmRestore(listOf(offer.missing.last()), "Ledger")
        assertNull(vm.state.value.error)
        assertEquals("two", engine.restored?.first)
        vm.hold()
    }

    @Test
    fun startStaysSignedOutWithoutAToken() {
        val engine = FakeCloudEngine()
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"))
        vm.start()
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        assertEquals("https://relay.example", vm.state.value.server)
        assertTrue(engine.starts.isEmpty())
    }

    @Test
    fun startResumesCloudSyncWithTheStoredToken() {
        val engine = FakeCloudEngine()
        val host = FakeHost(running = false, key = true)
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val vm = viewModel(engine, store, host)
        vm.start()
        assertTrue(host.running, "local-network sync starts first")
        assertEquals(listOf("https://relay.example" to "t1"), engine.starts)
        assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
        assertEquals("me@example.com", vm.state.value.email)
    }

    @Test
    fun theFirstDeviceOfAnAccountStartsTheGroup() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true)))
        val host = FakeHost(running = false, key = false)
        val store = InMemoryCloudSettingsStore()
        val vm = viewModel(engine, store, host)
        vm.setServer("https://relay.example")
        vm.setEmail(" me@example.com ")
        vm.requestCode()
        assertEquals(AccountStage.CODE_SENT, vm.state.value.stage)
        assertEquals("me@example.com", engine.codeRequests.single().second)
        assertEquals("We sent a code to me@example.com", vm.state.value.notice)

        vm.signIn("123 456")
        assertEquals("123456", engine.signedInWith)
        assertEquals("token", store.loadDeviceToken())
        assertEquals("https://relay.example", store.server())
        assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
        assertTrue(host.key, "no other device to pair with: this one makes the key")
        vm.hold()
    }

    @Test
    fun aLaterDeviceWaitsForACodeAndJoins() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val host = FakeHost(running = true, key = false).apply { groupExists = true }
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), host)
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        assertFalse(host.key)
        assertTrue(vm.state.value.needsPairing)

        engine.needsPairing = false
        vm.join("abcde-12345")
        assertEquals("ABCDE12345" to false, engine.joined)
        assertTrue(host.key)
        assertEquals("joined-key", host.adopted)
        assertEquals("Joined the group of Laptop", vm.state.value.notice)
        assertFalse(vm.state.value.receiving)
        assertTrue(engine.syncs > 0, "the group's ledger is pulled right away")
    }

    @Test
    fun aJoinStopsWaitingOnceTheBackgroundPullBroughtTheLedger() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), FakeHost(running = true, key = false))
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        engine.needsPairing = false
        engine.syncReceives = 0
        engine.backgroundReceived = 0
        engine.onJoin = { engine.backgroundReceived = 7 }
        vm.join("ABCDE12345")
        assertEquals(1, engine.syncs, "no more manual exchanges once the ledger came")
        assertFalse(vm.state.value.receiving)
    }

    /** The other device tells how much it sends: the join ends when all of it is here. */
    @Test
    fun aJoinShowsHowFarTheLedgerIs() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val host = FakeHost(running = true, key = false).apply { groupExists = true }
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), host)
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        engine.received = 40
        val seen = mutableListOf<Pair<Int?, Boolean>>()
        host.loads = listOf(SyncLoading(null), SyncLoading(40))
        host.onLoad = {
            // It has the key by now, and its form stays all the same.
            engine.needsPairing = false
            kotlinx.coroutines.runBlocking { vm.refreshNow() }
            seen += vm.state.value.loading?.percent to vm.state.value.showsJoinForm
        }
        vm.join("ABCDE12345")
        assertEquals(listOf<Pair<Int?, Boolean>>(null to true, 40 to true), seen)
        assertNull(vm.state.value.loading)
        assertFalse(vm.state.value.showsJoinForm)
        assertEquals(0, engine.syncs, "nothing is left to wait for")
        assertEquals("Joined the group of Laptop", vm.state.value.notice)
    }

    @Test
    fun aCancelledJoinLeavesTheDeviceWhereItWas() {
        val engine = FakeCloudEngine()
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val host = FakeHost(running = true, key = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        vm.openJoin()
        host.loads = listOf(SyncLoading(40))
        host.onLoad = {
            assertTrue(vm.state.value.joinOpen)
            vm.cancelLoad()
            assertTrue(vm.state.value.cancelling)
        }
        vm.join("ABCDE12345")
        assertNull(host.adopted)
        assertFalse(vm.state.value.joinOpen || vm.state.value.cancelling || vm.state.value.busy)
        assertEquals(LOAD_CANCELLED_NOTICE, vm.state.value.notice)
        assertEquals(0, engine.syncs)
    }

    @Test
    fun aJoinWhoseLoadBrokeOffSaysThatTheLedgerIsOnItsWay() {
        val engine = FakeCloudEngine().apply { unfinished = true }
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val vm = viewModel(engine, store, FakeHost(running = true, key = true))
        vm.start()
        vm.openJoin()
        vm.join("ABCDE12345")
        assertEquals(0, engine.syncs)
        assertTrue("still on its way" in vm.state.value.notice.orEmpty())
    }

    @Test
    fun joiningWithEntriesAsksMergeOrReplace() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val host = FakeHost(running = true, key = false, entries = true).apply { groupExists = true }
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), host)
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        vm.join("ABCDE12345")
        assertNull(engine.joined)
        assertTrue(vm.state.value.askJoinMode)
        vm.confirmJoin(replace = true)
        assertEquals("ABCDE12345" to true, engine.joined)
    }

    @Test
    fun aDeviceInAGroupJoinsAnotherOneByCode() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop"))).apply { backup = "copy" }
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val host = FakeHost(running = true, key = true, entries = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        assertFalse(vm.state.value.needsPairing)
        val asked = engine.recoveryStateCalls

        vm.openJoin()
        assertTrue(vm.state.value.joinOpen)
        vm.join("abcde-12345")
        assertNull(engine.joined, "entries of its own: merge or replace comes first")
        assertTrue(vm.state.value.askJoinMode)
        assertFalse(vm.state.value.joinOpen)
        vm.confirmJoin(replace = false)
        assertEquals("ABCDE12345" to false, engine.joined)
        assertEquals("joined-key", host.adopted)
        assertTrue(engine.recoveryStateCalls > asked, "the recovery copy of the new group is another one")
    }

    @Test
    fun aRefusedCodeLeavesTheJoinWindowOpen() {
        val engine = FakeCloudEngine().apply { onJoin = { throw SyncException(SyncErrorCode.WRONG_CODE) } }
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val host = FakeHost(running = true, key = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        vm.openJoin()
        vm.join("ABCDE12345")
        assertTrue(vm.state.value.joinOpen)
        assertTrue(vm.state.value.error != null)
        assertNull(host.adopted)
        engine.onJoin = {}
        vm.join("ABCDE12345")
        assertFalse(vm.state.value.joinOpen)
        assertEquals("joined-key", host.adopted)
    }

    @Test
    fun aRevokedDeviceIsSignedOutAndForgetsItsToken() {
        val engine = FakeCloudEngine()
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val vm = viewModel(engine, store, FakeHost(running = true, key = true))
        vm.start()
        engine.signedOut = true
        kotlinx.coroutines.runBlocking { vm.refreshNow() }
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        assertNull(store.loadDeviceToken())
        assertEquals("This device was signed out of the cloud. Sign in again to sync through it", vm.state.value.notice)
    }

    @Test
    fun aDeviceRevokedWhileItWasClosedIsAskedToSignInAgain() {
        val engine = FakeCloudEngine().apply { startFailure = SyncErrorCode.SIGNED_OUT }
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val vm = viewModel(engine, store, FakeHost(running = true, key = true))
        vm.start()
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        assertNull(store.loadDeviceToken())
        assertEquals("This device was signed out of the cloud. Sign in again to sync through it", vm.state.value.notice)
    }

    @Test
    fun signOutKeepsTheServerAndEmailForNextTime() {
        val engine = FakeCloudEngine()
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val vm = viewModel(engine, store, FakeHost(running = true, key = true))
        vm.start()
        vm.signOut()
        assertEquals(1, engine.signOuts)
        assertNull(store.loadDeviceToken())
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        assertEquals("me@example.com", vm.state.value.email)
        assertEquals("https://relay.example", vm.state.value.server)
    }

    @Test
    fun inputIsCheckedBeforeAnyRequest() {
        val engine = FakeCloudEngine()
        val vm = viewModel(engine)
        vm.setEmail("me@example.com")
        vm.requestCode()
        assertEquals("Enter the server address: it must start with https://", vm.state.value.error)
        vm.setServer("https://relay.example")
        vm.setEmail("  ")
        vm.requestCode()
        assertEquals("Enter your email address", vm.state.value.error)
        for (wrong in listOf("not an email", "me@example", "me@example.com.", "me@.example.com", "me@a@b.com")) {
            vm.setEmail(wrong)
            vm.requestCode()
            assertEquals("This email address is not valid: check it for typos", vm.state.value.error, wrong)
        }
        assertTrue(engine.codeRequests.isEmpty())
        vm.setEmail(" Me@Mail.example.kz ")
        vm.requestCode()
        assertEquals(listOf("https://relay.example" to "Me@Mail.example.kz"), engine.codeRequests)
    }

    @Test
    fun aRecoveryKeyIsShownOnceAndFollowsTheAccount() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true)))
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), FakeHost(key = true))
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        assertEquals(RecoveryKeyState.NONE, vm.state.value.recoveryKeyState)
        assertEquals(0, engine.recoveryStateCalls, "no copy: nothing to ask")

        vm.createRecoveryKey()
        assertEquals(KEY, vm.state.value.newRecoveryKey)
        assertEquals(RecoveryKeyState.SAVED, vm.state.value.recoveryKeyState)
        vm.recoveryKeySaved("C:/keys/ledgera-recovery-key.txt")
        assertEquals("The recovery key was saved to C:/keys/ledgera-recovery-key.txt", vm.state.value.notice)
        vm.dismissRecoveryKey()
        assertNull(vm.state.value.newRecoveryKey)

        // Polling does not ask again while the copy stays.
        val asked = engine.recoveryStateCalls
        kotlinx.coroutines.runBlocking { vm.refreshNow() }
        assertEquals(asked, engine.recoveryStateCalls)

        // Another device moved to a new group key and dropped the copy.
        engine.backup = null
        kotlinx.coroutines.runBlocking { vm.refreshNow() }
        assertEquals(RecoveryKeyState.NONE, vm.state.value.recoveryKeyState)

        vm.createRecoveryKey()
        vm.dismissRecoveryKey()
        vm.deleteRecoveryKey()
        assertNull(engine.backup)
        assertEquals(RecoveryKeyState.NONE, vm.state.value.recoveryKeyState)
        assertEquals("The recovery key was deleted", vm.state.value.notice)
        vm.hold()
    }

    private val lock = FakeLock(LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES)))
    private val marks = FakeStore()

    @Test
    fun anEncryptedLedgerSharesItsRecoveryKeyWithTheCloud() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true)))
        val protection = LedgerProtection("ledgera.db", lock, marks, marks, forgetUpdateCopies = {}, nowSeconds = { 0 })
        val vm = viewModel(engine, signedInStore(), FakeHost(key = true), protection)
        vm.start()
        vm.createRecoveryKey()
        assertNull(vm.state.value.newRecoveryKey, "there is one already")
        assertNull(engine.savedKey)
        runBlocking { protection.agreement.align(vm, "recovery") }
        assertEquals("recovery", engine.savedKey)
        assertEquals(RecoveryKeyState.SAVED, vm.state.value.recoveryKeyState)
        assertEquals(RecoveryKeyMatch.SAME, vm.keyMatch.value)

        // Another device made a new key: seen at the next look, without knowing the key.
        runBlocking { vm.refreshNow() }
        engine.keyIds = mapOf("" to "id-of-another")
        runBlocking { vm.refreshNow() }
        assertEquals(RecoveryKeyMatch.SAME, vm.keyMatch.value)
        runBlocking { repeat(150) { vm.refreshNow() } }
        assertEquals(RecoveryKeyMatch.CLOUD_CHANGED, vm.keyMatch.value)
        vm.signOut()
        assertEquals(RecoveryKeyMatch.UNKNOWN, vm.keyMatch.value)
        vm.hold()
    }

    @Test
    fun aProfileBesideAnEncryptedOneMakesNoSecondKey() {
        val engine = FakeCloudEngine()
        val locks = object : LedgerLockEngine by lock {
            override fun lock(ledger: String) = if (ledger == "other.db") lock.lock else LedgerLock(LedgerFileKind.Plain)
        }
        val protection = LedgerProtection("ledgera.db", locks, marks, marks, {}, { 0 }, others = { listOf("other.db") })
        val vm = viewModel(engine, signedInStore(), FakeHost(key = true), protection)
        vm.start()
        vm.createRecoveryKey()
        assertNull(vm.state.value.newRecoveryKey)
        assertNull(engine.savedKey)
        assertTrue(vm.state.value.hasLedgerKey)
        runBlocking {
            assertFailsWith<LedgerRecoveryException> { protection.agreement.align(vm, "other") }
            assertNull(engine.savedKey)
            assertNull(protection.agreement.align(vm, "recovery"))
        }
        assertEquals("recovery", engine.savedKey)
        vm.hold()
    }

    @Test
    fun aNewDeviceRestoresTheGroupWithTheRecoveryKey() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        engine.backup = "saved"
        val host = FakeHost(running = true, key = false).apply { groupExists = true }
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), host)
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        assertTrue(vm.state.value.needsPairing)
        assertEquals(true, vm.state.value.account?.hasKeyBackup)

        vm.restore("ABCD-EFGH")
        assertEquals("A recovery key has 24 letters and digits: check it for typos", vm.state.value.error)
        assertNull(engine.restored)

        engine.needsPairing = false
        vm.restore(KEY.lowercase().replace('-', ' '))
        assertEquals("" to false, engine.restored)
        assertEquals(KEY.replace("-", ""), engine.openedWith)
        assertEquals("restored-key", host.adopted)
        assertEquals(
            "Restored with the recovery key. The ledger arrives when another device of the account goes online",
            vm.state.value.notice,
        )
    }

    @Test
    fun aRestoreOnALedgerWithEntriesAsksToMergeOrReplace() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        engine.backup = "saved"
        val host = FakeHost(key = false, entries = true).apply { groupExists = true }
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), host)
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        vm.restore(KEY)
        assertTrue(vm.state.value.askJoinMode)
        assertNull(engine.restored)
        vm.confirmJoin(replace = true)
        assertEquals("" to true, engine.restored)
        assertNull(engine.joined, "a recovery key is not sent as a pairing code")
        assertFalse(vm.state.value.askJoinMode)
    }

    @Test
    fun aDeviceLeftOutOfItsGroupJoinsAgainWithoutTheMergeQuestion() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), FakeHost(running = true, key = true, entries = true))
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        vm.restore(KEY)
        assertFalse(vm.state.value.askJoinMode)
        assertEquals("" to false, engine.restored)
        vm.hold()
    }

    @Test
    fun severalDevicesAreToldThatSigningInIsNotEnough() {
        for ((names, told) in listOf(listOf("me") to false, listOf("me", "laptop") to true)) {
            val engine = FakeCloudEngine(devices = names.map { device(it, current = it == "me") })
            val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
            val vm = viewModel(engine, store, FakeHost(running = true, key = true))
            vm.start()
            inFormScene({ AccountSection(vm, NoSettingsFileActions) }) {
                assertTrue(shows("Devices of the account"))
                assertEquals(told, shows("Signing in does not share the ledger by itself"), "$names")
            }
            vm.hold()
        }
    }

    @Test
    fun revokingADeviceSaysThatTheRecoveryKeyNoLongerWorks() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")))
        engine.backup = "saved"
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val host = FakeHost(running = true, key = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        vm.revokeDevice("laptop")
        assertEquals(listOf("laptop"), host.revoked)
        assertEquals(REVOKED_WITH_RECOVERY_NOTICE, vm.state.value.notice)
        // The server still has the old copy until the exchange deletes it.
        assertEquals(RecoveryKeyState.STALE, vm.state.value.recoveryKeyState)
        vm.createRecoveryKey()
        assertEquals(RecoveryKeyState.SAVED, vm.state.value.recoveryKeyState)
        vm.hold()
    }

    @Test
    fun leavingTheGroupSignsOutOfTheCloud() {
        val engine = FakeCloudEngine()
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val host = FakeHost(running = true, key = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        runBlocking { host.listener!!.run { onLeavingGroup(); onGroupLeft(left = true) } }
        assertEquals(1, engine.signOuts)
        assertNull(store.loadDeviceToken())
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        vm.hold()
    }

    @Test
    fun aNewGroupIsStartedOnlyWhenAsked() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val store = InMemoryCloudSettingsStore(server = "https://relay.example", email = "me@example.com", token = "t1")
        val host = FakeHost(running = true, key = false).apply { groupExists = true }
        val vm = viewModel(engine, store, host)
        vm.start()
        assertEquals(0, host.startedNew)
        vm.startNewGroup()
        assertEquals(1, host.startedNew)
        vm.hold()
    }

    private fun signedInStore(participates: Boolean = true, others: Boolean = false) = SharedStore(participates, others)

    private class SharedStore(var here: Boolean, val others: Boolean) : CloudSettingsStore by InMemoryCloudSettingsStore(
        server = "https://relay.example", email = "me@example.com", token = "t1",
    ) {
        override fun participates() = here
        override fun setParticipates(participates: Boolean) { here = participates }
        override fun othersParticipate() = others
    }

    @Test
    fun aProfileOutsideTheCloudSendsNothingUntilItIsTurnedOn() {
        val engine = FakeCloudEngine()
        val host = FakeHost(running = false, key = false)
        val store = signedInStore(participates = false, others = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        runBlocking { vm.refreshNow() }
        assertEquals(AccountStage.PROFILE_OFF, vm.state.value.stage)
        assertTrue(engine.starts.isEmpty())
        assertFalse(host.running)

        vm.turnOn()
        assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
        assertTrue(store.here && host.running && host.key)
        assertEquals("https://relay.example" to "t1", engine.starts.first())
        vm.hold()
    }

    @Test
    fun turningOneProfileOffKeepsTheOthersSignedIn() {
        val engine = FakeCloudEngine()
        val store = signedInStore(others = true)
        val host = FakeHost(key = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        runBlocking { host.listener!!.run { onLeavingGroup(); onGroupLeft(left = true) } }
        assertEquals(AccountStage.PROFILE_OFF, vm.state.value.stage)
        assertFalse(store.here || engine.running)
        assertEquals("t1", store.loadDeviceToken())
        assertEquals(0, engine.signOuts)
    }

    @Test
    fun theCloudGoesOnWhenTheGroupStayed() {
        for (others in listOf(true, false)) {
            val engine = FakeCloudEngine()
            val store = signedInStore(others = others)
            val host = FakeHost(running = true, key = true)
            val vm = viewModel(engine, store, host)
            vm.start()
            runBlocking { host.listener!!.onLeavingGroup() }
            assertFalse(store.here || engine.running)
            assertEquals(AccountStage.PROFILE_OFF, vm.state.value.stage)

            runBlocking { host.listener!!.onGroupLeft(left = false) }
            assertTrue(store.here && engine.running)
            assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
            assertEquals("t1", store.loadDeviceToken())
            assertEquals(0, engine.signOuts)
            vm.hold()
        }
    }

    @Test
    fun aProfileWithoutTheCloudStaysWithoutItWhenTheGroupStayed() {
        val engine = FakeCloudEngine()
        val store = signedInStore(participates = false, others = true)
        val host = FakeHost(running = true, key = true)
        val vm = viewModel(engine, store, host)
        vm.start()
        runBlocking { host.listener!!.run { onLeavingGroup(); onGroupLeft(left = false) } }
        assertEquals(AccountStage.PROFILE_OFF, vm.state.value.stage)
        assertFalse(store.here || engine.running)
    }

    @Test
    fun aDeviceRevokedOutsideTheCloudLeavesTheAccountToo() {
        val engine = FakeCloudEngine()
        val host = FakeHost(key = true)
        viewModel(engine, signedInStore(participates = false, others = true), host).start()
        runBlocking { host.listener!!.onRevoked("lost") }
        assertEquals(listOf("lost"), engine.signedOutDevices)
    }

    @Test
    fun anErasedProfileGoesOffAndComesBackOnlyByHand() {
        val engine = FakeCloudEngine()
        val store = signedInStore(others = true)
        val vm = viewModel(engine, store, FakeHost(key = true))
        vm.start()
        engine.erased = true
        runBlocking { vm.refreshNow() }
        assertEquals(AccountStage.PROFILE_OFF, vm.state.value.stage)
        assertFalse(store.here)
        assertEquals("This profile was erased from the cloud on another device. Its data stays here", vm.state.value.notice)

        vm.turnOn()
        assertEquals(AccountStage.SIGNED_IN, vm.state.value.stage)
        assertFalse(engine.erased)
        vm.eraseFromCloud()
        assertEquals(1, engine.erasures)
        assertEquals(AccountStage.PROFILE_OFF, vm.state.value.stage)
    }

    @Test
    fun oneRecoveryKeyOpensEveryProfileInTheCloud() {
        val engine = FakeCloudEngine()
        val host = FakeHost(key = true)
        host.others = listOf(
            ProfileGroup("spain", "Spain", "n1", "EUR", "k1", inCloud = true),
            ProfileGroup("work", "Work", "n2", "KZT", "k2", inCloud = false),
        )
        val vm = viewModel(engine, signedInStore(), host)
        vm.start()
        vm.createRecoveryKey()
        assertEquals(KEY, engine.savedKey)
        assertEquals(listOf("", "n1"), engine.savedLedgers)
        vm.hold()
    }

    @Test
    fun theRecoveryKeyOffersTheProfilesOfTheAccount() {
        val engine = FakeCloudEngine(needsPairing = true)
        engine.copies = listOf(
            SavedLedger("", "k0", "KZT", ""), SavedLedger("n1", "k1", "EUR", "Spain"), SavedLedger("n2", "k2", "USD", ""),
        )
        val made = mutableListOf<SavedLedger>()
        val restorer = object : ProfileRestorer {
            override suspend fun restoreProfiles(ledgers: List<SavedLedger>): List<String> { made += ledgers; return emptyList() }
            override suspend fun nameOpenProfile(name: String) = error("this copy has no name")
        }
        val host = FakeHost(key = false).apply { groupExists = true }
        host.others = listOf(ProfileGroup("spain", "Spain", "n1", "EUR", "k1", inCloud = true))
        val vm = viewModel(engine, signedInStore(), host, restorer = restorer)
        vm.start()
        vm.restore(KEY)
        val offer = vm.state.value.restoreOffer!!
        assertEquals(setOf("n1"), offer.here)
        assertEquals(listOf("", "n2"), offer.missing.map { it.ledger })
        assertNull(engine.restored, "nothing is taken before the choice")

        vm.confirmRestore(offer.missing, unnamed = "My ledger")
        assertNull(vm.state.value.restoreOffer)
        assertEquals("" to false, engine.restored, "the open ledger waits for its own group")
        assertEquals(listOf("n2" to "My ledger"), made.map { it.ledger to it.name })
        vm.hold()
    }

    @Test
    fun theAccountIsLentWithoutThisProfileInItsWay() {
        val engine = FakeCloudEngine()
        val vm = viewModel(engine, signedInStore(), FakeHost(key = true))
        vm.start()
        val token = runBlocking { vm.lend { access -> access.token.also { assertFalse(engine.running) } } }
        assertEquals("t1", token)
        runBlocking { vm.refreshNow() }
        assertTrue(engine.running)
        vm.hold()
    }

    @Test
    fun timesFollowTheClockAndTheRegion() {
        val region = RegionFormatRuntime.regionCode
        val zone = TimeZone.getDefault()
        try {
            TimeZone.setDefault(TimeZone.getTimeZone("Asia/Almaty"))
            RegionFormatRuntime.regionCode = "KZ"
            assertEquals("27.12.2026 15:15", formatCloudTime(1_798_366_500))
            // 20:15 in UTC is already the next day there.
            assertEquals("28.12.2026 01:15", formatSyncTime("2026-12-27T20:15:30.123Z"))
            RegionFormatRuntime.regionCode = "US"
            assertEquals("12/27/2026 15:15", formatCloudTime(1_798_366_500))
            assertEquals("—", formatCloudTime(0))
            assertEquals("garbage", formatSyncTime("garbage"))
        } finally {
            TimeZone.setDefault(zone)
            RegionFormatRuntime.regionCode = region
        }
    }

    @Test
    fun cloudSpaceFollowsTheRegion() {
        val region = RegionFormatRuntime.regionCode
        try {
            RegionFormatRuntime.regionCode = "KZ"
            assertEquals("12,5", megabytes(13_107_200))
            RegionFormatRuntime.regionCode = "US"
            assertEquals("12.5", megabytes(13_107_200))
        } finally {
            RegionFormatRuntime.regionCode = region
        }
    }

    private companion object {
        const val KEY = "ABCD-EFGH-JKMN-PQRS-TVWX-YZ01"
    }

    private fun device(id: String, current: Boolean = false) = CloudDevice(id, id.replaceFirstChar { it.uppercase() }, 0, 0, current)

    class FakeHost(var running: Boolean = true, var key: Boolean = false, val entries: Boolean = false) : CloudSyncHost {
        /** Another device of the account has a group with this ledger. */
        var groupExists = false
        var adopted: String? = null
        override fun isRunning(): Boolean = running
        override suspend fun ensureRunning() { running = true }
        override fun hasGroupKey(): Boolean = key
        override suspend fun createGroupKey() {
            if (groupExists) throw SyncException(SyncErrorCode.GROUP_EXISTS)
            key = true
        }
        override suspend fun adoptGroupKey(key: String) { adopted = key; this.key = true }
        /** What a load shows, one after the other. */
        var loads = emptyList<SyncLoading>()
        var onLoad: () -> Unit = {}
        private var cancelled = false
        override suspend fun entering(show: (SyncLoading) -> Unit, enter: suspend () -> SyncJoinResult): SyncJoinResult? {
            loads.forEach { show(it); onLoad() }
            return if (cancelled) null else enter()
        }
        override fun cancelLoad() { cancelled = true }
        var startedNew = 0
        override suspend fun startNewGroup() { startedNew++; key = true }
        val revoked = mutableListOf<String>()
        override suspend fun revokeFromGroup(deviceId: String): String {
            revoked += deviceId
            return if (listener?.onKeyReplaced() == true) REVOKED_WITH_RECOVERY_NOTICE else REVOKED_NOTICE
        }
        var open = ProfileGroup("main", "", "", "KZT", "key", inCloud = true)
        var others = emptyList<ProfileGroup>()
        override fun openLedger() = open
        override suspend fun otherLedgers() = others
        var listener: CloudSyncListener? = null
        override fun listen(listener: CloudSyncListener) { this.listener = listener }
        override suspend fun ledgerHasEntries(): Boolean = entries
    }

    class FakeCloudEngine(
        private val devices: List<CloudDevice> = listOf(CloudDevice("me", "Me", 0, 0, true)),
        var needsPairing: Boolean = false,
    ) : CloudSyncEngine {
        val codeRequests = mutableListOf<Pair<String, String>>()
        val starts = mutableListOf<Pair<String, String>>()
        var signedInWith: String? = null
        var joined: Pair<String, Boolean>? = null
        var signedOut = false
        var startFailure: SyncErrorCode? = null
        var signOuts = 0
        var syncs = 0
        /** What a manual exchange receives; 0 when the background pull took everything first. */
        var syncReceives = 3L
        /** Changes the background pull received, as the status counts them. */
        var backgroundReceived = 0L
        var onJoin: () -> Unit = {}
        /** What the join itself brought; 0 from an earlier build. */
        var received = 0L
        var unfinished = false
        var googleServer: String? = null
        var googlePage: Pair<String, String>? = null
        var googleFailure: SyncErrorCode? = null
        var onGoogleFinish: () -> Unit = {}
        /** The account's recovery copy; null when there is none. */
        var backup: String? = null
        var restored: Pair<String, Boolean>? = null
        var recoveryStateCalls = 0
        var running = false
            private set

        override suspend fun requestCloudCode(server: String, email: String) { codeRequests += server to email }
        override suspend fun cloudSignIn(server: String, email: String, code: String): CloudSignIn {
            signedInWith = code
            return CloudSignIn("acc", email, "me", "token")
        }
        override suspend fun beginGoogleSignIn(server: String): String {
            googleServer = server
            return "https://accounts.google.com/x"
        }
        override suspend fun finishGoogleSignIn(signedInText: String, failedText: String): CloudSignIn {
            googlePage = signedInText to failedText
            onGoogleFinish()
            googleFailure?.let { throw SyncException(it) }
            return CloudSignIn("acc", "me@gmail.com", "me", "token")
        }
        override suspend fun startCloud(access: CloudAccess, resume: Boolean): CloudStatus {
            startFailure?.let { throw SyncException(it) }
            starts += access.server to access.token
            if (resume) erased = false
            running = true
            return status()
        }
        override suspend fun stopCloud() { running = false }
        override suspend fun cloudStatus(): CloudStatus? = if (running || signedOut) status() else null
        override suspend fun cloudAccount(access: CloudAccess) =
            CloudAccount("acc", "me@example.com", devices, 5, 0, 100L * 1024 * 1024, hasKeyBackup = backup != null)
        override suspend fun newRecoveryKey(): String = KEY
        var savedKey: String? = null
        var savedLedgers = emptyList<String>()
        override suspend fun saveRecoveryKey(access: CloudAccess, recoveryKey: String, ledgers: List<SavedLedger>): Long {
            backup = "copy"
            savedKey = recoveryKey
            savedLedgers = ledgers.map { it.ledger }
            return 0
        }
        var keyIds: Map<String, String>? = null
        override suspend fun recoveryKeyIds(access: CloudAccess): Map<String, String> =
            keyIds ?: if (backup == null) emptyMap() else mapOf("" to "id-of-$savedKey")
        /** What the recovery key opens. */
        var copies = listOf(SavedLedger("", "saved-key", "KZT", ""))
        var openedWith: String? = null
        override suspend fun savedLedgers(access: CloudAccess, recoveryKey: String) = copies.also { openedWith = recoveryKey }
        override suspend fun deleteRecoveryKey(access: CloudAccess) { backup = null }
        override suspend fun recoveryKeyState(): RecoveryKeyState {
            recoveryStateCalls++
            return if (backup != null) RecoveryKeyState.SAVED else RecoveryKeyState.NONE
        }
        override suspend fun restoreCloudGroup(saved: SavedLedger, replace: Boolean): SyncJoinResult {
            restored = saved.ledger to replace
            return SyncJoinResult("restored-key", "", "", 0L, "", null)
        }
        var erased = false
        var erasures = 0
        override suspend fun eraseCloudLedger() { erasures++ }
        val signedOutDevices = mutableListOf<String>()
        override suspend fun cloudSignOutDevice(access: CloudAccess, deviceId: String) { signedOutDevices += deviceId }
        override suspend fun cloudSignOut(access: CloudAccess) { signOuts++; running = false }
        override suspend fun cloudSyncNow(): Pair<Long, Long> { syncs++; return 0L to syncReceives }
        override suspend fun openCloudPairing() = CloudPairing("ABCDE12345", 120)
        override suspend fun joinCloudGroup(code: String, replace: Boolean): SyncJoinResult {
            joined = code to replace
            onJoin()
            return SyncJoinResult("joined-key", "laptop", "Laptop", received, "", null, unfinished)
        }

        private fun status() = CloudStatus(
            running = running && !signedOut,
            server = "https://relay.example",
            email = "me@example.com",
            online = true,
            signedOut = signedOut,
            erased = erased,
            needsPairing = needsPairing,
            received = backgroundReceived,
        )
    }
}
