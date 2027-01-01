package app.ledgera.settings

import app.ledgera.bridge.CloudSyncEngine
import app.ledgera.lock.CloudCopies
import app.ledgera.lock.CloudRecovery
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.OpenedCopies
import app.ledgera.lock.RecoveryKeyAgreement
import app.ledgera.lock.RecoveryKeyMatch
import app.ledgera.lock.RecoveryKeyText
import app.ledgera.model.CloudAccess
import app.ledgera.model.CloudAccount
import app.ledgera.model.CloudPairing
import app.ledgera.model.CloudSignIn
import app.ledgera.model.CloudStatus
import app.ledgera.model.ProfileGroup
import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.SavedLedger
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncLoading
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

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

    /** Whether this profile syncs through the account, which all profiles share. */
    fun participates(): Boolean = true
    fun setParticipates(participates: Boolean) = Unit

    /** Another profile does, so this device stays signed in without this one. */
    fun othersParticipate(): Boolean = false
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
    /** It is in a group, but secure storage did not give its key. */
    fun keyMissing(): Boolean = false
    /** The open ledger and its group; null while sync is off. */
    fun openLedger(): ProfileGroup? = null
    suspend fun otherLedgers(): List<ProfileGroup> = emptyList()
    /** Before a group is joined: none of the other profiles may be in it. */
    suspend fun tellOtherLedgers() = Unit
    /** Starts a new group on this device (the account's first device). */
    suspend fun createGroupKey()
    /** Starts a new group though the account has other devices: they are gone, the user says. */
    suspend fun startNewGroup()
    /** Revokes a device everywhere: a new group key, and out of the account. Returns the notice to show. */
    suspend fun revokeFromGroup(deviceId: String): String
    suspend fun adoptGroupKey(key: String)
    /**
     * Runs [enter], which enters a group and then takes its ledger, and tells [show] how far it is. The
     * key is stored meanwhile. Null when the person stopped the load: everything is as it was before.
     */
    suspend fun entering(show: (SyncLoading) -> Unit, enter: suspend () -> SyncJoinResult): SyncJoinResult? = enter()
    /** Stops the load of [entering]. */
    fun cancelLoad() = Unit
    suspend fun ledgerHasEntries(): Boolean
    /** Tells [listener] what happens to the group outside the Account card. */
    fun listen(listener: CloudSyncListener)
}

/** How the group's changes reach the cloud account on this device. */
interface CloudSyncListener {
    /** This profile is about to leave the group: the cloud sends and takes nothing until [onGroupLeft]. */
    suspend fun onLeavingGroup()
    /** The group was [left], and the cloud goes off for this profile; or it stayed, and the cloud goes on. */
    suspend fun onGroupLeft(left: Boolean)
    /** A device was revoked: it leaves the account too. */
    suspend fun onRevoked(deviceId: String)
    /** The group has a new key. True when that voids the account's recovery key. */
    fun onKeyReplaced(): Boolean
}

enum class AccountStage {
    /** "Use without an account": nothing goes to the cloud. */
    SIGNED_OUT,
    /** A code was mailed; waiting for the user to type it. */
    CODE_SENT,
    SIGNED_IN,
    /** The device is signed in, but this profile does not sync through the cloud. */
    PROFILE_OFF,
}

