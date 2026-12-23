package app.ledgera.settings

import app.ledgera.bridge.CloudSyncEngine
import app.ledgera.model.CloudAccount
import app.ledgera.model.CloudDevice
import app.ledgera.model.CloudPairing
import app.ledgera.model.CloudSignIn
import app.ledgera.model.CloudStatus
import app.ledgera.model.SyncJoinResult
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AccountViewModelTest {
    private fun viewModel(
        engine: FakeCloudEngine,
        store: CloudSettingsStore = InMemoryCloudSettingsStore(),
        host: FakeHost = FakeHost(),
    ) = AccountViewModel(
        engine = engine,
        store = store,
        host = host,
        scope = CoroutineScope(Dispatchers.Unconfined),
        pollIntervalMillis = null,
        storeDispatcher = Dispatchers.Unconfined,
        receiveRetryMillis = 0,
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
        vm.close()
    }

    @Test
    fun aCancelledGoogleSignInIsNotAnError() {
        val engine = FakeCloudEngine()
        engine.googleFailure = "google sign-in was cancelled [relay:google_cancelled]"
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"))
        vm.signInWithGoogle({ error("no browser here") }, "done", "failed")
        assertEquals(AccountStage.SIGNED_OUT, vm.state.value.stage)
        assertNull(vm.state.value.error)
        assertNull(vm.state.value.googleUrl)
        assertFalse(vm.state.value.busy)

        engine.googleFailure = "the cloud server refused: google_disabled [relay:google_disabled]"
        vm.signInWithGoogle({}, "done", "failed")
        assertEquals("This server does not offer signing in with Google", vm.state.value.error)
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
        vm.close()
    }

    @Test
    fun aLaterDeviceWaitsForACodeAndJoins() {
        val engine = FakeCloudEngine(devices = listOf(device("me", current = true), device("laptop")), needsPairing = true)
        val host = FakeHost(running = true, key = false)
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

    @Test
    fun joiningWithEntriesAsksMergeOrReplace() {
        val engine = FakeCloudEngine(needsPairing = true)
        val host = FakeHost(running = true, key = false, entries = true)
        val vm = viewModel(engine, InMemoryCloudSettingsStore(default = "https://relay.example"), host)
        vm.setEmail("me@example.com")
        vm.requestCode()
        vm.signIn("123456")
        vm.join("ABCDE12345")
        assertNull(engine.joined)
        assertEquals("ABCDE12345", vm.state.value.pendingJoinCode)
        vm.confirmJoin(replace = true)
        assertEquals("ABCDE12345" to true, engine.joined)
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
    fun cloudErrorsAreShownInTheAppsWords() {
        assertEquals("Wrong sign-in code", friendlyCloudError("the cloud server refused: code_invalid [relay:code_invalid]"))
        assertEquals("The cloud server is not reachable", friendlyCloudError("x [relay:unreachable]"))
        assertEquals(
            "This email address is not valid: check it for typos",
            friendlyCloudError("the cloud server refused: email_invalid [relay:email_invalid]"),
        )
        assertEquals("Cloud sync failed", friendlyCloudError("the cloud server refused: http 500 [relay:other]"))
    }

    @Test
    fun cloudTimesAreShownAsDates() {
        assertEquals("2026-12-27 10:15", formatCloudTime(1_798_366_500))
        assertEquals("2000-02-29 23:59", formatCloudTime(951_868_799))
        assertEquals("—", formatCloudTime(0))
    }

    private fun device(id: String, current: Boolean = false) = CloudDevice(id, id.replaceFirstChar { it.uppercase() }, 0, 0, current)

    class FakeHost(var running: Boolean = true, var key: Boolean = false, val entries: Boolean = false) : CloudSyncHost {
        var adopted: String? = null
        override fun isRunning(): Boolean = running
        override suspend fun ensureRunning() { running = true }
        override fun hasGroupKey(): Boolean = key
        override suspend fun createGroupKey() { key = true }
        override suspend fun adoptGroupKey(key: String) { adopted = key; this.key = true }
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
        var signOuts = 0
        var syncs = 0
        /** What a manual exchange receives; 0 when the background pull took everything first. */
        var syncReceives = 3L
        /** Changes the background pull received, as the status counts them. */
        var backgroundReceived = 0L
        var onJoin: () -> Unit = {}
        var googleServer: String? = null
        var googlePage: Pair<String, String>? = null
        var googleFailure: String? = null
        var onGoogleFinish: () -> Unit = {}
        private var running = false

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
            googleFailure?.let { throw IllegalStateException(it) }
            return CloudSignIn("acc", "me@gmail.com", "me", "token")
        }
        override suspend fun startCloud(server: String, deviceToken: String): CloudStatus {
            starts += server to deviceToken
            running = true
            return status()
        }
        override suspend fun stopCloud() { running = false }
        override suspend fun cloudStatus(): CloudStatus? = if (running || signedOut) status() else null
        override suspend fun cloudAccount() = CloudAccount("acc", "me@example.com", devices, 5, 0, 100L * 1024 * 1024)
        override suspend fun cloudSignOut() { signOuts++; running = false }
        override suspend fun cloudSyncNow(): Pair<Long, Long> { syncs++; return 0L to syncReceives }
        override suspend fun openCloudPairing() = CloudPairing("ABCDE12345", 120)
        override suspend fun joinCloudGroup(code: String, replace: Boolean): SyncJoinResult {
            joined = code to replace
            onJoin()
            return SyncJoinResult("joined-key", "laptop", "Laptop", 0L, "", null)
        }

        private fun status() = CloudStatus(
            running = running && !signedOut,
            server = "https://relay.example",
            email = "me@example.com",
            online = true,
            signedOut = signedOut,
            needsPairing = needsPairing,
            received = backgroundReceived,
        )
    }
}
