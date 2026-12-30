package app.ledgera.shell

import app.ledgera.model.CloudAccess
import app.ledgera.model.CloudStatus
import app.ledgera.model.CurrencyRefreshRequest
import app.ledgera.model.CurrencyRefreshResult
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationRecord
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.operations.FakeEngineAdapter
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The order in which a ledger starts, pauses and closes, on a clock the test moves. */
class OpenLedgerTest {
    private val time = ManualTime()
    private val scope = CoroutineScope(time)
    private val engine = LoggingEngine()
    private val hidden = MutableStateFlow(false)

    private fun open(setupPending: Boolean = false) = OpenLedger(
        engine,
        setupPending,
        LedgerSurroundings(
            syncStore = InMemorySyncSettingsStore(key = "key", enabled = true),
            cloudStore = InMemoryCloudSettingsStore(default = "https://relay.example", token = "token"),
            deviceName = "Desk",
            importFiles = { null },
            distributionReserveDays = 5,
            storeDispatcher = time,
        ),
        context = time,
        journalContext = EmptyCoroutineContext,
    ).also { it.start(hidden) }

    private fun settled(): OpenLedger = open().also {
        time.advance(OpenLedger.SETTLE_MILLIS)
        assertTrue(it.settled.value)
        engine.log.clear()
    }

    /** Runs [OpenLedger.handOver]; [HandOverRun.result] is null while it waits. */
    private fun handOver(ledger: OpenLedger, installs: Boolean = true) = HandOverRun().also { run ->
        scope.launch {
            run.result = ledger.handOver {
                engine.log += "copy"
                installs
            }
        }
        time.advance(0)
    }

    private class HandOverRun(var result: HandOver? = null)

    @Test
    fun theFirstScreenComesFirstThenTheRestThenTheCloudOnTopOfSync() {
        engine.firstRead = CompletableDeferred()
        val ledger = open()
        time.advance(10 * OpenLedger.SETTLE_MILLIS)
        assertEquals(emptyList(), engine.log, "nothing competes with the first screen")

        engine.firstRead.complete(Unit)
        time.advance(OpenLedger.SETTLE_MILLIS - 1)
        assertFalse(ledger.settled.value)
        time.advance(1)
        assertTrue(ledger.settled.value)
        assertEquals(setOf("dashboard", "sync+", "rates", "cloud+"), engine.log.toSet())
        assertTrue(engine.log.indexOf("sync+") < engine.log.indexOf("cloud+"))
    }

    @Test
    fun ratesWaitForTheFirstLaunchSetup() {
        val ledger = open(setupPending = true)
        time.advance(2 * OpenLedger.SETTLE_MILLIS)
        assertTrue("sync+" in engine.log)
        assertFalse("rates" in engine.log)

        ledger.setupCompleted()
        time.advance(0)
        assertEquals(1, engine.log.count { it == "rates" })
        assertFalse(ledger.setupPending.value)
    }

    @Test
    fun aSetupDoneBeforeTheFirstScreenIsReadFetchesRatesOnce() {
        val ledger = open(setupPending = true)
        ledger.setupCompleted()
        time.advance(0)
        assertFalse("rates" in engine.log)
        time.advance(OpenLedger.SETTLE_MILLIS)
        assertEquals(1, engine.log.count { it == "rates" })
    }

    @Test
    fun anUpdateCopiesTheLedgerAfterEverythingHasStopped() {
        val ledger = settled()
        assertEquals(HandOver.Done, handOver(ledger).result)
        assertEquals(listOf("cloud-", "sync-", "copy"), engine.log)
        assertEquals(LedgerActivity.PreparingUpdate, ledger.activity.value, "no input until the app is gone")

        time.advance(3 * 60 * 60_000L)
        assertEquals("copy", engine.log.last(), "nothing writes after the copy")
    }

    @Test
    fun aSyncStartStillWaitingForItsKeyDoesNotOutliveThePause() {
        engine.syncStart = CompletableDeferred()
        val ledger = open()
        time.advance(OpenLedger.SETTLE_MILLIS)
        val run = handOver(ledger)
        assertNull(run.result)

        engine.syncStart.complete(Unit)
        time.advance(0)
        assertEquals(HandOver.Done, run.result)
        assertEquals("copy", engine.log.last())
        assertFalse("cloud+" in engine.log)
    }

