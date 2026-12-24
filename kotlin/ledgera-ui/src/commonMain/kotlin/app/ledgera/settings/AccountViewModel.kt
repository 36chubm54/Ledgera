package app.ledgera.settings

import app.ledgera.bridge.CloudSyncEngine
import app.ledgera.model.CloudAccount
import app.ledgera.model.CloudPairing
import app.ledgera.model.CloudSignIn
import app.ledgera.model.CloudStatus
import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.SyncJoinResult
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Where the cloud account lives on this device. The device token belongs in the operating
 * system's secure storage; the server address and email are plain preferences.
 */
interface CloudSettingsStore {
    /** The server this build points to; empty when the user enters their own. */
    fun defaultServer(): String = ""
    fun server(): String?
    fun email(): String?
    fun saveAccount(server: String, email: String)
    /** The stored token, or null. Throws when secure storage cannot be read. */
    fun loadDeviceToken(): String?
    fun saveDeviceToken(token: String)
    fun clearDeviceToken()
}

/** Keeps everything in memory: the account is forgotten when the app closes. */
class InMemoryCloudSettingsStore(
    private val default: String = "",
    private var server: String? = null,
    private var email: String? = null,
    private var token: String? = null,
) : CloudSettingsStore {
    override fun defaultServer(): String = default
    override fun server(): String? = server
    override fun email(): String? = email
    override fun saveAccount(server: String, email: String) { this.server = server; this.email = email }
    override fun loadDeviceToken(): String? = token
    override fun saveDeviceToken(token: String) { this.token = token }
    override fun clearDeviceToken() { token = null }
}

/** What cloud sync needs from local-network sync, which it runs on top of. */
interface CloudSyncHost {
    fun isRunning(): Boolean
    /** Starts local-network sync if it is off. */
    suspend fun ensureRunning()
    fun hasGroupKey(): Boolean
    /** Starts a new group on this device (the account's first device). */
    suspend fun createGroupKey()
    /** Starts a new group though the account has other devices: they are gone, the user says. */
    suspend fun startNewGroup()
    /** Revokes a device everywhere: a new group key, and out of the account. Returns the notice to show. */
    suspend fun revokeFromGroup(deviceId: String): String
    suspend fun adoptGroupKey(key: String)
    suspend fun ledgerHasEntries(): Boolean
    /** Tells [listener] what happens to the group outside the Account card. */
    fun listen(listener: CloudSyncListener)
}

/** How the group's changes reach the cloud account on this device. */
interface CloudSyncListener {
    /** This device is about to leave the group: it signs out of the account too. */
    suspend fun onLeaveGroup()
    /** The group has a new key. True when that voids the account's recovery key. */
    fun onKeyReplaced(): Boolean
}

enum class AccountStage {
    /** "Use without an account": nothing goes to the cloud. */
    SIGNED_OUT,
    /** A code was mailed; waiting for the user to type it. */
    CODE_SENT,
    SIGNED_IN,
}

data class AccountUiState(
    val stage: AccountStage = AccountStage.SIGNED_OUT,
    /** The build's server; when empty the user enters their own. */
    val defaultServer: String = "",
    val server: String = "",
    val email: String = "",
    val busy: Boolean = false,
    /** Seconds until another code can be asked for. */
    val resendInSeconds: Long = 0,
    val status: CloudStatus? = null,
    val account: CloudAccount? = null,
    val pairing: CloudPairing? = null,
    val pairingSecondsLeft: Long = 0,
    /** Joining by code with entries of this ledger's own: the code waiting for "merge or replace". */
    val pendingJoinCode: String? = null,
    /** The code waiting for "merge or replace" is a recovery key, not a pairing code. */
    val pendingJoinByRecovery: Boolean = false,
    /** The account's recovery copy of the group key; null until known. */
    val recoveryKeyState: RecoveryKeyState? = null,
    /** A recovery key just made: shown once, until the user says it is saved. */
    val newRecoveryKey: String? = null,
    /** The ledger of the group is coming down after a join. */
    val receiving: Boolean = false,
    /** True when the token could not be kept in secure storage: the next launch asks to sign in again. */
    val tokenNotStored: Boolean = false,
    /** "Sign in with Google" waits for the browser; the page, for opening it again. */
    val googleUrl: String? = null,
    val error: String? = null,
    val notice: String? = null,
) {
    /** The account has other devices and this one has no group key yet: it joins by their code. */
    val needsPairing: Boolean get() = stage == AccountStage.SIGNED_IN && status?.needsPairing == true
}

