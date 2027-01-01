package app.ledgera.settings

import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.use
import app.ledgera.bridge.LocalSyncEngine
import app.ledgera.model.SyncAskLook
import app.ledgera.model.SyncAskProgress
import app.ledgera.model.SyncAskStarted
import app.ledgera.model.SyncAskWant
import app.ledgera.model.SyncAsked
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncLoading
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncPeerResult
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.shell.onUiThread
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.theme.LedgeraTheme
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class TapPairingTest {
    private val engine = AskEngine()
    private val store = InMemorySyncSettingsStore()
    private val laptop = SyncNearbyDevice("d2", "Laptop", "10.0.0.2:53319", sameGroup = false, pairingOpen = false, asks = true)

    private fun viewModel(store: SyncSettingsStore = this.store) = SyncViewModel(
        engine = engine,
        store = store,
        deviceName = "Phone",
        scope = CoroutineScope(Dispatchers.Unconfined),
        pollIntervalMillis = null,
        askIntervalMillis = null,
        storeDispatcher = Dispatchers.Unconfined,
        searchRetryMillis = 20,
    )

    private fun searching() = viewModel().also { it.beginSearch() }

    private fun SyncViewModel.follow() = runBlocking { followAsks() }

    private fun question(want: SyncAskWant, replaces: Boolean = false, leaves: List<String> = emptyList()) =
        SyncAsked("q1", "Laptop", "482 913", want, 55, replaces = replaces, leaves = leaves)

    @Test
    fun theOpenPageLooksForDevicesAndLeavesSyncOff() {
        val vm = searching()
        assertTrue(vm.state.value.searching)
        assertFalse(vm.state.value.enabled)
        assertFalse(store.isEnabled())
        assertEquals(1, engine.lookedAround)

        vm.endSearch()
        assertFalse(engine.running)
        assertFalse(vm.state.value.searching)
        assertNull(vm.state.value.status)
    }

    @Test
    fun syncSwitchedOffInAGroupStaysOff() {
        val vm = viewModel(InMemorySyncSettingsStore(key = "k1", enabled = false))
        vm.beginSearch()
        assertEquals(0, engine.starts)
        assertFalse(vm.state.value.searching)
    }

    @Test
    fun secureStorageThatFailsDoesNotStopTheSearch() {
        val broken = object : SyncSettingsStore by store {
            override fun loadGroupKey(): String? = error("Secure storage unavailable")
        }
        val vm = viewModel(broken)
        vm.beginSearch()
        assertTrue(vm.state.value.searching)
    }

    @Test
    fun aSearchThatCouldNotStartIsTriedAgain() = runBlocking {
        engine.startError = IllegalStateException("database is locked")
        val vm = searching()
        assertFalse(vm.state.value.searching)
        assertNotNull(vm.state.value.error)
        engine.startError = null
        val found = withTimeout(5_000) { vm.state.first { it.searching && it.error == null } }
        assertNotNull(found.status)
        assertEquals(1, engine.lookedAround)
    }

    @Test
    fun aSearchThatCouldNotStartEndsWithThePage() = runBlocking {
        engine.startError = IllegalStateException("database is locked")
        val vm = searching()
        vm.endSearch()
        engine.startError = null
        delay(200)
        assertFalse(engine.running)

        // Back on the page: it runs, and the old error is gone.
        vm.beginSearch()
        assertTrue(vm.state.value.searching)
        assertNull(vm.state.value.error)
    }

    @Test
    fun theSwitchKeepsTheSearchRunning() {
        val vm = searching()
        vm.enable()
        assertTrue(store.isEnabled())
        assertFalse(vm.state.value.searching)
        vm.endSearch()
        assertTrue(engine.running)
        assertEquals(1, engine.starts)
    }

    /** By code it would not read the ledger either. */
    @Test
    fun aDeviceThatCannotReadThisLedgerIsToBeUpdated() {
        val vm = searching()
        engine.look = engine.look.copy(want = SyncAskWant.GIVE)
        engine.startAskError = SyncException(SyncErrorCode.PEER_OUTDATED)
        vm.connect(laptop)
        val failed = assertIs<OutgoingAsk.Failed>(vm.pairing.value.outgoing)
        assertEquals(syncErrorText(SyncErrorCode.PEER_OUTDATED), failed.reason)
        assertNull(failed.byCode)
    }

    @Test
    fun anEmptyDeviceTakesTheLedgerWithOneTap() {
        val vm = searching()
        vm.connect(laptop)
        val waiting = assertIs<OutgoingAsk.Waiting>(vm.pairing.value.outgoing)
        assertEquals("482 913", waiting.number)

        engine.progress = SyncAskProgress.Waiting(31)
        vm.follow()
        assertEquals(31, assertIs<OutgoingAsk.Waiting>(vm.pairing.value.outgoing).secondsLeft)

        engine.progress = SyncAskProgress.Allowed
        vm.follow()
        assertNull(vm.pairing.value.outgoing)
        assertEquals("group-key", store.loadGroupKey())
        assertTrue(store.isEnabled())
        assertTrue(vm.state.value.enabled)
        assertEquals("Connected to Laptop", vm.state.value.notice)
        vm.endSearch()
        assertTrue(engine.running)
    }

    @Test
    fun theTappedDeviceShowsHowFarTheLedgerIs() = runBlocking {
        val vm = searching()
        vm.connect(laptop)
        assertEquals(laptop, vm.pairing.value.asking)
        assertEquals("Waiting…", askingText(assertNotNull(vm.pairing.value.outgoing)))
        assertFalse(vm.pairing.value.transferring)

        val gate = CompletableDeferred<Unit>()
        engine.finishGate = gate
        engine.loading = SyncLoading(null)
        engine.progress = SyncAskProgress.Allowed
        val following = launch(Dispatchers.Default) { vm.followAsks() }
        withTimeout(5_000) { vm.pairing.first { it.transferring } }
        assertEquals("Loading…", askingText(assertNotNull(vm.pairing.value.outgoing)))
        engine.loading = SyncLoading(42)
        val shown = withTimeout(5_000) { vm.pairing.first { (it.outgoing as? OutgoingAsk.Transferring)?.percent == 42 } }
        assertEquals("Loading: 42%", askingText(assertNotNull(shown.outgoing)))
        assertEquals(laptop, shown.asking)
        // The other device is known and the key is stored before the ledger is here.
        vm.refreshNow()
        assertTrue(vm.state.value.peers.isNotEmpty())
        assertFalse(vm.state.value.keyLost)
        withTimeout(5_000) { while (store.loadGroupKey() != "group-key") yield() }
        // Neither a second tap nor a late "Cancel" gets in the way.
        vm.connect(laptop)
        vm.cancelAsking()
        assertTrue(vm.pairing.value.transferring)

        gate.complete(Unit)
        following.join()
        assertEquals(TapPairingState(), vm.pairing.value)
    }

    /** The load of a ledger taken by one tap, stopped at 40 %. */
    private fun stoppedLoad(): SyncViewModel = runBlocking {
        engine.finishGate = CompletableDeferred()
        engine.loading = SyncLoading(40)
        val vm = searching()
        vm.connect(laptop)
        engine.progress = SyncAskProgress.Allowed
        val following = launch(Dispatchers.Default) { vm.followAsks() }
        withTimeout(5_000) { vm.pairing.first { (it.outgoing as? OutgoingAsk.Transferring)?.percent == 40 } }
        withTimeout(5_000) { vm.state.first { it.inGroup } }
        vm.cancelLoad()
        withTimeout(5_000) { following.join() }
        vm
    }

    @Test
    fun aCancelledLoadLeavesTheDeviceInNoGroup() {
        val vm = stoppedLoad()
        assertNull(vm.pairing.value.outgoing)
        assertEquals(LOAD_CANCELLED_NOTICE, vm.state.value.notice)
        assertNull(vm.state.value.error)
        assertNull(vm.state.value.unfinished)
        assertFalse(vm.state.value.inGroup)
        assertNull(store.loadGroupKey())
    }

    @Test
    fun theNoticeOfACancelledLoadLeavesWithTheNextOne() {
        val vm = stoppedLoad()
        assertEquals(LOAD_CANCELLED_NOTICE, vm.state.value.notice)
        vm.connect(laptop)
        assertNull(vm.state.value.notice)
    }

    /** The notice of the load before closed the window as soon as it opened. */
    @OptIn(ExperimentalComposeUiApi::class)
    @Test
    fun theWindowToJoinAGroupOpensAfterACancelledLoad() {
        val vm = stoppedLoad()
        assertEquals(LOAD_CANCELLED_NOTICE, vm.state.value.notice)
        onUiThread {
            ImageComposeScene(1000, 1600).use { scene ->
                scene.setContent {
                    LedgeraTheme { ProvideShortcutController(ShortcutController()) { SyncSection(vm) } }
                }
                var time = 0L
                fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
                fun withText(text: String): List<SemanticsNode> {
                    repeat(30) { time += 20; scene.render(time * 1_000_000) }
                    return scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }
                        .filter { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == text } == true }
                }
                assertTrue(withText("Pairing code").isEmpty())
                val open = generateSequence(withText("Join a group").single()) { it.parent }
                    .first { SemanticsActions.OnClick in it.config }
                open.config[SemanticsActions.OnClick].action!!.invoke()
                assertTrue(withText("Pairing code").isNotEmpty(), "the window stays open")
            }
        }
    }

    @Test
    fun aCancelledLoadPutsTheKeyOfTheOldGroupBack() {
        engine.oldKey = "old-key"
        val vm = stoppedLoad()
        assertTrue(vm.state.value.inGroup)
        assertEquals("old-key", store.loadGroupKey())
    }

    @Test
    fun aLoadThatCouldNotBeTakenBackIsCalledCancelledNotBroken() {
        engine.takesBack = false
        engine.unfinished = true
        val vm = stoppedLoad()
        assertEquals(UnfinishedLoad("d2", "Laptop", stopped = true), vm.state.value.unfinished)
        engine.retried = SyncErrorCode.LOAD_CANCELLED
        vm.retryLoad()
        assertNull(vm.state.value.error)
        assertEquals(true, vm.state.value.unfinished?.stopped)
    }

    @Test
    fun aLineThatBrokeIsNotCalledALedgerThatArrived() {
        engine.unfinished = true
        val vm = searching()
        vm.connect(laptop)
        engine.progress = SyncAskProgress.Allowed
        vm.follow()
        assertEquals(UnfinishedLoad("d2", "Laptop"), vm.state.value.unfinished)
        assertNull(vm.pairing.value.outgoing)

        engine.retried = SyncErrorCode.UNREACHABLE
        vm.retryLoad()
        assertEquals(syncErrorText(SyncErrorCode.UNREACHABLE), vm.state.value.error)
        assertEquals(UnfinishedLoad("d2", "Laptop"), vm.state.value.unfinished)

        engine.retried = null
        vm.retryLoad()
        assertNull(vm.state.value.unfinished)
        assertNull(vm.state.value.error)
    }

    @Test
    fun aLedgerThatComesOnItsOwnEndsTheWarning() {
        engine.unfinished = true
        val vm = searching()
        vm.connect(laptop)
        engine.progress = SyncAskProgress.Allowed
        vm.follow()
        assertNotNull(vm.state.value.unfinished)
        engine.lastSyncAt = "2026-12-30T17:00:00Z"
        runBlocking { vm.refreshNow() }
        assertNull(vm.state.value.unfinished)
    }

    @Test
    fun aGivenLedgerIsFollowedToItsLastEntry() = runBlocking {
        val vm = searching()
        engine.question = question(SyncAskWant.GIVE)
        vm.followAsks()
        vm.answerAsk(true)
        engine.given = SyncJoinResult("given-key", "d2", "Laptop", 0)
        engine.loading = SyncLoading(7)
        val following = launch(Dispatchers.Default) { vm.followAsks() }
        withTimeout(5_000) { vm.pairing.first { (it.incoming as? IncomingAsk.Receiving)?.loading == SyncLoading(7) } }
        // Hidden, it still holds the setup back.
        vm.hideAsk()
        assertNull(vm.pairing.value.incoming)
        assertTrue(vm.pairing.value.transferring)
        engine.loading = null
        following.join()
        assertEquals(TapPairingState(), vm.pairing.value)
        // It stopped before the ledger was written; later it is there.
        assertEquals(UnfinishedLoad("d2", "Laptop"), vm.state.value.unfinished)
        engine.lastSyncAt = "2026-12-30T17:00:00Z"
        vm.refreshNow()
        assertNull(vm.state.value.unfinished)
    }

    @Test
    fun entriesLeaveThisDeviceOnlyAfterTheNumberIsComparedHere() {
        engine.look = engine.look.copy(want = SyncAskWant.GIVE)
        val vm = searching()
        vm.connect(laptop)
        engine.progress = SyncAskProgress.Allowed
        vm.follow()
        assertIs<OutgoingAsk.Comparing>(vm.pairing.value.outgoing)
        assertEquals(0, engine.finished)

        vm.confirmPairingNumber()
        assertEquals(1, engine.finished)
        assertNull(vm.pairing.value.outgoing)
    }

    @Test
    fun entriesOnBothDevicesAskWhichLedgerToShare() {
        engine.look = engine.look.copy(want = null)
        val vm = searching()
        vm.connect(laptop)
        assertIs<OutgoingAsk.Choosing>(vm.pairing.value.outgoing)
        assertNull(engine.asked)
        vm.chooseLedger(SyncAskWant.MERGE)
        assertEquals(SyncAskWant.MERGE, engine.asked)
    }

    @Test
    fun leavingOtherDevicesIsSaidBeforeAsking() {
        val left = LeftGroup()
        engine.look = engine.look.copy(leaves = listOf("Tablet"))
        val vm = searching()
        vm.listen(left)
        vm.connect(laptop)
        assertEquals(listOf("Tablet"), assertIs<OutgoingAsk.Choosing>(vm.pairing.value.outgoing).look.leaves)
        vm.chooseLedger(SyncAskWant.TAKE)
        assertEquals(0, left.count)
        engine.progress = SyncAskProgress.Allowed
        vm.follow()
        assertEquals(1, left.count)
    }

    /** Takes the ledger of the laptop, leaving the group of the tablet; [meanwhile] is done during the load. */
    private fun leaveForLaptop(meanwhile: (SyncViewModel) -> Unit = {}): LeftGroup {
        val left = LeftGroup()
        store.saveGroupKey("old-key")
        store.setEnabled(true)
        engine.oldKey = "old-key"
        engine.look = engine.look.copy(leaves = listOf("Tablet"))
        val vm = viewModel()
        vm.start()
        vm.beginSearch()
        vm.listen(left)
        vm.connect(laptop)
        vm.chooseLedger(SyncAskWant.TAKE)
        engine.progress = SyncAskProgress.Allowed
        CoroutineScope(Dispatchers.Unconfined).launch { vm.followAsks() }
        meanwhile(vm)
        return left
    }

    @Test
    fun theCloudGoesOnWhenTheLoadOfTheNewGroupIsCancelled() {
        engine.finishGate = CompletableDeferred()
        val left = leaveForLaptop { vm ->
            vm.cancelLoad()
        }
        assertEquals(1, left.paused)
        assertEquals(listOf(false), left.ends)
        assertEquals("old-key", store.loadGroupKey())
    }

    @Test
    fun theCloudGoesOnWhenTheNewGroupCannotBeEntered() {
        engine.finishError = SyncException(SyncErrorCode.OTHER)
        engine.currentKey = "old-key"
        assertEquals(listOf(false), leaveForLaptop().ends)
    }

    @Test
    fun theCloudStaysOffWhenTheGroupChangedBeforeTheFailure() {
        engine.finishError = SyncException(SyncErrorCode.OTHER)
        assertEquals(listOf(true), leaveForLaptop().ends)
    }

    @Test
    fun theCloudGoesOnWhenTheGivenLedgerNeverComes() {
        val left = LeftGroup()
        var now = 1_000L
        val host = object : TapPairingHost {
            override suspend fun tellOtherLedgers() = Unit
            override suspend fun beforeLeaving() = left.onLeavingGroup()
            override suspend fun afterLeaving(entered: Boolean) = left.onGroupLeft(entered)
            override suspend fun paired(groupKey: String, notice: String, unfinished: UnfinishedLoad?) = Unit
            override suspend fun entering(show: (SyncLoading) -> Unit, work: suspend LocalSyncEngine.() -> SyncJoinResult) = null
            override val cancellingLoad = false
            override suspend fun loadEnded(load: UnfinishedLoad) = Unit
        }
        val tap = TapPairing(engine, host, { block -> runBlocking { block() } }, now = { now })
        engine.question = question(SyncAskWant.GIVE, leaves = listOf("Tablet"))
        runBlocking { tap.follow() }
        tap.answer(true)
        runBlocking { tap.follow() }
        assertEquals(1 to 0, left.paused to left.ends.size)
        now += 1_000
        runBlocking { tap.follow() }
        assertEquals(listOf(false), left.ends)
        assertIs<IncomingAsk.Failed>(tap.state.value.incoming)
    }

    @Test
    fun aRefusalAndAnOldBuildAreExplained() {
        val vm = searching()
        vm.connect(laptop)
        engine.progress = SyncAskProgress.Declined
        vm.follow()
        assertEquals(syncErrorText(SyncErrorCode.ASK_DECLINED), assertIs<OutgoingAsk.Failed>(vm.pairing.value.outgoing).reason)
        vm.cancelAsking()
        assertNull(vm.pairing.value.outgoing)

        val old = laptop.copy(asks = false)
        vm.connect(old)
        assertEquals(old, assertIs<OutgoingAsk.Failed>(vm.pairing.value.outgoing).byCode)
        vm.cancelAsking()

        engine.lookError = SyncException(SyncErrorCode.PEER_OUTDATED)
        vm.connect(laptop)
        assertEquals(laptop, assertIs<OutgoingAsk.Failed>(vm.pairing.value.outgoing).byCode)
    }

    @Test
    fun aRequestGivenUpWhileItIsSentLeavesTheOtherScreen() {
        val gate = CompletableDeferred<Unit>()
        engine.askGate = gate
        val vm = searching()
        vm.connect(laptop)
        vm.cancelAsking()
        val before = engine.cancelled
        gate.complete(Unit)
        assertEquals(before + 1, engine.cancelled)
        assertNull(vm.pairing.value.outgoing)
    }

    @Test
    fun allowingLetsTheOtherDeviceIntoTheGroup() {
        val vm = searching()
        engine.question = question(SyncAskWant.TAKE)
        vm.follow()
        assertIs<IncomingAsk.Question>(vm.pairing.value.incoming)
        engine.question = null
        vm.answerAsk(true)
        assertEquals("q1" to true, engine.answer)
        assertNull(vm.pairing.value.incoming)
        assertEquals("own-key", store.loadGroupKey())
        assertTrue(store.isEnabled())
    }

    @Test
    fun theDeviceThatCancelledItsLoadIsNoLongerCalledConnected() = runBlocking {
        val vm = searching()
        engine.question = question(SyncAskWant.TAKE)
        vm.follow()
        engine.question = null
        vm.answerAsk(true)
        vm.refreshNow()
        assertEquals("Connected to Laptop", vm.state.value.notice)

        engine.peerLeft = true
        vm.refreshNow()
        assertTrue(vm.state.value.peers.isEmpty())
        assertNull(vm.state.value.notice)
    }

    @Test
    fun aLedgerGivenByTheOtherDeviceArrivesAfterwards() {
        val left = LeftGroup()
        val vm = searching()
        vm.listen(left)
        engine.question = question(SyncAskWant.GIVE, replaces = true, leaves = listOf("Tablet"))
        vm.follow()
        vm.answerAsk(true)
        // Nothing has come yet: the cloud waits.
        assertEquals(1 to 0, left.paused to left.ends.size)
        assertIs<IncomingAsk.Receiving>(vm.pairing.value.incoming)
        // Leaving the page does not stop what is under way.
        vm.endSearch()
        assertTrue(engine.running)

        engine.given = SyncJoinResult("given-key", "d2", "Laptop", 0, backupPath = "copy.json")
        vm.follow()
        assertNull(vm.pairing.value.incoming)
        assertEquals("given-key", store.loadGroupKey())
        assertEquals(listOf(true), left.ends)
        assertEquals("Joined the group of Laptop. Your previous entries were saved to copy.json", vm.state.value.notice)
    }

    @Test
    fun decliningChangesNothingAndAWithdrawnQuestionGoes() {
        val vm = searching()
        engine.question = question(SyncAskWant.MERGE)
        vm.follow()
        engine.question = null
        vm.follow()
        assertNull(vm.pairing.value.incoming)

        engine.question = question(SyncAskWant.MERGE)
        vm.follow()
        vm.answerAsk(false)
        assertEquals("q1" to false, engine.answer)
        assertNull(store.loadGroupKey())
        assertFalse(store.isEnabled())
    }

    @Test
    fun theQuestionSaysWhatHappensToTheLedgerHere() {
        assertTrue("will be replaced" in askedText(question(SyncAskWant.GIVE, replaces = true)))
        assertTrue("will get the ledger" in askedText(question(SyncAskWant.GIVE)))
        assertTrue("will get this ledger" in askedText(question(SyncAskWant.TAKE)))
        assertTrue("one ledger" in askedText(question(SyncAskWant.MERGE)))
    }
}

