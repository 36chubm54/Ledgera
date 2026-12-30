package app.ledgera.lock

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
    /** The ledger and the cloud may have different recovery keys: the one typed becomes the key of both. */
    data object OneKey : ProtectionDialog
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
        ProtectionUiState(protection.encrypted, keyFileLost = protection.keyFileLost, error = failure),
    )
    val state: StateFlow<ProtectionUiState> = mutableState.asStateFlow()

    private val mutableChange = MutableStateFlow<ProtectionChange?>(null)
    val change: StateFlow<ProtectionChange?> = mutableChange.asStateFlow()

    /** Whether the cloud has the recovery key of the ledger. */
    val keyMatch: StateFlow<RecoveryKeyMatch> = protection.agreement.match

    /** The card comes on screen, or a new ledger is about to be offered protection. */
    fun look() {
        scope.launch {
            withContext(dispatcher) {
                // Also for a profile that does not use the cloud itself.
                if (protection.agreement.inDoubt) runCatching { protection.agreement.seen(cloud.copies()) }
            }
        }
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
    fun oneKey() = show(ProtectionDialog.OneKey)
    fun newKeyUnusedRead() {
        scope.launch { withContext(dispatcher) { protection.agreement.dismiss() } }
    }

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
        val saved = if (about.renew) null else cloud.copies()?.keyIds?.isNotEmpty()
        val next = if (saved == true) {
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
        decide(withContext(dispatcher) { protection.agreement.renew(cloud, dialog.key) })
    }

    fun useCloudKey(typed: String) = run("The recovery key could not be checked") {
        decide(withContext(dispatcher) { protection.agreement.takeCloudKey(cloud, typed) })
    }

    fun confirmDisable() = decide(ProtectionChange.Decrypt)

    fun checkKey(typed: String) = run("The recovery key could not be checked") {
        val found = withContext(dispatcher) { protection.agreement.check(cloud, typed) }
        val notice = when {
            !found.ledger -> null
            found.cloud == true -> "The recovery key is right: it opens this ledger and its copy in the cloud"
            found.cloud == false -> null
            found.cloudReached -> "The recovery key is right: it opens this ledger"
            else -> "The recovery key is right: it opens this ledger. The cloud did not answer, so its copy was not checked"
        }
        val problem = when {
            !found.ledger -> "This key opens the copy in the cloud, but not this ledger"
            found.cloud == false -> "This key opens this ledger, but not its copy in the cloud"
            else -> null
        }
        mutableState.update {
            it.copy(dialog = null, reminder = it.reminder && !found.ledger, notice = notice, error = problem)
        }
    }

    /** [typed] stays the only recovery key: the side that has another one gets it. */
    fun useOneKey(typed: String) = run("The recovery key could not be checked") {
        val change = withContext(dispatcher) { protection.agreement.align(cloud, typed) }
        if (change != null) {
            decide(change)
            return@run
        }
        val notice = "One recovery key opens the ledger and its copy in the cloud"
        mutableState.update { it.copy(dialog = null, reminder = false, notice = notice) }
        cloud.tell(notice)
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
                error = "The protection was not changed: something was still being saved. Try again in a moment",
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