/** What a recovery key opened: the profiles of the account to choose from. Not a data class: it holds keys. */
class RestoreOffer(
    val ledgers: List<SavedLedger>,
    val here: Set<String>,
    /** There are no profiles here: one ledger is taken into the open one. */
    val onlyOne: Boolean = false,
) {
    /** Those that are not on this computer. */
    val missing: List<SavedLedger> get() = ledgers.filter { it.ledger !in here }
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
    /** The code of another device is being asked for, though this one is in a group already. */
    val joinOpen: Boolean = false,
    /** Joining with entries of this ledger's own waits for "merge or replace". */
    val askJoinMode: Boolean = false,
    /** The recovery key opened several profiles, or one that is not for the open ledger. */
    val restoreOffer: RestoreOffer? = null,
    /** The account's recovery copy of the group key; null until known. */
    val recoveryKeyState: RecoveryKeyState? = null,
    /** A recovery key just made: shown once, until the user says it is saved. */
    val newRecoveryKey: String? = null,
    /** The ledger is encrypted: its recovery key serves the cloud too, a second one is not made. */
    val ledgerProtected: Boolean = false,
    /** The ledger of another profile is encrypted: its recovery key serves the cloud. */
    val otherProtected: Boolean = false,
    /** The recovery key of the account is being asked for, to open this profile too. */
    val askAccountKey: Boolean = false,
    /** The number of the open ledger is empty: it can be told apart from another one in the account. */
    val canSeparate: Boolean = false,
    /** Signing out stops other profiles too. */
    val othersInCloud: Boolean = false,
    /** The ledger of the group is coming down after a join. */
    val receiving: Boolean = false,
    /** The same, with how far it is: from a device that tells. */
    val loading: SyncLoading? = null,
    /** "Cancel" was pressed during [loading]. */
    val cancelling: Boolean = false,
    /** A device without a group is joining one: its form stays though it has the key already. */
    val entering: Boolean = false,
    /** True when the token could not be kept in secure storage: the next launch asks to sign in again. */
    val tokenNotStored: Boolean = false,
    /** "Sign in with Google" waits for the browser; the page, for opening it again. */
    val googleUrl: String? = null,
    val error: String? = null,
    val notice: String? = null,
) {
    /** The account has other devices and this one has no group key yet: it joins by their code. */
    val needsPairing: Boolean get() = stage == AccountStage.SIGNED_IN && status?.needsPairing == true

    /** The form for the code of another device. */
    val showsJoinForm: Boolean get() = needsPairing || entering

    /** The person has a recovery key already, that of the encrypted ledgers. */
    val hasLedgerKey: Boolean get() = ledgerProtected || otherProtected

    /** The account has a recovery key, but it does not open this profile. */
    val keyWithoutThisProfile: Boolean get() = recoveryKeyState == RecoveryKeyState.NONE && account?.hasKeyBackup == true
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
    private val protection: LedgerProtection? = null,
    /** Null where there are no profiles. */
    private val restorer: () -> ProfileRestorer? = { null },
) : CloudRecovery {
    private val mutableState = MutableStateFlow(AccountUiState(ledgerProtected = protection?.encrypted == true))
    val state: StateFlow<AccountUiState> = mutableState.asStateFlow()

    private var token: String? = null
    /** How to join once "merge or replace" is answered. */
    private var pendingJoin: (suspend (replace: Boolean) -> Unit)? = null
    /** A revoke voided the recovery key; the server drops its copy a moment later. */
    private var recoveryKeyVoid = false
    private var othersInCloud = false
    /** Polls since the copies in the cloud were looked at. */
    private var pollsSinceCopies = 0
    /** Whether the cloud has the recovery key of the ledger. */
    val keyMatch: StateFlow<RecoveryKeyMatch> =
        protection?.agreement?.match ?: MutableStateFlow(RecoveryKeyMatch.UNKNOWN).asStateFlow()
    private val tasks = SyncTasks(
        scope = scope,
        pollIntervalMillis = pollIntervalMillis,
        poll = ::refreshNow,
        onBusy = { busy ->
            mutableState.update { if (busy) it.copy(busy = true, error = null, notice = null) else it.copy(busy = false) }
        },
        onError = { code ->
            // Stopping the wait for the browser is the user's own doing, not a failure.
            val shown = if (code == SyncErrorCode.GOOGLE_CANCELLED) null else syncErrorText(code, cloud = true)
            mutableState.update { it.copy(error = shown, notice = null) }
            // Another device revoked this one while its ledger was closed.
            if (code == SyncErrorCode.SIGNED_OUT && signedIn) scope.launch { forgetSignIn(SIGNED_OUT_NOTICE) }
        },
    )
    private var resendJob: Job? = null
    private var starting: Job? = null

    /** The cloud waits for the end of a change of group, see [CloudSyncListener.onLeavingGroup]. */
    private var paused = false
    private val woken = Channel<Unit>(Channel.CONFLATED)

    init {
        val default = runCatching { store.defaultServer() }.getOrDefault("")
        val server = runCatching { store.server() }.getOrNull() ?: default
        val email = runCatching { store.email() }.getOrNull().orEmpty()
        mutableState.update { it.copy(defaultServer = default, server = server, email = email) }
        host.listen(
            object : CloudSyncListener {
                override suspend fun onLeavingGroup() {
                    if (state.value.stage != AccountStage.SIGNED_IN) return
                    paused = true
                    starting?.cancel()
                    // Written down: an app closed meanwhile must not send the ledger of the new group here.
                    withContext(storeDispatcher) { store.setParticipates(false) }
                    stopHere(null)
                }

                override suspend fun onGroupLeft(left: Boolean) {
                    val waiting = paused
                    paused = false
                    val stage = state.value.stage
                    if (left) {
                        // Turned on by hand meanwhile, it is off all the same.
                        if (waiting && signedIn || stage == AccountStage.SIGNED_IN) turnOffHere(null)
                    } else if (waiting && stage == AccountStage.PROFILE_OFF) {
                        withContext(storeDispatcher) { store.setParticipates(true) }
                        mutableState.update { it.copy(stage = AccountStage.SIGNED_IN) }
                        // The server may be away: whoever asked does not wait for it.
                        starting = tasks.launch { startCloudOnceReachable() }
                    }
                }

                override suspend fun onRevoked(deviceId: String) {
                    // The profile that uses the cloud does it with its next exchange.
                    if (state.value.stage != AccountStage.PROFILE_OFF) return
                    val access = access() ?: return
                    runCatching { engine.cloudSignOutDevice(access, deviceId) }.onFailure { _ ->
                        mutableState.update {
                            it.copy(error = "The device could not be signed out of the account. Open a profile that uses the cloud and revoke it there")
                        }
                    }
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
        starting = tasks.launch {
            val stored = withContext(storeDispatcher) { runCatching { store.loadDeviceToken() }.getOrNull() }
            if (stored.isNullOrBlank() || state.value.server.isBlank() || state.value.stage != AccountStage.SIGNED_OUT) {
                return@launch
            }
            token = stored
            if (!withContext(storeDispatcher) { store.participates() }) {
                mutableState.update { it.copy(stage = AccountStage.PROFILE_OFF) }
                return@launch
            }
            mutableState.update { it.copy(stage = AccountStage.SIGNED_IN) }
            host.ensureRunning()
            startCloudOnceReachable()
            // A new profile that is to sync through the cloud has no group yet.
            if (!host.keyMissing()) startGroup()
        }
    }

    /** The person wants this profile in the cloud: again, or for the first time. */
    fun turnOn() = launchSafely(busy = true) {
        if (state.value.stage != AccountStage.PROFILE_OFF) return@launchSafely
        host.ensureRunning()
        enter()
    }

    /** This profile stops syncing through the cloud; what the server has of it stays there. */
    fun turnOff() = launchSafely(busy = true) { turnOffHere("The cloud is off for this profile. Your data stays on this device") }

    /** Erases this profile from the cloud, for every device of the account. */
    fun eraseFromCloud() = launchSafely(busy = true) {
        engine.eraseCloudLedger()
        turnOffHere("The profile was erased from the cloud. Its data stays on your devices")
    }

    private suspend fun enter() {
        withContext(storeDispatcher) { store.setParticipates(true) }
        mutableState.update { it.copy(stage = AccountStage.SIGNED_IN) }
        startCloud(resume = true)
        startGroup()
    }

    /** The first device with this ledger starts its group; when another one has it already, that one shows a code. */
    private suspend fun startGroup() {
        if (host.hasGroupKey() || !host.isRunning()) return
        try {
            host.createGroupKey()
        } catch (joined: SyncException) {
            if (joined.code != SyncErrorCode.GROUP_EXISTS) throw joined
        }
        refreshNow()
    }

    /** The device stays signed in as long as another profile needs it. */
    private suspend fun turnOffHere(notice: String?) {
        val others = withContext(storeDispatcher) {
            store.setParticipates(false)
            store.othersParticipate()
        }
        if (!others) {
            access()?.let { runCatching { engine.cloudSignOut(it) } }
            forgetSignIn(notice ?: "Signed out. Your data stays on this device")
            return
        }
        stopHere(notice)
    }

    private suspend fun stopHere(notice: String?) {
        tasks.stopPolling()
        runCatching { engine.stopCloud() }
        runCatching { engine.cloudUnused() }
        recoveryKeyVoid = false
        agreement { seen(null) }
        mutableState.update { blank(it, notice).copy(stage = AccountStage.PROFILE_OFF) }
    }

    private fun access(): CloudAccess? = token?.let { CloudAccess(state.value.server, it) }

    /**
     * Lets [work] talk to the account in place of this profile: a device has one mailbox there.
     * Null when this device is not signed in.
     */
    suspend fun <T> lend(work: suspend (CloudAccess) -> T): T? {
        val access = access() ?: return null
        val running = state.value.stage == AccountStage.SIGNED_IN
        if (running) {
            tasks.stopPolling()
            runCatching { engine.stopCloud() }
        }
        try {
            return work(access)
        } finally {
            // The next poll starts cloud sync again.
            if (running) tasks.startPolling()
        }
    }

    /** Other profiles of the account can be made here. */
    val holdsProfiles: Boolean get() = restorer() != null

    /** This device is signed in to an account. */
    val signedIn: Boolean get() = state.value.stage == AccountStage.SIGNED_IN || state.value.stage == AccountStage.PROFILE_OFF

    /** The ledger is about to close: nothing goes on by itself. What the user began goes on. */
    fun hold() {
        tasks.hold()
        starting?.cancel()
        resendJob?.cancel()
        // Nobody will come back from the browser to this window.
        if (state.value.googleUrl != null) cancelGoogleSignIn()
    }

    /** The app is in front of the person again; the system may have paused it or changed its network. */
    suspend fun wake() {
        if (state.value.stage != AccountStage.SIGNED_IN) return
        woken.trySend(Unit)
        if (state.value.status?.running == true) runCatching { engine.wakeCloud() }
    }

    suspend fun stopService() {
        runCatching { engine.stopCloud() }
    }

    /** The ledger stays open after [hold]; [resume]: cloud sync had been started before. */
    fun release(resume: Boolean) {
        tasks.release()
        if (state.value.resendInSeconds > 0) startResendTimer(state.value.resendInSeconds)
        if (!resume) return
        // The next poll starts cloud sync again, once local-network sync runs.
        if (state.value.stage == AccountStage.SIGNED_IN) tasks.startPolling() else start()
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
        if (digits.length != SIGN_IN_CODE_LENGTH) throw SyncException(SyncErrorCode.SIGN_IN_CODE_WRONG)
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
        val known = runCatching { store.server() to store.email() }.getOrNull()
        // The copies of another account say nothing about this one.
        if (known != null && known != server to signIn.email) agreement { forget() }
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
        enter()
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

    /** Asks for the code of another device: this one may leave the group it is in for another. */
    fun openJoin() = mutableState.update { it.copy(joinOpen = true, error = null, notice = null) }

    fun closeJoin() = mutableState.update { it.copy(joinOpen = false, error = null) }

    /** Joins the group of the account's device that shows [code]. */
    fun join(code: String) = launchSafely(busy = true) {
        val normalized = code.filter { it.isLetterOrDigit() }.uppercase()
        if (normalized.isEmpty()) throw SyncException(SyncErrorCode.WRONG_CODE)
        if (asksMergeOrReplace()) {
            askJoinMode { replace -> join(normalized, replace) }
            return@launchSafely
        }
        join(normalized, replace = false)
    }

    private suspend fun join(code: String, replace: Boolean) = completeJoin(byRecovery = false) { engine.joinCloudGroup(code, replace) }

    /** "Cancel" while the ledger of the group is being loaded. */
    fun cancelLoad() {
        mutableState.update { it.copy(cancelling = true) }
        host.cancelLoad()
    }

    private fun askJoinMode(join: suspend (replace: Boolean) -> Unit) {
        pendingJoin = join
        mutableState.update { it.copy(askJoinMode = true, joinOpen = false) }
    }

    /**
     * Brings the profiles of the account to this computer with the recovery key, when no other device
     * is at hand to show a code. Their entries come from the other devices when they next go online.
     * With one, for the open ledger, there is nothing to choose.
     */
    fun restore(recoveryKey: String) = launchSafely(busy = true) {
        val access = access() ?: return@launchSafely
        val ledgers = engine.savedLedgers(access, checked(recoveryKey))
        val offer = RestoreOffer(ledgers, withContext(storeDispatcher) { alreadyHere(ledgers) }, onlyOne = !holdsProfiles)
        val only = offer.missing.singleOrNull()
        if (only != null && ledgers.size == 1 && forOpenLedger(offer.missing) != null) {
            takeIntoOpen(only)
        } else {
            mutableState.update { it.copy(restoreOffer = offer) }
        }
    }

    private suspend fun alreadyHere(ledgers: List<SavedLedger>): Set<String> {
        val open = host.openLedger().takeIf { !state.value.needsPairing }
        val here = host.otherLedgers() + listOfNotNull(open)
        return ledgers.filter { saved ->
            here.any {
                // Two ledgers from before profiles have no number to tell them apart by.
                val sameNumber = it.groupKey != null && it.ledger == saved.ledger
                it.groupKey == saved.groupKey || (sameNumber && (saved.ledger.isNotEmpty() || it.inCloud))
            }
        }.map { it.ledger }.toSet()
    }

    /** Which of [chosen] the open ledger takes: it waits for its group, and then for the ledger with its number first. */
    private suspend fun forOpenLedger(chosen: List<SavedLedger>): SavedLedger? {
        if (!state.value.needsPairing) return null
        if (!holdsProfiles) return chosen.singleOrNull()
        val own = host.openLedger()?.ledger
        return chosen.find { it.ledger == own } ?: chosen.firstOrNull().takeIf { !host.hasGroupKey() && !host.ledgerHasEntries() }
    }

    /** [unnamed]: what a profile without a name of its own is called here. */
    fun confirmRestore(chosen: List<SavedLedger>, unnamed: String) = launchSafely(busy = true) {
        val mine = forOpenLedger(chosen)
        val others = (chosen - setOfNotNull(mine)).map {
            if (it.name.isNotBlank()) it else SavedLedger(it.ledger, it.groupKey, it.baseCurrency, unnamed)
        }
        val failed = if (others.isEmpty()) emptyList() else {
            val maker = restorer() ?: throw SyncException(SyncErrorCode.OTHER)
            maker.restoreProfiles(others)
        }
        mutableState.update {
            it.copy(
                restoreOffer = null,
                notice = "The profiles are here. Their entries arrive when another device of the account goes online"
                    .takeIf { others.size > failed.size },
                error = failed.takeIf { names -> names.isNotEmpty() }?.let { names -> "Some profiles could not be made: ${names.joinToString()}" },
            )
        }
        if (mine != null) takeIntoOpen(mine)
    }

    fun cancelRestore() = mutableState.update { it.copy(restoreOffer = null, error = null) }

    private suspend fun takeIntoOpen(saved: SavedLedger) {
        val join: suspend (Boolean) -> Unit = { replace ->
            completeJoin(byRecovery = true) { engine.restoreCloudGroup(saved, replace) }
            if (saved.name.isNotBlank()) runCatching { restorer()?.nameOpenProfile(saved.name) }
        }
        if (asksMergeOrReplace()) askJoinMode(join) else join(false)
    }

    private fun checked(recoveryKey: String): String {
        val normalized = RecoveryKeyText.input(recoveryKey, recoveryKey.length)
        if (normalized.length != RecoveryKeyText.LENGTH) throw SyncException(SyncErrorCode.RECOVERY_INVALID)
        return normalized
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
        val join = pendingJoin ?: return
        cancelJoin()
        launchSafely(busy = true) { join(replace) }
    }

    fun cancelJoin() {
        pendingJoin = null
        mutableState.update { it.copy(askJoinMode = false) }
    }

    private suspend fun completeJoin(byRecovery: Boolean, enter: suspend () -> SyncJoinResult) {
        // The background pull may take the ledger first, even before the join returns, so a manual
        // exchange then receives nothing: what the status counts since now arrived too.
        val before = runCatching { engine.cloudStatus()?.received }.getOrNull() ?: 0L
        host.tellOtherLedgers()
        mutableState.update { it.copy(entering = it.needsPairing, cancelling = false) }
        val result = try {
            host.entering({ loading -> mutableState.update { it.copy(loading = loading) } }, enter)
        } finally {
            mutableState.update { it.copy(loading = null, cancelling = false, entering = false) }
        }
        if (result == null) {
            mutableState.update { it.copy(joinOpen = false, notice = LOAD_CANCELLED_NOTICE) }
            return refreshNow()
        }
        host.adoptGroupKey(result.groupKey)
        val backup = result.backupPath
        // What was known of the recovery copy was about the group this device came from.
        recoveryKeyVoid = false
        mutableState.update {
            it.copy(
                receiving = !result.unfinished && result.received == 0L,
                joinOpen = false,
                recoveryKeyState = null,
                notice = when {
                    byRecovery -> recoveredNotice(backup)
                    result.unfinished -> unfinishedNotice(result.peerName, backup)
                    else -> joinedNotice(result.peerName, backup)
                },
            )
        }
        if (!state.value.receiving) return refreshNow()
        // An earlier build on the other device: it sends its ledger right after the answer: take it now, so the first-launch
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

    /**
     * Makes a new recovery key for every profile, in place of an earlier one; it is shown once. Not
     * when a ledger is encrypted: a person has one recovery key, and [RecoveryKeyAgreement] asks for it.
     */
    fun createRecoveryKey() = launchSafely(busy = true) {
        if (withContext(storeDispatcher) { protection?.hasRecoveryKey() == true }) {
            mutableState.update { it.copy(otherProtected = !it.ledgerProtected) }
            return@launchSafely
        }
        val key = engine.newRecoveryKey()
        save(key)
        mutableState.update { it.copy(askAccountKey = false, newRecoveryKey = key) }
        refreshNow()
    }

    /** The account's key is to open this profile too. */
    fun askAccountKey() = mutableState.update { it.copy(askAccountKey = true, error = null, notice = null) }

    fun cancelAccountKey() = mutableState.update { it.copy(askAccountKey = false, error = null) }

    fun useAccountKey(recoveryKey: String) = launchSafely(busy = true) {
        val access = access() ?: return@launchSafely
        val key = checked(recoveryKey)
        engine.savedLedgers(access, key)
        save(key)
        mutableState.update { it.copy(askAccountKey = false, notice = "The recovery key opens this profile too") }
        refreshNow()
    }

    override suspend fun copies(): CloudCopies? {
        val access = access()
        if (access == null || state.value.needsPairing) return null
        return CloudCopies(engine.recoveryKeyIds(access), cloudLedgers().map { it.ledger }.toSet(), openInCloud()?.ledger)
    }

    override suspend fun openedBy(recoveryKey: String): OpenedCopies {
        val access = access() ?: throw SyncException(SyncErrorCode.CLOUD_STOPPED)
        val opened = try {
            engine.savedLedgers(access, recoveryKey)
        } catch (refused: SyncException) {
            if (refused.code !in NOTHING_OPENS) throw refused
            emptyList()
        }
        val groups = cloudLedgers().associate { it.ledger to it.groupKey }
        val current = opened.filter { groups[it.ledger] == null || groups[it.ledger] == it.groupKey }
        return OpenedCopies(opened.map { it.ledger }.toSet(), current.map { it.ledger }.toSet())
    }

    override fun tell(notice: String) = mutableState.update { it.copy(notice = notice, error = null) }

    override suspend fun save(recoveryKey: String) {
        val access = access() ?: throw SyncException(SyncErrorCode.CLOUD_STOPPED)
        val left = engine.saveRecoveryKey(access, recoveryKey, cloudLedgers())
        recoveryKeyVoid = false
        mutableState.update {
            it.copy(
                recoveryKeyState = if (openInCloud() != null) RecoveryKeyState.SAVED else it.recoveryKeyState,
                notice = if (left > 0) RecoveryKeyAgreement.OTHER_COPIES else it.notice,
            )
        }
    }

    private fun openInCloud(): ProfileGroup? =
        host.openLedger()?.takeIf { state.value.stage == AccountStage.SIGNED_IN && !state.value.needsPairing }

    /** One key opens every profile: those that are closed have their copies too. */
    private suspend fun cloudLedgers(): List<SavedLedger> =
        (listOfNotNull(openInCloud()) + host.otherLedgers()).filter { it.inCloud }.mapNotNull { it.saved() }

    /** Does the cloud still have the recovery key of the ledger? Another device may have made a new one. */
    private suspend fun compareKeys(hasCopies: Boolean, due: Boolean) {
        val agreement = protection?.agreement ?: return
        val doubt = withContext(storeDispatcher) { agreement.inDoubt }
        if (!hasCopies) {
            if (doubt || agreement.match.value != RecoveryKeyMatch.UNKNOWN) {
                agreement { seen(CloudCopies(emptyMap(), emptySet(), openInCloud()?.ledger)) }
            }
            return
        }
        if (!due && !doubt) return
        val copies = runCatching { copies() }.getOrNull() ?: return
        agreement { seen(copies) }
    }

    private suspend fun agreement(action: RecoveryKeyAgreement.() -> Unit) {
        withContext(storeDispatcher) { protection?.agreement?.action() }
    }

    /** The user saved the key shown once: it is not shown again. */
    fun dismissRecoveryKey() = mutableState.update { it.copy(newRecoveryKey = null) }

    /** After "Save to file": where it went, or null when the user cancelled or saving failed. */
    fun recoveryKeySaved(path: String?, error: String? = null) = mutableState.update {
        when {
            error != null -> it.copy(error = error, notice = null)
            path != null -> it.copy(notice = "The recovery key was saved to $path", error = null)
            else -> it
        }
    }

    fun deleteRecoveryKey() = launchSafely(busy = true) {
        engine.deleteRecoveryKey(access() ?: return@launchSafely)
        recoveryKeyVoid = false
        agreement { forget() }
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

    /** The account has another ledger from before profiles: this one gets a number and a place of its own there. */
    fun separateLedger() = launchSafely(busy = true) {
        host.startNewGroup()
        refreshNow()
        mutableState.update { it.copy(notice = "This ledger now syncs on its own, apart from the other one in your account") }
    }

    /** Signs this device out of the cloud with every profile. The ledgers stay, and so does sync over the local network. */
    fun signOut() = launchSafely(busy = true) {
        access()?.let { runCatching { engine.cloudSignOut(it) } }
        forgetSignIn("Signed out. Your data stays on this device")
    }

    /** Deletes the account and everything the server keeps for it; every device is signed out. */
    fun deleteAccount() = launchSafely(busy = true) {
        engine.deleteCloudAccount(access() ?: return@launchSafely)
        agreement { forget() }
        forgetSignIn("The account was deleted. Your data stays on this device")
    }

    fun clearFeedback() = mutableState.update { it.copy(error = null, notice = null) }

    /** Polls the status (and restarts cloud sync after local-network sync was turned off and on). */
    suspend fun refreshNow() {
        if (state.value.stage != AccountStage.SIGNED_IN) return
        var status = engine.cloudStatus()
        val access = access()
        val refused = status?.signedOut == true || status?.erased == true
        if ((status == null || !status.running) && !refused && access != null && host.isRunning()) {
            status = engine.startCloud(access)
        }
        if (status?.erased == true) {
            turnOffHere("This profile was erased from the cloud on another device. Its data stays here")
            return
        }
        if (status?.signedOut == true) {
            forgetSignIn(SIGNED_OUT_NOTICE)
            return
        }
        val latest = status
        val account = if (latest?.running == true && access != null) {
            runCatching { engine.cloudAccount(access) }.getOrNull()
        } else {
            null
        }
        val pairingOpen = latest?.pairingOpen == true
        // The copy's state costs a request: asked once the account has any, again only when that changes.
        val known = state.value.recoveryKeyState
        val hadKeyBackup = state.value.account?.hasKeyBackup == true
        // Another device may have replaced the copy, so now and then it is asked again.
        val due = known == null || !hadKeyBackup || ++pollsSinceCopies >= COPIES_POLLS
        if (due) pollsSinceCopies = 0
        val recovery = when {
            account == null -> known
            recoveryKeyVoid -> RecoveryKeyState.STALE
            !account.hasKeyBackup -> RecoveryKeyState.NONE
            due -> runCatching { engine.recoveryKeyState() }.getOrNull() ?: known
            else -> known
        }
        if (account != null) compareKeys(account.hasKeyBackup, due)
        val otherProtected = !state.value.ledgerProtected &&
            withContext(storeDispatcher) { protection?.hasRecoveryKey() == true }
        mutableState.update { current ->
            current.copy(
                otherProtected = otherProtected,
                status = latest,
                recoveryKeyState = recovery,
                account = account ?: current.account,
                pairing = if (pairingOpen) current.pairing else null,
                pairingSecondsLeft = if (pairingOpen) latest.pairingExpiresInSeconds else 0,
                canSeparate = host.openLedger()?.ledger?.isEmpty() == true,
                othersInCloud = othersInCloud,
            )
        }
    }

    /** The app may start without a network: the cloud then starts when there is one. */
    private suspend fun startCloudOnceReachable() {
        while (true) {
            try {
                startCloud()
                mutableState.update { if (it.error == SERVER_AWAY) it.copy(error = null) else it }
                return
            } catch (away: SyncException) {
                if (away.code != SyncErrorCode.SERVER_UNREACHABLE) throw away
                mutableState.update { it.copy(error = SERVER_AWAY) }
                withTimeoutOrNull(START_RETRY_MILLIS) { woken.receive() }
            }
        }
    }

    private suspend fun startCloud(resume: Boolean = false) {
        val access = access() ?: return
        if (!host.isRunning()) return
        othersInCloud = withContext(storeDispatcher) { runCatching { store.othersParticipate() }.getOrDefault(false) }
        val status = engine.startCloud(access, resume)
        mutableState.update { it.copy(status = status) }
        refreshNow()
        tasks.startPolling()
    }

    private suspend fun forgetSignIn(notice: String) {
        tasks.stopPolling()
        runCatching { engine.stopCloud() }
        token = null
        recoveryKeyVoid = false
        agreement { seen(null) }
        withContext(storeDispatcher) { runCatching { store.clearDeviceToken() } }
        mutableState.update { blank(it, notice) }
    }

    private fun blank(from: AccountUiState, notice: String?) = AccountUiState(
        defaultServer = from.defaultServer,
        server = from.server,
        email = from.email,
        ledgerProtected = from.ledgerProtected,
        otherProtected = from.otherProtected,
        notice = notice,
    )

    private fun validatedServer(): String {
        val current = state.value
        val server = current.server.trim().ifEmpty { current.defaultServer }
        if (server.isEmpty()) throw SyncException(SyncErrorCode.SERVER_ADDRESS)
        return server
    }

    private fun validated(): Pair<String, String> {
        val server = validatedServer()
        val email = state.value.email.trim()
        if (email.isEmpty()) throw SyncException(SyncErrorCode.EMAIL_REQUIRED)
        if (email.length > MAX_EMAIL_LENGTH || !EMAIL_PATTERN.matches(email)) throw SyncException(SyncErrorCode.EMAIL_INVALID)
        return server to email
    }

    private fun startResendTimer(seconds: Long = RESEND_SECONDS) {
        resendJob?.cancel()
        resendJob = scope.launch {
            var left = seconds
            while (isActive && left > 0) {
                mutableState.update { it.copy(resendInSeconds = left) }
                delay(1_000)
                left--
            }
            mutableState.update { it.copy(resendInSeconds = 0) }
        }
    }

    private fun launchSafely(busy: Boolean = false, block: suspend () -> Unit) {
        tasks.launch(busy, block)
    }

    private companion object {
        val SERVER_AWAY = syncErrorText(SyncErrorCode.SERVER_UNREACHABLE, cloud = true)
        const val SIGN_IN_CODE_LENGTH = 6
        const val SIGNED_OUT_NOTICE = "This device was signed out of the cloud. Sign in again to sync through it"
        const val RESEND_SECONDS = 60L
        const val START_RETRY_MILLIS = 30_000L
        const val RECEIVE_ATTEMPTS = 15
        val NOTHING_OPENS = setOf(SyncErrorCode.RECOVERY_WRONG, SyncErrorCode.RECOVERY_MISSING, SyncErrorCode.RECOVERY_INVALID)
        /** Five minutes between two looks at the copies in the cloud. */
        const val COPIES_POLLS = 150
        /** The server's rule: one "@", and a domain with a dot that neither starts nor ends it. */
        val EMAIL_PATTERN = Regex("[^@\\s]+@[^@\\s.][^@\\s]*\\.[^@\\s]*[^@\\s.]")
        const val MAX_EMAIL_LENGTH = 254
    }
}