    @Test
    fun anUpdateThatDidNotBeginBringsEverythingBack() {
        val ledger = settled()
        assertEquals(HandOver.Refused, handOver(ledger, installs = false).result)
        assertEquals(LedgerActivity.Open, ledger.activity.value)

        time.advance(5_000)
        assertEquals(listOf("cloud-", "sync-", "copy"), engine.log.take(3))
        val back = engine.log.drop(3)
        assertTrue(back.indexOf("sync+") in 0 until back.indexOf("cloud+"), "$back")
        assertTrue("rates" in back)
    }

    @Test
    fun aSaveInProgressIsPartOfTheCopy() {
        val ledger = settled()
        engine.save = CompletableDeferred()
        ledger.dashboard.deleteGoal(1)
        time.advance(0)
        val run = handOver(ledger)
        time.advance(OpenLedger.HAND_OVER_WAIT_MILLIS - 1)
        assertNull(run.result)
        assertFalse("copy" in engine.log)

        engine.save.complete(Unit)
        time.advance(0)
        assertEquals(HandOver.Done, run.result)
        assertTrue(engine.log.indexOf("saved") < engine.log.indexOf("copy"), "${engine.log}")
    }

    @Test
    fun aSaveThatTakesTooLongCallsTheUpdateOff() {
        val ledger = settled()
        engine.save = CompletableDeferred()
        ledger.dashboard.deleteGoal(1)
        time.advance(0)
        val run = handOver(ledger)
        time.advance(OpenLedger.HAND_OVER_WAIT_MILLIS)
        assertEquals(HandOver.StillWriting, run.result)
        assertFalse("copy" in engine.log)
        assertFalse("sync-" in engine.log, "sync was not even stopped")
        assertEquals(LedgerActivity.Open, ledger.activity.value)

        engine.save.complete(Unit)
        time.advance(0)
        assertTrue("saved" in engine.log)
        assertEquals(HandOver.Done, handOver(ledger).result, "the next attempt goes through")
    }

    @Test
    fun aChangeOfTheProtectionWaitsForASaveOrLeavesTheLedgerOpen() {
        val ledger = settled()
        engine.save = CompletableDeferred()
        ledger.dashboard.deleteGoal(1)
        time.advance(0)
        fun close() = mutableListOf<Boolean>().also { closed ->
            scope.launch { closed += ledger.closeWhenDone(LedgerActivity.ChangingProtection) }
            time.advance(0)
        }
        val refused = close()
        time.advance(OpenLedger.HAND_OVER_WAIT_MILLIS)
        assertEquals(listOf(false), refused)
        assertEquals(LedgerActivity.Open, ledger.activity.value)
        assertFalse("sync-" in engine.log)

        val second = close()
        time.advance(OpenLedger.EXIT_WAIT_MILLIS)
        assertEquals(emptyList(), second, "longer than an exit waits")
        engine.save.complete(Unit)
        time.advance(0)
        assertEquals(listOf(true), second)
        assertTrue("saved" in engine.log && "sync-" in engine.log)
    }

    @Test
    fun anExitWaitsForASaveButNotForever() {
        val ledger = settled()
        var done = false
        engine.save = CompletableDeferred()
        ledger.dashboard.deleteGoal(1)
        time.advance(0)
        scope.launch { ledger.finishWork(); done = true }
        time.advance(OpenLedger.EXIT_WAIT_MILLIS - 1)
        assertFalse(done)
        time.advance(1)
        assertTrue(done)
    }

    @Test
    fun anExitDoesNotWaitForAStatusPollStuckInTheNetwork() {
        val ledger = settled()
        engine.poll = CompletableDeferred()
        time.advance(2_000)
        var done = false
        scope.launch { ledger.finishWork(); done = true }
        time.advance(0)
        assertTrue(done)
    }

    @Test
    fun aClosedLedgerIsStoppedAndLetsGoOfItsFile() {
        val ledger = settled()
        scope.launch { ledger.close() }
        time.advance(0)
        assertEquals(listOf("cloud-", "sync-", "closed"), engine.log)

        hidden.value = true
        engine.revision.value++
        ledger.refreshAll()
        time.advance(3 * 60 * 60_000L)
        assertEquals("closed", engine.log.last(), "nothing is left running")
    }