/**
 * The cloud account on this device: sign-in by an emailed code, cloud sync on top of local-network
 * sync, adding a device by code, the account's devices, signing out and deleting the account.
 */
class AccountViewModel(
    private val engine: CloudSyncEngine,
    private val store: CloudSettingsStore,
    private val host: CloudSyncHost,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    /** How often the status is polled while signed in; null polls only on demand (tests). */
    pollIntervalMillis: Long? = 2_000,
    private val storeDispatcher: CoroutineDispatcher = Dispatchers.Default,
    /** Pause between pulls while the group's ledger comes down after a join. */
    private val receiveRetryMillis: Long = 1_000,
) {
    private val mutableState = MutableStateFlow(AccountUiState())
    val state: StateFlow<AccountUiState> = mutableState.asStateFlow()

    private var token: String? = null
    /** A revoke voided the recovery key; the server drops its copy a moment later. */
    private var recoveryKeyVoid = false
    private val tasks = SyncTasks(
        scope = scope,
        pollIntervalMillis = pollIntervalMillis,
        poll = ::refreshNow,
        onBusy = { busy ->
            mutableState.update { if (busy) it.copy(busy = true, error = null, notice = null) else it.copy(busy = false) }
        },
        onError = { message ->
            // Stopping the wait for the browser is the user's own doing, not a failure.
            val shown = if (message.endsWith("[relay:google_cancelled]")) null else friendlyCloudError(message)
            mutableState.update { it.copy(error = shown, notice = null) }
        },
    )
    private var resendJob: Job? = null

    init {
        val default = runCatching { store.defaultServer() }.getOrDefault("")
        val server = runCatching { store.server() }.getOrNull() ?: default
        val email = runCatching { store.email() }.getOrNull().orEmpty()
        mutableState.update { it.copy(defaultServer = default, server = server, email = email) }
        host.listen(
            object : CloudSyncListener {
                override suspend fun onLeaveGroup() {
                    if (state.value.stage != AccountStage.SIGNED_IN) return
                    runCatching { engine.cloudSignOut() }
                    forgetSignIn("Signed out. Your data stays on this device")
                }

                override fun onKeyReplaced(): Boolean {
                    if (state.value.account?.hasKeyBackup != true) return false
                    recoveryKeyVoid = true
                    mutableState.update { it.copy(recoveryKeyState = RecoveryKeyState.STALE) }
                    return true
                }
            },
        )
    }

    /** Called once at launch: resumes cloud sync when this device is signed in. */
    fun start() {
        // The first-launch wizard may have signed in before this runs: keep what it did.
        if (state.value.stage != AccountStage.SIGNED_OUT) return
        launchSafely {
            val stored = withContext(storeDispatcher) { runCatching { store.loadDeviceToken() }.getOrNull() }
            if (stored.isNullOrBlank() || state.value.server.isBlank() || state.value.stage != AccountStage.SIGNED_OUT) {
                return@launchSafely
            }
            token = stored
            mutableState.update { it.copy(stage = AccountStage.SIGNED_IN) }
            host.ensureRunning()
            startCloud()
        }
    }

    /** Stops cloud sync while the app closes to be updated; [resumeAfterUpdate] undoes it if it stays open. */
    suspend fun pauseForUpdate() {
        tasks.stopPolling()
        runCatching { engine.stopCloud() }
    }

    /** The next poll starts cloud sync again, once local-network sync runs. */
    fun resumeAfterUpdate() {
        if (state.value.stage == AccountStage.SIGNED_IN) tasks.startPolling()
    }

    fun setServer(value: String) = mutableState.update { it.copy(server = value, error = null) }

    fun setEmail(value: String) = mutableState.update {
        if (it.stage == AccountStage.CODE_SENT) it.copy(email = value, stage = AccountStage.SIGNED_OUT, error = null)
        else it.copy(email = value, error = null)
    }

    /** Mails a sign-in code. */
    fun requestCode() = launchSafely(busy = true) {
        val (server, email) = validated()
        engine.requestCloudCode(server, email)
        mutableState.update { it.copy(stage = AccountStage.CODE_SENT, notice = "We sent a code to $email") }
        startResendTimer()
    }

    /** Back from the code to the email, for another address or server. */
    fun changeEmail() = mutableState.update { it.copy(stage = AccountStage.SIGNED_OUT, error = null, notice = null) }

    /**
     * Signs in with the mailed [code]. Turns on local-network sync if it is off (cloud sync runs
     * on top of it). The account's first device starts the group; on a later one the user enters
     * the code another device of the account shows.
     */
    fun signIn(code: String) = launchSafely(busy = true) {
        val digits = code.filter { it.isDigit() }
        require(digits.length == SIGN_IN_CODE_LENGTH) { "[relay:code_invalid]" }
        val (server, email) = validated()
        host.ensureRunning()
        completeSignIn(server, engine.cloudSignIn(server, email, digits))
    }

    /**
     * Signs in with Google: [openBrowser] opens the consent page in the system browser, and the
     * device is signed in when the browser comes back. The texts are what the browser tab shows then.
     */
    fun signInWithGoogle(openBrowser: (String) -> Unit, signedInText: String, failedText: String) =
        launchSafely(busy = true) {
            val server = validatedServer()
            host.ensureRunning()
            val url = engine.beginGoogleSignIn(server)
            mutableState.update { it.copy(googleUrl = url) }
            // Without a browser the page stays on screen to be opened by hand.
            runCatching { openBrowser(url) }
            val signIn = try {
                engine.finishGoogleSignIn(signedInText, failedText)
            } finally {
                mutableState.update { it.copy(googleUrl = null) }
            }
            completeSignIn(server, signIn)
        }

    /** Stops waiting for the browser; the wait ends with "cancelled", which is not an error. */
    fun cancelGoogleSignIn() {
        scope.launch { runCatching { engine.cancelGoogleSignIn() } }
    }

    private suspend fun completeSignIn(server: String, signIn: CloudSignIn) {
        token = signIn.deviceToken
        val saved = withContext(storeDispatcher) {
            runCatching { store.saveDeviceToken(signIn.deviceToken) }.isSuccess
        }
        runCatching { store.saveAccount(server, signIn.email) }
        resendJob?.cancel()
        mutableState.update {
            it.copy(
                stage = AccountStage.SIGNED_IN,
                server = server,
                email = signIn.email,
                resendInSeconds = 0,
                tokenNotStored = !saved,
                notice = "Signed in as ${signIn.email}",
            )
        }
        startCloud()
        val account = state.value.account
        if (!host.hasGroupKey() && account != null && account.devices.count { !it.current } == 0) {
            host.createGroupKey()
            refreshNow()
        }
    }

    /** Shows a code another device of this account can join with. */
    fun openPairing() = launchSafely(busy = true) {
        if (!host.hasGroupKey()) host.createGroupKey()
        val pairing = engine.openCloudPairing()
        mutableState.update { it.copy(pairing = pairing, pairingSecondsLeft = pairing.expiresInSeconds) }
    }

    fun closePairing() = launchSafely {
        engine.closeCloudPairing()
        mutableState.update { it.copy(pairing = null, pairingSecondsLeft = 0) }
    }

    /** Joins the group of the account's device that shows [code]. */
    fun join(code: String) = launchSafely(busy = true) {
        val normalized = code.filter { it.isLetterOrDigit() }.uppercase()
        require(normalized.isNotEmpty()) { "[relay:wrong_code]" }
        if (asksMergeOrReplace()) {
            mutableState.update { it.copy(pendingJoinCode = normalized, pendingJoinByRecovery = false) }
            return@launchSafely
        }
        completeJoin(normalized, replace = false, byRecovery = false)
    }

    /**
     * Joins the account's group with the recovery key, when no other device of the account is at
     * hand to show a code. The ledger comes from the other devices when they next go online.
     */
    fun restore(recoveryKey: String) = launchSafely(busy = true) {
        val normalized = recoveryKey.filter { it.isLetterOrDigit() }.uppercase()
        require(normalized.length == RECOVERY_KEY_LENGTH) { "[relay:recovery_invalid]" }
        if (asksMergeOrReplace()) {
            mutableState.update { it.copy(pendingJoinCode = normalized, pendingJoinByRecovery = true) }
            return@launchSafely
        }
        completeJoin(normalized, replace = false, byRecovery = true)
    }

    /**
     * A device that has a group key and still needs pairing was left out when the key changed (a marker
     * signed with that key said so): its ledger already is the group's, so it only takes the new key.
     */
    private suspend fun asksMergeOrReplace(): Boolean {
        val leftOut = state.value.needsPairing && host.hasGroupKey()
        return !leftOut && host.ledgerHasEntries()
    }

    /** Answer to "merge or replace" before joining. */
    fun confirmJoin(replace: Boolean) {
        val code = state.value.pendingJoinCode ?: return
        val byRecovery = state.value.pendingJoinByRecovery
        mutableState.update { it.copy(pendingJoinCode = null, pendingJoinByRecovery = false) }
        launchSafely(busy = true) { completeJoin(code, replace, byRecovery) }
    }

    fun cancelJoin() = mutableState.update { it.copy(pendingJoinCode = null, pendingJoinByRecovery = false) }

    private suspend fun completeJoin(code: String, replace: Boolean, byRecovery: Boolean) {
        // The background pull may take the ledger first, even before the join returns, so a manual
        // exchange then receives nothing: what the status counts since now arrived too.
        val before = runCatching { engine.cloudStatus()?.received }.getOrNull() ?: 0L
        val result: SyncJoinResult =
            if (byRecovery) engine.restoreCloudGroup(code, replace) else engine.joinCloudGroup(code, replace)
        host.adoptGroupKey(result.groupKey)
        val backup = result.backupPath
        mutableState.update {
            it.copy(
                receiving = true,
                notice = when {
                    byRecovery && backup != null ->
                        "Restored with the recovery key. Your previous entries were saved to $backup. The ledger arrives when another device of the account goes online"
                    byRecovery ->
                        "Restored with the recovery key. The ledger arrives when another device of the account goes online"
                    else -> joinedNotice(result.peerName, backup)
                },
            )
        }
        // The other device sends its ledger right after the answer: take it now, so the first-launch
        // wizard sees a filled ledger, instead of waiting for the background pull.
        try {
            for (attempt in 1..RECEIVE_ATTEMPTS) {
                val pulled = runCatching { engine.cloudSyncNow().second }.getOrDefault(0)
                val arrived = runCatching { engine.cloudStatus()?.received }.getOrNull() ?: before
                if (pulled > 0 || arrived > before) break
                delay(receiveRetryMillis)
            }
        } finally {
            mutableState.update { it.copy(receiving = false) }
        }
        refreshNow()
    }

    /** Makes a new recovery key, in place of an earlier one; it is shown once. */
    fun createRecoveryKey() = launchSafely(busy = true) {
        val key = engine.createRecoveryKey()
        recoveryKeyVoid = false
        mutableState.update { it.copy(newRecoveryKey = key, recoveryKeyState = RecoveryKeyState.SAVED) }
        refreshNow()
    }

    /** The user saved the key shown once: it is not shown again. */
    fun dismissRecoveryKey() = mutableState.update { it.copy(newRecoveryKey = null) }

    /** After "Save to file": where it went, or null when the user cancelled or saving failed. */
    fun recoveryKeySaved(path: String?, failed: Boolean = false) = mutableState.update {
        when {
            failed -> it.copy(error = "The recovery key could not be saved to the file", notice = null)
            path != null -> it.copy(notice = "The recovery key was saved to $path", error = null)
            else -> it
        }
    }

    fun deleteRecoveryKey() = launchSafely(busy = true) {
        engine.deleteRecoveryKey()
        recoveryKeyVoid = false
        mutableState.update {
            it.copy(recoveryKeyState = RecoveryKeyState.NONE, notice = "The recovery key was deleted")
        }
        refreshNow()
    }

    fun syncNow() = launchSafely(busy = true) {
        val (sent, received) = engine.cloudSyncNow()
        mutableState.update {
            it.copy(
                notice = if (sent > 0 || received > 0) {
                    "Exchange finished: received $received, sent $sent"
                } else {
                    "Everything is up to date"
                },
            )
        }
        refreshNow()
    }

    fun revokeDevice(deviceId: String) = launchSafely(busy = true) {
        val notice = host.revokeFromGroup(deviceId)
        refreshNow()
        mutableState.update { it.copy(notice = notice) }
    }

    /** The account's other devices are gone: this one starts a new group with its own ledger. */
    fun startNewGroup() = launchSafely(busy = true) {
        host.startNewGroup()
        refreshNow()
        mutableState.update { it.copy(notice = "A new group was started. Add your devices with a pairing code from this one") }
    }

    /** Signs this device out of the cloud. The ledger stays, and so does sync over the local network. */
    fun signOut() = launchSafely(busy = true) {
        runCatching { engine.cloudSignOut() }
        forgetSignIn("Signed out. Your data stays on this device")
    }

    /** Deletes the account and everything the server keeps for it; every device is signed out. */
    fun deleteAccount() = launchSafely(busy = true) {
        engine.deleteCloudAccount()
        forgetSignIn("The account was deleted. Your data stays on this device")
    }

    fun clearFeedback() = mutableState.update { it.copy(error = null, notice = null) }

    /** Polls the status (and restarts cloud sync after local-network sync was turned off and on). */
    suspend fun refreshNow() {
        if (state.value.stage != AccountStage.SIGNED_IN) return
        var status = engine.cloudStatus()
        val stored = token
        if ((status == null || !status.running) && !(status?.signedOut ?: false) && stored != null && host.isRunning()) {
            status = engine.startCloud(state.value.server, stored)
        }
        if (status?.signedOut == true) {
            forgetSignIn("This device was signed out of the cloud. Sign in again to sync through it")
            return
        }
        val latest = status
        val account = if (latest?.running == true) runCatching { engine.cloudAccount() }.getOrNull() else null
        val pairingOpen = latest?.pairingOpen == true
        // The copy's state costs a request: asked once it exists, again only when it comes or goes.
        val known = state.value.recoveryKeyState
        val recovery = when {
            account == null -> known
            recoveryKeyVoid -> RecoveryKeyState.STALE
            !account.hasKeyBackup -> RecoveryKeyState.NONE
            known == null || known == RecoveryKeyState.NONE ->
                runCatching { engine.recoveryKeyState() }.getOrNull() ?: known
            else -> known
        }
        mutableState.update { current ->
            current.copy(
                status = latest,
                recoveryKeyState = recovery,
                account = account ?: current.account,
                pairing = if (pairingOpen) current.pairing else null,
                pairingSecondsLeft = if (pairingOpen) latest.pairingExpiresInSeconds else 0,
            )
        }
    }

    fun close() {
        tasks.stopPolling()
        resendJob?.cancel()
    }

    private suspend fun startCloud() {
        val stored = token ?: return
        if (!host.isRunning()) return
        val status = engine.startCloud(state.value.server, stored)
        mutableState.update { it.copy(status = status) }
        refreshNow()
        tasks.startPolling()
    }

    private suspend fun forgetSignIn(notice: String) {
        tasks.stopPolling()
        runCatching { engine.stopCloud() }
        token = null
        recoveryKeyVoid = false
        withContext(storeDispatcher) { runCatching { store.clearDeviceToken() } }
        mutableState.update {
            AccountUiState(
                defaultServer = it.defaultServer,
                server = it.server,
                email = it.email,
                notice = notice,
            )
        }
    }

    private fun validatedServer(): String {
        val current = state.value
        val server = current.server.trim().ifEmpty { current.defaultServer }
        require(server.isNotEmpty()) { "[relay:server_address]" }
        return server
    }

    private fun validated(): Pair<String, String> {
        val server = validatedServer()
        val email = state.value.email.trim()
        require(email.isNotEmpty()) { "[relay:email_required]" }
        require(email.length <= MAX_EMAIL_LENGTH && EMAIL_PATTERN.matches(email)) { "[relay:email_invalid]" }
        return server to email
    }

    private fun startResendTimer() {
        resendJob?.cancel()
        resendJob = scope.launch {
            var left = RESEND_SECONDS
            while (isActive && left > 0) {
                mutableState.update { it.copy(resendInSeconds = left) }
                delay(1_000)
                left--
            }
            mutableState.update { it.copy(resendInSeconds = 0) }
        }
    }

    private fun launchSafely(busy: Boolean = false, block: suspend () -> Unit) = tasks.launch(busy, block)

    private companion object {
        const val SIGN_IN_CODE_LENGTH = 6
        const val RESEND_SECONDS = 60L
        const val RECEIVE_ATTEMPTS = 15
        const val RECOVERY_KEY_LENGTH = 24
        /** The server's rule: one "@", and a domain with a dot that neither starts nor ends it. */
        val EMAIL_PATTERN = Regex("[^@\\s]+@[^@\\s.][^@\\s]*\\.[^@\\s]*[^@\\s.]")
        const val MAX_EMAIL_LENGTH = 254
    }
}

