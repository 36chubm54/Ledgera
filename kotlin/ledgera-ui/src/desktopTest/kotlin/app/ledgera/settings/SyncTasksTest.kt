package app.ledgera.settings

import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout

class SyncTasksTest {
    private val busy = mutableListOf<Boolean>()
    private val errors = mutableListOf<SyncErrorCode>()

    private fun tasks(scope: CoroutineScope, interval: Long? = null, poll: suspend () -> Unit = {}) =
        SyncTasks(scope, interval, poll, onBusy = { busy += it }, onError = { errors += it })

    @Test
    fun aFailedActionReportsItsReasonAndEndsBeingBusy() {
        tasks(CoroutineScope(Dispatchers.Unconfined)).launch(busy = true) { throw SyncException(SyncErrorCode.WRONG_CODE) }
        assertEquals(listOf(true, false), busy)
        assertEquals(listOf(SyncErrorCode.WRONG_CODE), errors)
    }

    @Test
    fun aCancelledActionIsNoError() {
        val scope = CoroutineScope(Dispatchers.Unconfined + Job())
        tasks(scope).launch(busy = true) { delay(60_000) }
        scope.cancel()
        assertEquals(listOf(true, false), busy)
        assertTrue(errors.isEmpty())
    }

    @Test
    fun pollingSurvivesAFailureAndStops() = runBlocking {
        var polls = 0
        val tasks = tasks(CoroutineScope(Dispatchers.Unconfined), interval = 5) {
            polls++
            error("offline")
        }
        tasks.startPolling()
        withTimeout(5_000) { while (polls < 3) delay(5) }
        tasks.stopPolling()
        delay(30)
        val stopped = polls
        delay(50)
        assertEquals(stopped, polls)
        assertTrue(errors.isEmpty())
    }

    @Test
    fun everyReasonHasItsOwnWords() {
        val general = setOf(SyncErrorCode.OTHER, SyncErrorCode.SECURE_STORAGE)
        val texts = (SyncErrorCode.entries - general).map { syncErrorText(it) }
        assertEquals(texts.size, texts.toSet().size)
        assertFalse("Sync failed" in texts)
    }

    @Test
    fun anErrorWithoutAReasonIsNotGuessedFromItsWords() {
        assertEquals(SyncErrorCode.OTHER, syncErrorCode(IllegalStateException("the device is not reachable")))
        assertEquals(SyncErrorCode.SECURE_STORAGE, syncErrorCode(IllegalStateException("Secure storage is locked")))
        assertEquals("Sync failed", syncErrorText(SyncErrorCode.OTHER))
        assertEquals("Cloud sync failed", syncErrorText(SyncErrorCode.OTHER, cloud = true))
    }
}