    /** Logs what starts, stops, reads and writes; the deferreds hold a call until the test lets it go. */
    @Test
    fun comingBackToTheAppExchangesAtOnceButNotBeforeTheFirstScreenOrWhileClosing() {
        val ledger = open()
        ledger.wake()
        time.advance(OpenLedger.SETTLE_MILLIS)
        assertFalse("sync!" in engine.log)
        engine.log.clear()

        ledger.wake()
        time.advance(0)
        assertEquals(listOf("sync!", "cloud!"), engine.log)
        engine.log.clear()

        handOver(ledger)
        ledger.wake()
        time.advance(0)
        assertFalse("sync!" in engine.log)
    }

    @Test
    fun aRoundInTheBackgroundExchangesAndLetsTheAppSleepAgain() {
        val ledger = open()
        val done = mutableListOf<Boolean>()
        scope.launch { done += ledger.backgroundRound() }
        time.advance(OpenLedger.SETTLE_MILLIS)
        assertTrue("sync+" in engine.log, "a process just started begins by itself")
        time.advance(OpenLedger.ROUND_EXCHANGE_MILLIS)
        assertEquals(listOf(true), done)
        engine.log.clear()

        scope.launch { done += ledger.backgroundRound() }
        time.advance(0)
        assertTrue("sync!" in engine.log && "cloud!" in engine.log)
        time.advance(OpenLedger.ROUND_EXCHANGE_MILLIS)
        assertEquals(listOf(true, true), done)
    }

    @Test
    fun noRoundInTheBackgroundBeforeTheFirstLaunchSetup() {
        val ledger = open(setupPending = true)
        val done = mutableListOf<Boolean>()
        scope.launch { done += ledger.backgroundRound() }
        time.advance(OpenLedger.SETTLE_MILLIS)
        assertEquals(listOf(false), done)
    }

    private class LoggingEngine : FakeEngineAdapter() {
        val log = mutableListOf<String>()
        val revision = MutableStateFlow(0L)
        var firstRead = CompletableDeferred(Unit)
        var syncStart = CompletableDeferred(Unit)
        var poll = CompletableDeferred(Unit)
        var save = CompletableDeferred(Unit)
        private var syncing = false
        private var cloud = false

        override val ledgerRevision get() = revision

        override suspend fun listRecords(filter: OperationFilter): List<OperationRecord> {
            firstRead.await()
            return super.listRecords(filter)
        }

        override suspend fun dashboardSnapshot(): DashboardSnapshot {
            log += "dashboard"
            error("no dashboard here")
        }

        override suspend fun refreshCurrencyRates(request: CurrencyRefreshRequest): CurrencyRefreshResult {
            log += "rates"
            error("offline")
        }

        // A call into the engine is not interrupted: it runs to its end.
        override suspend fun deleteDashboardGoal(goalId: Long) = withContext(NonCancellable) {
            save.await()
            log += "saved"
            Unit
        }

        override suspend fun startSync(request: SyncStartRequest): SyncStatus = withContext(NonCancellable) {
            syncStart.await()
            log += "sync+"
            syncing = true
            status(running = true)
        }

        override suspend fun stopSync() {
            log += "sync-"
            syncing = false
        }

        override suspend fun syncStatus(): SyncStatus? = withContext(NonCancellable) {
            poll.await()
            if (syncing) status(running = true) else null
        }

        override suspend fun startCloud(access: CloudAccess, resume: Boolean): CloudStatus {
            log += "cloud+"
            cloud = true
            return cloudStatus()!!
        }

        override suspend fun wakeSync() { log += "sync!" }

        override suspend fun wakeCloud() { log += "cloud!" }

        override suspend fun stopCloud() {
            log += "cloud-"
            cloud = false
        }

        override suspend fun cloudStatus(): CloudStatus? =
            if (cloud) CloudStatus(running = true, server = "", email = "", online = true, signedOut = false, needsPairing = false) else null

        override suspend fun close() {
            log += "closed"
        }

        private fun status(running: Boolean) = SyncStatus(
            running = running, deviceId = "me", deviceName = "Desk", port = 1, paired = false, pairingOpen = false,
            pairingExpiresInSeconds = 0, discoveryActive = true, lastError = null,
        )
    }
}
