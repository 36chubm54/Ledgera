package app.ledgera.settings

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
    /** The raw message of a failed action. */
    private val onError: (String) -> Unit,
) {
    private var pollJob: Job? = null

    fun launch(busy: Boolean = false, block: suspend () -> Unit) {
        if (busy) onBusy(true)
        scope.launch {
            try {
                block()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                onError(error.message.orEmpty())
            } finally {
                if (busy) onBusy(false)
            }
        }
    }

    fun startPolling() {
        val interval = pollIntervalMillis ?: return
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
}

/** The code an engine error ends with: `wrong_code` of `… [sync:wrong_code]`, empty without one. */
internal fun engineErrorCode(message: String, mark: String): String =
    message.substringAfterLast(mark, "").substringBefore(']')

/** Errors that mean the same over the local network and through the cloud. */
internal fun sharedSyncError(code: String): String? = when (code) {
    "wrong_code" -> "Wrong pairing code"
    "group_exists" ->
        "Your account already has other devices. Enter the code of one of them in the Account card, or start a new group there"
    "not_paired" -> "This device is not paired yet"
    "base_currency" -> "Devices use different base currencies: sync is not possible"
    "update_app" ->
        "Another device runs a newer Ledgera, so sync is paused. Update Ledgera on this device; edits wait and nothing is lost."
    else -> null
}

/** Secure storage errors come from this app, not from the engine, and carry no code. */
internal fun isSecureStorageError(message: String): Boolean {
    val text = message.lowercase()
    return "secure storage" in text || "keychain" in text || "credential" in text
}

/** After joining a group by code; [backup] is where the replaced entries went. */
internal fun joinedNotice(peerName: String, backup: String?): String =
    if (backup != null) {
        "Joined the group of $peerName. Your previous entries were saved to $backup"
    } else {
        "Joined the group of $peerName"
    }
