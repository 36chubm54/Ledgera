package app.ledgera.shell

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Runs screen loads so that only the newest one may write its result.
 *
 * Each [launch] cancels the load before it and hands the block an `isCurrent` check:
 * a load that was superseded while it waited on the engine must not write its (older)
 * snapshot over the state. Results are meant to be merged into the state as it is at
 * write time (`state.value.copy(...)`), so dialogs and drafts opened during the load
 * survive. Failures of a superseded or cancelled load are dropped through [onFailure]
 * never being called for them.
 */
class LatestLoad(private val scope: CoroutineScope) {
    private var job: Job? = null
    private var generation = 0L

    /**
     * [start] = [CoroutineStart.UNDISPATCHED] runs the block in the caller up to its first
     * suspension, so an engine call that moves to a background dispatcher begins at once
     * even while the UI thread is busy (the first composition).
     */
    fun launch(
        onFailure: (Throwable) -> Unit,
        start: CoroutineStart = CoroutineStart.DEFAULT,
        block: suspend (isCurrent: () -> Boolean) -> Unit,
    ) {
        job?.cancel()
        val mine = ++generation
        val isCurrent = { mine == generation }
        job = try {
            scope.launch(start = start) {
                try {
                    block(isCurrent)
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Throwable) {
                    if (isCurrent()) onFailure(error)
                }
            }
        } catch (error: Throwable) {
            onFailure(error)
            null
        }
    }

    /** Cancels the running load and makes any result it still produces stale. */
    fun cancel() {
        job?.cancel()
        job = null
        generation++
    }
}
