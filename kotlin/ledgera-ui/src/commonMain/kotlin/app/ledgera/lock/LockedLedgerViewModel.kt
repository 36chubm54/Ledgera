package app.ledgera.lock

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class LockedLedgerUiState(
    val recoverable: Boolean,
    val storeFailed: Boolean,
    val unlocking: Boolean = false,
    val busy: Boolean = false,
    val error: String? = null,
    /** The chosen backup is protected: its password is being asked for. */
    val protectedBackup: String? = null,
    val backupError: String? = null,
)

/** The three ways out of a locked ledger, and another try when the password store did not answer. */
class LockedLedgerViewModel(
    private val gate: LedgerGate,
    locked: LedgerDoor.Locked,
    private val scope: CoroutineScope,
    private val dispatcher: CoroutineDispatcher,
    /** Runs the replacement: a new ledger starts on its own, and this device's sync and cloud sign-in belonged to the locked one. */
    private val leavingSync: (replace: () -> Unit) -> Unit,
    /** The ledger can be opened now; the text is a notice for the open window. */
    private val onOpen: (String?) -> Unit,
) {
    private val mutableState = MutableStateFlow(LockedLedgerUiState(locked.recoverable, locked.storeFailed))
    val state: StateFlow<LockedLedgerUiState> = mutableState.asStateFlow()

    fun tryAgain() = run("The ledger database could not be opened") {
        when (val door = gate.open()) {
            LedgerDoor.Open -> onOpen(null)
            LedgerDoor.Damaged -> error("damaged")
            is LedgerDoor.Locked -> mutableState.update {
                it.copy(recoverable = door.recoverable, storeFailed = door.storeFailed)
            }
        }
    }

    fun recover(recoveryKey: String) = run("The ledger could not be unlocked", unlocking = true) {
        val kept = gate.recover(recoveryKey)
        onOpen(
            if (kept) null
            else "The key could not be saved in the system password store. Next time Ledgera will ask for the recovery key again",
        )
    }

    /** [secret]: the password or the recovery key of a protected backup, once it was asked for. */
    fun restore(backup: String, secret: String? = null) =
        run("The backup could not be restored. The locked ledger was not changed") {
            try {
                startNew(backup, secret)
            } catch (locked: BackupSecretException) {
                mutableState.update {
                    it.copy(protectedBackup = backup, backupError = if (locked.wrong) locked.message else null)
                }
            }
        }

    fun cancelRestore() = mutableState.update { it.copy(protectedBackup = null, backupError = null) }

    fun startNew() = run("A new ledger could not be started. The locked ledger was not changed") { startNew(null, null) }

    private fun startNew(backup: String?, secret: String?) {
        leavingSync { gate.startNew(backup, secret) }
        onOpen(null)
    }

    private fun run(failure: String, unlocking: Boolean = false, work: () -> Unit) {
        if (state.value.busy) return
        mutableState.update { it.copy(busy = true, unlocking = unlocking, error = null) }
        scope.launch {
            val error = withContext(dispatcher) { runCatching(work) }.exceptionOrNull()
            mutableState.update {
                it.copy(
                    busy = false,
                    unlocking = false,
                    protectedBackup = it.protectedBackup.takeIf { error == null },
                    error = error?.let { cause -> (cause as? LedgerRecoveryException)?.message ?: failure },
                )
            }
        }
    }
}
