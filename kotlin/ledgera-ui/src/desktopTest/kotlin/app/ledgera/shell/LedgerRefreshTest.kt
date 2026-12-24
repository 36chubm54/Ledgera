package app.ledgera.shell

import app.ledgera.bridge.LedgerVersion
import java.util.PriorityQueue
import kotlin.coroutines.CoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Delay
import kotlinx.coroutines.InternalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

class LedgerRefreshTest {
    private val time = ManualTime()
    private val scope = CoroutineScope(time)
    private val revision = MutableStateFlow(0L)
    private var day = "2026-12-24"
    private val section = MutableStateFlow<DesktopSection?>(DesktopSection.Operations)
    private val operations = FakeScreen()
    private val dashboard = FakeScreen()
    private val payments = FakeScreen()
    private val refresh = LedgerRefresh(
        revision,
        mapOf(DesktopSection.Operations to operations, DesktopSection.Dashboard to dashboard),
        always = listOf(payments),
    )

    private fun start() {
        listOf(operations, dashboard, payments).forEach(FakeScreen::refresh)
        time.advance(0)
        listOf(operations, dashboard, payments).forEach { it.reads = 0 }
        scope.launch { refresh.run(section) }
        time.advance(0)
    }

    @Test
    fun theOpenTabReloadsAtOnceAndAHiddenOneWhenOpened() {
        start()
        revision.value++
        time.advance(LedgerRefresh.SETTLE_MILLIS)
        assertEquals(1, operations.reads)
        assertEquals(1, payments.reads)
        assertEquals(0, dashboard.reads)

        section.value = DesktopSection.Dashboard
        time.advance(0)
        assertEquals(1, dashboard.reads)

        // Nothing changed since: going back reads nothing.
        section.value = DesktopSection.Operations
        time.advance(LedgerRefresh.DAY_CHECK_MILLIS)
        section.value = DesktopSection.Dashboard
        time.advance(LedgerRefresh.DAY_CHECK_MILLIS)
        assertEquals(1, operations.reads)
        assertEquals(1, dashboard.reads)
        assertEquals(1, payments.reads)
    }

    @Test
    fun aScreenThatReloadedAfterItsOwnSaveIsNotReadTwice() {
        start()
        revision.value++
        operations.refresh()
        time.advance(LedgerRefresh.SETTLE_MILLIS)
        assertEquals(1, operations.reads)
    }

    @Test
    fun inTheTrayOnlyTheWaitingPaymentsAreRead() {
        start()
        section.value = null
        time.advance(0)
        revision.value++
        time.advance(LedgerRefresh.DAY_CHECK_MILLIS)
        assertEquals(0, operations.reads)
        assertEquals(1, payments.reads)

        section.value = DesktopSection.Operations
        time.advance(0)
        assertEquals(1, operations.reads)
    }

    @Test
    fun aNewDayCountsAsAChange() {
        start()
        day = "2026-12-25"
        time.advance(LedgerRefresh.DAY_CHECK_MILLIS)
        assertEquals(1, operations.reads)
        assertEquals(1, payments.reads)
        assertTrue(dashboard.ledgerLoads.stale)
    }

    @Test
    fun aFailureIsShownOnlyAfterTheSecondAttempt() {
        start()
        operations.failures = 1
        revision.value++
        time.advance(LedgerRefresh.SETTLE_MILLIS)
        assertEquals(null, operations.error)
        time.advance(LedgerRefresh.RETRY_MILLIS)
        assertEquals(2, operations.reads)
        assertEquals(null, operations.error)
        assertFalse(operations.ledgerLoads.stale)

        operations.failures = 2
        revision.value++
        time.advance(LedgerRefresh.SETTLE_MILLIS + LedgerRefresh.RETRY_MILLIS)
        assertEquals("disk", operations.error)
        // Not again every minute for the same version, but when the tab is opened.
        time.advance(3 * LedgerRefresh.DAY_CHECK_MILLIS)
        assertEquals(4, operations.reads)
        section.value = DesktopSection.Dashboard
        time.advance(0)
        section.value = DesktopSection.Operations
        time.advance(0)
        assertEquals(5, operations.reads)
        assertEquals(null, operations.error)
    }

