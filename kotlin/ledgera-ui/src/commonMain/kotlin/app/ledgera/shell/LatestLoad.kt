package app.ledgera.shell

import app.ledgera.bridge.LedgerVersion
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
 *
 * A screen that shows the ledger passes [version]: the load remembers the version it was
 * started at, and [stale] says whether what is on screen is older than the ledger.
 */
class LatestLoad(
    private val scope: CoroutineScope,
    private val version: () -> LedgerVersion? = { null },
) {
    private var job: Job? = null
    private var generation = 0L
    private var loadedVersion: LedgerVersion? = null
    private var runningVersion: LedgerVersion? = null

    /** True while the screen shows its loading state for this load, or for one it superseded. */
    private var ownsLoading = true

    /** True while the error on screen is the one these loads reported. */
    private var ownsError = false

    /** True when the newest load failed. */
    var failed = false
        private set

    val currentVersion: LedgerVersion? get() = version()

    /** What is on screen, or on its way there, is not the ledger as it is now. */
    val stale: Boolean get() = version() != (runningVersion ?: loadedVersion)

    /** What is on screen is the ledger as it is now, and no load is on its way to replace it. */
    val settled: Boolean get() = runningVersion == null && loadedVersion != null && loadedVersion == version()

    val neverStarted: Boolean get() = generation == 0L

    /** How many times [invalidate] was called: what was read before the last one is not to be shown again. */
    var invalidations = 0
        private set

    /** The next look at the screen reads the ledger again. */
    fun invalidate() {
        loadedVersion = null
        invalidations++
    }

    /** The screen shows again what it had read at the current version; a running load is dropped. */
    fun adopt() {
        cancel()
        loadedVersion = version()
        failed = false
        ownsLoading = false
        ownsError = false
    }

    /**
     * The `loading` flag a finished load leaves: a quiet load ends only a loading state that
     * belongs to these loads, never the one of a save still running next to it.
     */
    fun loadingAfter(current: Boolean): Boolean = current && !ownsLoading

    /** The `error` a successful load leaves: its own old failure goes, any other message stays. */
    fun errorAfter(current: String?): String? = current.takeUnless { ownsError }

    /** The newest load has not ended yet. */
    val running: Boolean get() = job?.isActive == true

    /** Waits for the newest load to end, however it ends. */
    suspend fun join() {
        while (true) {
            val waited = job ?: return
            waited.join()
            if (waited === job) return
        }
    }

    /**
     * Before a write that names a row by its local id or carries a form: what is on screen may be
     * older than the ledger by a moment, so [load] reads it again. False when it still is.
     */
    suspend fun catchUp(load: () -> Unit): Boolean {
        if (settled) return true
        load()
        join()
        return settled
    }

    /**
     * [start] = [CoroutineStart.UNDISPATCHED] runs the block in the caller up to its first
     * suspension, so an engine call that moves to a background dispatcher begins at once
     * even while the UI thread is busy (the first composition).
     *
     * A [quiet] load runs without the screen showing it. With [reportFailure] off, a failure
     * only sets [failed]: the state stays as it is for another attempt.
     */
    fun launch(
        onFailure: (Throwable) -> Unit,
        start: CoroutineStart = CoroutineStart.DEFAULT,
        quiet: Boolean = false,
        reportFailure: Boolean = true,
        block: suspend (isCurrent: () -> Boolean) -> Unit,
    ) {
        job?.cancel()
        val mine = ++generation
        val isCurrent = { mine == generation }
        val startedAt = version()
        runningVersion = startedAt
        failed = false
        if (!quiet) {
            // The caller has just put its loading state up and taken the old error down.
            ownsLoading = true
            ownsError = false
        }
        fun fail(error: Throwable) {
            runningVersion = null
            failed = true
            if (!reportFailure) return
            onFailure(error)
            ownsLoading = false
            ownsError = true
        }
        job = try {
            scope.launch(start = start) {
                try {
                    block(isCurrent)
                    if (isCurrent()) {
                        loadedVersion = startedAt
                        runningVersion = null
                        ownsLoading = false
                        ownsError = false
                    }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Throwable) {
                    if (isCurrent()) fail(error)
                }
            }
        } catch (error: Throwable) {
            fail(error)
            null
        }
    }

    /** Cancels the running load and makes any result it still produces stale. */
    fun cancel() {
        job?.cancel()
        job = null
        runningVersion = null
        generation++
    }
}
