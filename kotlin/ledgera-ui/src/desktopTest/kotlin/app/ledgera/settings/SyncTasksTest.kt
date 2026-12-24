package app.ledgera.settings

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
    private val errors = mutableListOf<String>()

    private fun tasks(scope: CoroutineScope, interval: Long? = null, poll: suspend () -> Unit = {}) =
        SyncTasks(scope, interval, poll, onBusy = { busy += it }, onError = { errors += it })

    @Test
    fun aFailedActionReportsItsMessageAndEndsBeingBusy() {
        tasks(CoroutineScope(Dispatchers.Unconfined)).launch(busy = true) { error("refused [sync:wrong_code]") }
        assertEquals(listOf(true, false), busy)
        assertEquals(listOf("refused [sync:wrong_code]"), errors)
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
    fun bothCardsShareTheCommonErrors() {
        for (code in listOf("wrong_code", "not_paired", "base_currency", "update_app")) {
            assertEquals(friendlySyncError("x [sync:$code]"), friendlyCloudError("x [relay:$code]"))
            assertFalse(friendlySyncError("x [sync:$code]") == "Sync failed")
        }
    }
}