private class LeftGroup : CloudSyncListener {
    var count = 0
    /** Leaving has begun, and how it ended. */
    var paused = 0
    val ends = mutableListOf<Boolean>()
    override suspend fun onLeavingGroup() { paused++ }
    override suspend fun onGroupLeft(left: Boolean) {
        ends += left
        if (left) count++
    }
    override suspend fun onRevoked(deviceId: String) = Unit
    override fun onKeyReplaced() = false
}

private class AskEngine : LocalSyncEngine {
    var running = false
    var starts = 0
    @Volatile var startError: Throwable? = null
    var lookedAround = 0
    var look = SyncAskLook("d2", "Laptop", SyncAskWant.TAKE, canMerge = true)
    var lookError: Throwable? = null
    var askGate: CompletableDeferred<Unit>? = null
    var asked: SyncAskWant? = null
    var progress: SyncAskProgress = SyncAskProgress.Waiting(60)
    var finished = 0
    var cancelled = 0
    var question: SyncAsked? = null
    var answer: Pair<String, Boolean>? = null
    var given: SyncJoinResult? = null
    @Volatile var loading: SyncLoading? = null
    var finishGate: CompletableDeferred<Unit>? = null
    var unfinished = false
    var retried: SyncErrorCode? = null
    var lastSyncAt: String? = null

