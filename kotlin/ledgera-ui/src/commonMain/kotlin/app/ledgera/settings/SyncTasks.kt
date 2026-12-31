package app.ledgera.settings

import app.ledgera.model.SyncErrorCode
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * What the "Sync" and "Account" cards do alike: one polling loop, and actions that show
 * themselves busy and report their failure instead of throwing it.
 */
internal class SyncTasks(
    private val scope: CoroutineScope,
    /** Null polls only on demand (tests). */
    private val pollIntervalMillis: Long?,
    private val poll: suspend () -> Unit,
    /** An action that shows itself busy starts (true: earlier feedback goes) or ends. */
    private val onBusy: (Boolean) -> Unit,
    private val onError: (SyncErrorCode) -> Unit,
) {
    private var pollJob: Job? = null
    private var held = false

    fun launch(busy: Boolean = false, block: suspend () -> Unit): Job {
        if (busy) onBusy(true)
        return scope.launch {
            try {
                block()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                onError(syncErrorCode(error))
            } finally {
                if (busy) onBusy(false)
            }
        }
    }

    fun startPolling() {
        val interval = pollIntervalMillis ?: return
        if (held) return
        if (pollJob?.isActive == true) return
        pollJob = scope.launch {
            while (isActive) {
                delay(interval)
                try {
                    poll()
                } catch (error: CancellationException) {
                    throw error
                } catch (_: Throwable) {
                    // Retried on the next tick; the status carries the error.
                }
            }
        }
    }

    fun stopPolling() {
        pollJob?.cancel()
        pollJob = null
    }

    /** No polling until [release], whoever asks for it meanwhile. */
    fun hold() {
        held = true
        stopPolling()
    }

    fun release() {
        held = false
    }
}

/** A person can open the folder of the ledger. On Android nobody can: a path into it leads nowhere. */
internal expect val LedgerFolderInReach: Boolean

/** After joining a group by code; [backup] is where the replaced entries went. */
internal fun joinedNotice(peerName: String, backup: String?, folderInReach: Boolean = LedgerFolderInReach): String = when {
    backup == null -> "Joined the group of $peerName"
    folderInReach -> "Joined the group of $peerName. Your previous entries were saved to $backup"
    else -> "Joined the group of $peerName. Your previous entries are kept: Settings, Data"
}

/** [joinedNotice] of a ledger that has not all arrived yet. */
internal fun unfinishedNotice(peerName: String, backup: String?, folderInReach: Boolean = LedgerFolderInReach): String = when {
    backup == null ->
        "Joined the group of $peerName. The ledger is still on its way: keep both devices on, it arrives by itself"
    folderInReach ->
        "Joined the group of $peerName. Your previous entries were saved to $backup. The ledger is still on its way: keep both devices on, it arrives by itself"
    else ->
        "Joined the group of $peerName. Your previous entries are kept: Settings, Data. The ledger is still on its way: keep both devices on, it arrives by itself"
}

/** After the recovery key brought the group back. */
internal fun recoveredNotice(backup: String?, folderInReach: Boolean = LedgerFolderInReach): String = when {
    backup == null ->
        "Restored with the recovery key. The ledger arrives when another device of the account goes online"
    folderInReach ->
        "Restored with the recovery key. Your previous entries were saved to $backup. The ledger arrives when another device of the account goes online"
    else ->
        "Restored with the recovery key. Your previous entries are kept: Settings, Data. The ledger arrives when another device of the account goes online"
}
