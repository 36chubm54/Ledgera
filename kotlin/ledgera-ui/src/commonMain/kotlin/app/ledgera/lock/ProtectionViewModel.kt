package app.ledgera.lock

import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.SyncException
import app.ledgera.settings.syncErrorText
import kotlin.random.Random
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The copy of the group key in the cloud, which the same recovery key opens. */
interface CloudRecovery {
    /** Null while this device does not talk to the cloud. Throws when the server does not answer. */
    suspend fun cloudRecoveryState(): RecoveryKeyState?
    /** Throws when [recoveryKey] does not open the copy. */
    suspend fun checkCloudRecovery(recoveryKey: String)
    suspend fun saveCloudRecovery(recoveryKey: String)
    /** The cloud belongs to another profile and may have a recovery key: here it cannot be asked. */
    suspend fun cloudInAnotherProfile(): Boolean = false
}

sealed interface ProtectionDialog {
    /** What encryption, or a new key when [renew], does and does not do. */
    data class About(val renew: Boolean) : ProtectionDialog
    /** Another profile is encrypted: the same recovery key will open this one. */
    data object AboutShared : ProtectionDialog
    /** [group]: which four characters (from 1) the person types back. Not a data class: it holds a key. */
    class NewKey(val key: String, val group: Int, val renew: Boolean) : ProtectionDialog
    /** The cloud has a recovery key already: the ledger gets the same. */
    data object CloudKey : ProtectionDialog
    data object Disable : ProtectionDialog
    data object Check : ProtectionDialog
}

data class ProtectionUiState(
    val encrypted: Boolean,
    /** False: there is nowhere to keep the key, so encryption cannot be turned on. */
    val storeAvailable: Boolean = true,
    val reminder: Boolean = false,
    val dialog: ProtectionDialog? = null,
    val busy: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
)

/** The protection card and its dialogs. They only collect a decision: [change] is carried out after the ledger closed. */
class ProtectionViewModel(
    private val protection: LedgerProtection,
    private val cloud: CloudRecovery,
    private val scope: CoroutineScope,
    private val dispatcher: CoroutineDispatcher,
    /** How the last change of this ledger failed. */
    failure: String? = null,
) {
    private val mutableState = MutableStateFlow(ProtectionUiState(protection.encrypted, error = failure))
    val state: StateFlow<ProtectionUiState> = mutableState.asStateFlow()

    private val mutableChange = MutableStateFlow<ProtectionChange?>(null)
    val change: StateFlow<ProtectionChange?> = mutableChange.asStateFlow()

    /** The card comes on screen, or a new ledger is about to be offered protection. */
    fun look() {
        scope.launch {
            val (available, reminder) = withContext(dispatcher) {
                runCatching { protection.storeAvailable() }.getOrDefault(false) to protection.reminderDue()
            }
            mutableState.update { it.copy(storeAvailable = available, reminder = reminder) }
        }
    }

    /** Whether to remind of the recovery key outside the card; true once. */
    suspend fun takeReminder(): Boolean = withContext(dispatcher) { protection.takeReminder() }

    fun enable() = run("The recovery key could not be made") {
        val shared = withContext(dispatcher) { protection.hasSharedKey() }
        show(if (shared) ProtectionDialog.AboutShared else ProtectionDialog.About(renew = false))
    }

    fun encryptAsOthers() = decide(ProtectionChange.EncryptAsOthers)
    fun renew() = show(ProtectionDialog.About(renew = true))
    fun disable() = show(ProtectionDialog.Disable)
    fun check() = show(ProtectionDialog.Check)

    fun close() {
        if (!state.value.busy) show(null)
    }

    private fun show(dialog: ProtectionDialog?) =
        mutableState.update { it.copy(dialog = dialog, error = null, notice = null) }

    fun remindNoMore() {
        mutableState.update { it.copy(reminder = false) }
        scope.launch { withContext(dispatcher) { protection.dropReminder() } }
    }

    /** From the explanation to the key: a new one, or the one the cloud has already. */
    fun next() = run("The recovery key could not be made") {
        val about = state.value.dialog as? ProtectionDialog.About ?: return@run
        if (cloud.cloudInAnotherProfile()) {
            mutableState.update {
                it.copy(error = "Your cloud account opens with the same recovery key. Open the first profile and do this there")
            }
            return@run
        }
        val next = if (!about.renew && cloud.cloudRecoveryState() == RecoveryKeyState.SAVED) {
            ProtectionDialog.CloudKey
        } else {
            val key = withContext(dispatcher) { protection.newRecoveryKey() }
            ProtectionDialog.NewKey(key, group = Random.nextInt(1, key.split('-').size + 1), renew = about.renew)
        }
        show(next)
    }

    /** [typed]: the four characters asked for, to know that the key was written down. */
    fun confirmNewKey(typed: String) = run("The cloud did not take the new key. Nothing was changed") {
        val dialog = state.value.dialog as? ProtectionDialog.NewKey ?: return@run
        if (canonical(typed) != dialog.key.split('-')[dialog.group - 1]) {
            mutableState.update { it.copy(error = "These are not the characters of the key. Look at what you saved") }
            return@run
        }
        if (!dialog.renew) {
            decide(ProtectionChange.Encrypt(dialog.key))
            return@run
        }
        // Before the ledger: when the server does not answer, both still open with the old key.
        if (cloud.cloudRecoveryState() == RecoveryKeyState.SAVED) cloud.saveCloudRecovery(dialog.key)
        decide(ProtectionChange.Renew(dialog.key))
    }

    fun useCloudKey(typed: String) = run("The recovery key could not be checked") {
        cloud.checkCloudRecovery(typed)
        decide(ProtectionChange.Encrypt(typed))
    }

    fun confirmDisable() = decide(ProtectionChange.Decrypt)

    fun checkKey(typed: String) = run("The recovery key could not be checked") {
        withContext(dispatcher) { protection.checkRecoveryKey(typed) }
        mutableState.update { it.copy(dialog = null, reminder = false, notice = "The recovery key is right: it opens this ledger") }
    }

    /** After "Save to file": where it went, or null when the person cancelled. */
    fun keySaved(path: String?, error: String? = null) = mutableState.update {
        it.copy(error = error, notice = path?.let { saved -> "The recovery key was saved to $saved" })
    }

    private fun decide(change: ProtectionChange) {
        show(null)
        mutableChange.value = change
    }

    private fun run(failure: String, work: suspend () -> Unit) {
        if (state.value.busy) return
        mutableState.update { it.copy(busy = true, error = null, notice = null) }
        scope.launch {
            val error = try {
                work()
                null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: LedgerRecoveryException) {
                refused.message
            } catch (refused: SyncException) {
                syncErrorText(refused.code, cloud = true)
            } catch (_: Exception) {
                failure
            }
            mutableState.update { it.copy(busy = false, error = error ?: it.error) }
        }
    }

    /** The key has no letters that look like digits; the engine reads them the same way. */
    private fun canonical(typed: String) = typed.filter { it.isLetterOrDigit() }.uppercase()
        .replace('O', '0').replace('I', '1').replace('L', '1')
}