    @Test
    fun changesInARowAreReadWithPauses() {
        start()
        operations.onRead = { if (operations.reads < 4) revision.value++ }
        revision.value++
        time.advance(LedgerRefresh.SETTLE_MILLIS)
        assertEquals(1, operations.reads)
        time.advance(LedgerRefresh.AGAIN_MILLIS)
        assertEquals(2, operations.reads)
        time.advance(10 * LedgerRefresh.AGAIN_MILLIS)
        assertEquals(4, operations.reads)
        assertFalse(operations.ledgerLoads.stale)
    }

    @Test
    fun aHalfTypedFilterWaits() {
        start()
        operations.refuses = true
        revision.value++
        time.advance(LedgerRefresh.DAY_CHECK_MILLIS)
        assertEquals(0, operations.reads)
        operations.refuses = false
        time.advance(LedgerRefresh.DAY_CHECK_MILLIS)
        assertEquals(1, operations.reads)
    }

    @Test
    fun aQuietReloadDoesNotTouchTheLoadingStateOfASave() {
        start()
        operations.loading = true
        revision.value++
        time.advance(LedgerRefresh.SETTLE_MILLIS)
        assertEquals(1, operations.reads)
        assertTrue(operations.loading)
    }

    @Test
    fun aQuietReloadEndsTheLoadingStateOfTheLoadItReplaced() {
        start()
        val slow = CompletableDeferred<Unit>()
        operations.wait = slow
        operations.refresh()
        time.advance(0)
        assertTrue(operations.loading)
        operations.wait = null
        revision.value++
        time.advance(LedgerRefresh.SETTLE_MILLIS)
        assertFalse(operations.loading)
        assertFalse(operations.ledgerLoads.stale)
    }

    @Test
    fun refreshAllReadsTheOpenTabNowAndTheOthersWhenOpened() {
        start()
        refresh.refreshAll()
        time.advance(0)
        assertEquals(1, operations.reads)
        assertEquals(1, payments.reads)
        assertEquals(0, dashboard.reads)
        section.value = DesktopSection.Dashboard
        time.advance(0)
        assertEquals(1, dashboard.reads)
    }

    @Test
    fun preloadReadsOnlyTabsNobodyOpened() {
        operations.refresh()
        time.advance(0)
        refresh.preload(DesktopSection.Operations, DesktopSection.Dashboard)
        time.advance(0)
        assertEquals(1, operations.reads)
        assertEquals(1, dashboard.reads)
    }

    private inner class FakeScreen : LedgerScreen {
        override val ledgerLoads = LatestLoad(scope) { LedgerVersion(revision.value, day) }
        var reads = 0
        var loading = false
        var error: String? = null
        var failures = 0
        var refuses = false
        var wait: CompletableDeferred<Unit>? = null
        var onRead: () -> Unit = {}

        override fun refresh() {
            loading = true
            error = null
            load(quiet = false, reportFailure = true)
        }

        override fun reloadQuietly(reportFailure: Boolean): Boolean {
            if (refuses) return false
            load(quiet = true, reportFailure = reportFailure)
            return true
        }

        private fun load(quiet: Boolean, reportFailure: Boolean) = ledgerLoads.launch(
            quiet = quiet,
            reportFailure = reportFailure,
            onFailure = { failure ->
                loading = ledgerLoads.loadingAfter(loading)
                error = failure.message
            },
        ) { isCurrent ->
            reads++
            onRead()
            wait?.await()
            if (failures > 0) {
                failures--
                error("disk")
            }
            if (!isCurrent()) return@launch
            loading = ledgerLoads.loadingAfter(loading)
            error = ledgerLoads.errorAfter(error)
        }
    }
}

/** Runs coroutines on the test thread; [advance] moves its clock and runs what became due. */
@OptIn(InternalCoroutinesApi::class)
private class ManualTime : CoroutineDispatcher(), Delay {
    private class Task(val at: Long, val order: Long, val run: () -> Unit)

    private val tasks = PriorityQueue(compareBy<Task>({ it.at }, { it.order }))
    private var now = 0L
    private var order = 0L

    override fun dispatch(context: CoroutineContext, block: Runnable) {
        tasks += Task(now, order++) { block.run() }
    }

    override fun scheduleResumeAfterDelay(timeMillis: Long, continuation: CancellableContinuation<Unit>) {
        tasks += Task(now + timeMillis, order++) {
            with(continuation) { resumeUndispatched(Unit) }
        }
    }

    fun advance(millis: Long) {
        val end = now + millis
        while (true) {
            val next = tasks.peek()?.takeIf { it.at <= end } ?: break
            tasks.remove()
            now = next.at
            next.run()
        }
        now = end
    }
}