    private fun status() = SyncStatus(
        running = true, deviceId = "me", deviceName = "Phone", port = 53319, paired = false,
        pairingOpen = false, pairingExpiresInSeconds = 0, discoveryActive = true, lastError = null,
    )

    override suspend fun startSync(request: SyncStartRequest): SyncStatus {
        startError?.let { throw it }
        starts++
        running = true
        return status()
    }
    override suspend fun stopSync() { running = false }
    override suspend fun syncStatus(): SyncStatus? = if (running) status() else null
    override suspend fun lookAroundForSync() { lookedAround++ }
    override suspend fun lookBeforeAsking(address: String): SyncAskLook = lookError?.let { throw it } ?: look
    var startAskError: Throwable? = null
    override suspend fun askToPair(want: SyncAskWant): SyncAskStarted {
        startAskError?.let { throw it }
        askGate?.await()
        asked = want
        return SyncAskStarted("482 913", 60)
    }
    override suspend fun askProgress() = progress
    override suspend fun finishAsking(): SyncJoinResult {
        finished++
        finishGate?.await()
        if (loadCancelled && takesBack) throw SyncException(SyncErrorCode.LOAD_CANCELLED)
        finishError?.let { throw it }
        return SyncJoinResult("group-key", "d2", "Laptop", 0, unfinished = unfinished)
    }
    override suspend fun syncLoading() = loading
    /** The group before the load; the one entered for it, as long as it lasts. */
    var oldKey: String? = null
    var takesBack = true
    @Volatile var loadCancelled = false
    var finishError: Throwable? = null
    var currentKey = "group-key"
    override suspend fun syncGroupKey() = if (loadCancelled) oldKey else currentKey
    override suspend fun cancelSyncLoad() {
        loadCancelled = true
        finishGate?.complete(Unit)
    }
    /** The other device cancelled its load and left this one's list. */
    var peerLeft = false
    override suspend fun syncPeers() =
        listOf(SyncPeer("d2", "Laptop", "10.0.0.2:53319", lastSyncAt, online = true)).filterNot { peerLeft }
    override suspend fun syncWithPeer(deviceId: String) = SyncPeerResult(deviceId, "Laptop", 0, retried)
    override suspend fun cancelAsking() { cancelled++ }
    override suspend fun askedToPair() = question
    override suspend fun answerAsked(id: String, allow: Boolean): String? {
        answer = id to allow
        return "own-key".takeIf { allow && question?.want != SyncAskWant.GIVE }
    }
    override suspend fun takeGivenGroup() = given.also { given = null }
}