/** Maps cloud errors (`… [relay:code]`) to messages the localization catalogs know. */
internal fun friendlyCloudError(message: String): String {
    val code = engineErrorCode(message, CLOUD_ERROR_CODE_MARK)
    return sharedSyncError(code) ?: when (code) {
        "signed_out" -> "This device was signed out of the cloud. Sign in again to sync through it"
        "email_required" -> "Enter your email address"
        "email_invalid" -> "This email address is not valid: check it for typos"
        "google_disabled" -> "This server does not offer signing in with Google"
        "google_timeout" -> "The browser did not come back from Google in 5 minutes: try again"
        "google_refused" -> "Google did not confirm the sign-in: try again"
        "google_email_unverified" -> "The email address of this Google account is not verified"
        "google_unavailable" -> "Google could not be reached from the server: try again later"
        "google_cancelled" -> "Signing in with Google was cancelled"
        "email_not_allowed" -> "This server does not accept this email address"
        "code_invalid" -> "Wrong sign-in code"
        "code_expired" -> "The sign-in code has expired: ask for a new one"
        "code_attempts" -> "Too many wrong codes: ask for a new one"
        "rate_limited" -> "Too many attempts: wait a minute and try again"
        "device_limit" -> "This account already has the most devices it can have: revoke one first"
        "quota" -> "The account has run out of cloud space"
        "server_address" -> "Enter the server address: it must start with https://"
        "unreachable" -> "The cloud server is not reachable"
        "recovery_wrong" -> "Wrong recovery key"
        "recovery_invalid" -> "A recovery key has 24 letters and digits: check it for typos"
        "recovery_missing" -> "This account has no recovery key: join with a code from another device"
        "no_answer" -> "No device answered: check that the code is still shown on the other device"
        "pairing_closed" -> "The other device is not showing a code: press Add a device there and enter the new code"
        "other_group" -> "Your other devices moved to a new group key: pair this device again"
        "stale_device" -> "Changes from a device with an old group key were skipped: pair that device again"
        "stopped" -> "Cloud sync is not running"
        else ->
            if (isSecureStorageError(message)) "The sign-in could not be saved to secure storage" else "Cloud sync failed"
    }
}

private const val CLOUD_ERROR_CODE_MARK = "[relay:"
