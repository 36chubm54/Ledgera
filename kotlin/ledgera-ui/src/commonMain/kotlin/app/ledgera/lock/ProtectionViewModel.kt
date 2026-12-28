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

/** The copies of the group keys in the cloud, which the same recovery key opens. */
interface CloudRecovery {
    /** Of any profile of the account. Null while this device is not signed in. Throws when the server does not answer. */
    suspend fun cloudRecoveryState(): RecoveryKeyState?
    /** Throws when [recoveryKey] opens no copy. */
    suspend fun checkCloudRecovery(recoveryKey: String)
    /** For every profile of this device that is in the cloud. */
    suspend fun saveCloudRecovery(recoveryKey: String)
}

sealed interface ProtectionDialog {
    /** What encryption, or a new key when [renew], does and does not do. */
    data class About(val renew: Boolean) : ProtectionDialog
    /** Another profile is encrypted: the same recovery key will open this one. */
    data object AboutShared : ProtectionDialog
    /**
     * [group]: which four characters (from 1) the person types back. [signedIn]: false when nobody
     * could ask the account for its key. Not a data class: it holds a key.
     */
    class NewKey(val key: String, val group: Int, val renew: Boolean, val signedIn: Boolean) : ProtectionDialog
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
    /** The recovery key opens this ledger no more, until a new one is made. */
    val keyFileLost: Boolean = false,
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
    private val mutableState = MutableStateFlow(
        ProtectionUiState(protection.encrypted, keyFileLost = protection.keyFileLost, error = failure ?: protection.cloudAhead()),
    )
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

    /** What to say about the recovery key when the ledger has opened: the reminder comes once, a lost key file every time. */
    suspend fun takeNotice(): String? = when {
        protection.keyFileLost -> "The recovery key does not open the ledger any more. Make a new one in Settings, on the Data page"
        withContext(dispatcher) { protection.takeReminder() } ->
            "Do you still have the recovery key of the ledger? Check it in Settings, on the Data page"
        else -> null
    }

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
        val saved = if (about.renew) null else cloud.cloudRecoveryState()
        val next = if (saved == RecoveryKeyState.SAVED) {
            ProtectionDialog.CloudKey
        } else {
            val key = withContext(dispatcher) { protection.newRecoveryKey() }
            ProtectionDialog.NewKey(key, group = Random.nextInt(1, key.split('-').size + 1), about.renew, signedIn = saved != null)
        }
        show(next)
    }

    /** [typed]: the four characters asked for, to know that the key was written down. */
    fun confirmNewKey(typed: String) = run("The cloud did not take the new key. Nothing was changed") {
        val dialog = state.value.dialog as? ProtectionDialog.NewKey ?: return@run
        if (RecoveryKeyText.canonical(typed) != dialog.key.split('-')[dialog.group - 1]) {
            mutableState.update { it.copy(error = "These are not the characters of the key. Look at what you saved") }
            return@run
        }
        if (!dialog.renew) {
            decide(ProtectionChange.Encrypt(dialog.key, cloudHasKey = dialog.signedIn))
            return@run
        }
        // Before the ledger: when the server does not answer, both still open with the old key.
        val saved = cloud.cloudRecoveryState()
        if (saved == RecoveryKeyState.SAVED) {
            cloud.saveCloudRecovery(dialog.key)
            withContext(dispatcher) { protection.cloudTookNewKey() }
        }
        decide(ProtectionChange.Renew(dialog.key, cloudHasKey = saved != null))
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

    /** The ledger did not close for the change, so the same one can be decided again. */
    fun notChanged() {
        mutableChange.value = null
        mutableState.update {
            it.copy(
                error = protection.cloudAhead()
                    ?: "The protection was not changed: something was still being saved. Try again in a moment",
            )
        }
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
}
