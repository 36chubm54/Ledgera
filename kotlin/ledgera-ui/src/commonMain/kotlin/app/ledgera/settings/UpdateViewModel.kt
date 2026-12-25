package app.ledgera.settings

import app.ledgera.bridge.UpdaterEngine
import app.ledgera.model.AppBuild
import app.ledgera.model.UpdateMessages
import app.ledgera.model.UpdateOffer
import app.ledgera.model.UpdateOutcome
import app.ledgera.model.UpdatePhase
import app.ledgera.model.UpdateResult
import app.ledgera.model.UpdateStatus
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class UpdateUiState(
    val app: AppBuild,
    /** False for a copy started without an installer and for a build without a signing key. */
    val supported: Boolean,
    val status: UpdateStatus = UpdateStatus(),
    /** The last check or download the user asked for failed; a catalog key. */
    val error: String? = null,
    /** How the last installation ended, until dismissed. */
    val result: UpdateResult? = null,
    /** The daily dialog about an important update is due. */
    val reminder: Boolean = false,
    /** The user chose to restart; the window may still ask about unsaved input. */
    val installRequested: Boolean = false,
    /** The ledger is being copied and the installer prepared. */
    val installing: Boolean = false,
) {
    /** Worth the label under the logo: a new version the user has not skipped. */
    val visibleOffer: UpdateOffer? get() = status.offer?.takeIf { !it.skipped }

    val labelVisible: Boolean
        get() = visibleOffer != null && (status.phase == UpdatePhase.Ready || !status.automatic || visibleOffer?.installable == false)
}

/**
 * Checks once a day, downloads in the background and installs when the user says so.
 * Lives as long as the app, also while no ledger is open.
 */
class UpdateViewModel(
    /** Null when this copy cannot update itself. */
    private val engine: UpdaterEngine?,
    app: AppBuild,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    /** How often to look whether the daily check is due; null looks only once (tests). */
    private val pollIntervalMillis: Long? = 60 * 60 * 1_000L,
    private val progressIntervalMillis: Long = 500,
) {
    private val mutableState = MutableStateFlow(UpdateUiState(app = app, supported = engine != null))
    val state: StateFlow<UpdateUiState> = mutableState.asStateFlow()

    private var started: Job? = null

    /**
     * Called when the ledger is open and the first screen is there: the running version is
     * confirmed, which ends a pending installation, and the background checks begin.
     */
    fun start() {
        val engine = engine ?: return
        if (started != null) return
        started = scope.launch {
            val result = quietly { engine.confirmStarted() }
            refresh()
            mutableState.update { it.copy(result = result) }
            while (true) {
                automaticRound(engine)
                delay(pollIntervalMillis ?: break)
            }
        }
    }

    /** Background work is silent: a missing connection is no news, the next round tries again. */
    private suspend fun automaticRound(engine: UpdaterEngine) {
        if (quietly { engine.checkDue() } == true) quietly { engine.check() }
        refresh()
        val status = state.value.status
        val offer = state.value.visibleOffer
        if (status.automatic && status.phase == UpdatePhase.Available && offer?.installable == true) {
            quietly { downloadWithProgress(engine) }
            refresh()
        }
        if (quietly { engine.takeReminder() } == true) mutableState.update { it.copy(reminder = true) }
    }

    fun checkNow() = onRequest { engine ->
        mutableState.update { it.copy(status = it.status.copy(phase = UpdatePhase.Checking)) }
        engine.check()
        refresh()
        val current = state.value
        if (current.status.automatic && current.status.phase == UpdatePhase.Available && current.visibleOffer?.installable == true) {
            downloadWithProgress(engine)
        }
    }

    fun download() = onRequest(::downloadWithProgress)

    fun cancelDownload() = onRequest { it.cancelDownload() }

    fun setSkipped(skipped: Boolean) {
        val build = state.value.status.offer?.build ?: return
        onRequest { engine ->
            if (skipped) engine.cancelDownload()
            engine.setSkipped(build, skipped)
        }
    }

    fun setAutomatic(automatic: Boolean) = onRequest { engine ->
        engine.setAutomatic(automatic)
        refresh()
        if (automatic) automaticRound(engine) else engine.cancelDownload()
    }

    fun dismissReminder() = mutableState.update { it.copy(reminder = false) }

    fun dismissResult() = mutableState.update { it.copy(result = null) }

    /** Whether to tell about the new version with a notification; true once per version. */
    suspend fun takeAnnouncement(): Boolean =
        state.value.labelVisible && engine?.let { quietly { it.takeAnnouncement() } } == true

    /** "Restart and update". [requestExit] closes the app, asking first if input would be lost. */
    fun requestInstall(requestExit: () -> Unit) {
        if (state.value.status.phase != UpdatePhase.Ready) return
        mutableState.update { it.copy(installRequested = true, reminder = false, error = null) }
        requestExit()
    }

    /** The user went back to the unsaved form instead of closing. */
    fun installDeclined() = mutableState.update { it.copy(installRequested = false) }

    /** Something begun in the ledger did not end in time, so the installation did not begin. */
    fun stillWriting() = mutableState.update {
        it.copy(installRequested = false, error = "The update did not begin: something was still being saved. Try again in a moment")
    }

    /** Called while the app closes. False: the installation could not begin and the app stays open. */
    suspend fun handOver(messages: UpdateMessages): Boolean {
        val engine = engine ?: return true
        mutableState.update { it.copy(installing = true) }
        val failure = runCatching { engine.install(messages) }.exceptionOrNull() ?: return true
        if (failure is CancellationException) throw failure
        refresh()
        mutableState.update {
            it.copy(installing = false, installRequested = false, error = friendlyUpdateError(failure.message.orEmpty()))
        }
        return false
    }

    private suspend fun downloadWithProgress(engine: UpdaterEngine) {
        val progress = scope.launch {
            while (true) {
                refresh()
                delay(progressIntervalMillis)
            }
        }
        try {
            engine.download()
        } finally {
            progress.cancel()
        }
    }

    private suspend fun refresh() {
        val status = engine?.let { quietly { it.status() } } ?: return
        mutableState.update { it.copy(status = status) }
    }

    private fun onRequest(action: suspend (UpdaterEngine) -> Unit) {
        val engine = engine ?: return
        mutableState.update { it.copy(error = null) }
        scope.launch {
            val failure = runCatching { action(engine) }.exceptionOrNull()
            if (failure is CancellationException) throw failure
            refresh()
            val message = failure?.let { friendlyUpdateError(it.message.orEmpty()) }
            if (message != null) mutableState.update { it.copy(error = message) }
        }
    }

    private suspend fun <T> quietly(action: suspend () -> T): T? =
        runCatching { action() }.onFailure { if (it is CancellationException) throw it }.getOrNull()
}

/** The engine's error code in words; null when there is nothing to tell (the user stopped it). */
internal fun friendlyUpdateError(message: String): String? =
    when (message.substringAfter("[update:", "").substringBefore(']')) {
        "cancelled" -> null
        "network" -> "The update server cannot be reached. Check the connection and try again."
        "untrusted" -> "The update information did not pass the signature check, so nothing was downloaded."
        "corrupt" -> "The downloaded file did not pass the check and was removed. Download it again."
        "disk_space" -> "Not enough free disk space for the update."
        "state" -> "An update operation is already running."
        "unsupported" -> "This version cannot be updated from the app. Download the installer from the release page."
        "data_in_program_folder" ->
            "Your ledger is inside the program folder, which the installer clears. Move the ledger to another folder first."
        else -> "The update could not be prepared. Nothing was changed."
    }

/** What to say after a restart; the version goes into the catalog template. */
internal fun updateResultText(result: UpdateResult): String = when (result.outcome) {
    UpdateOutcome.Updated -> "Ledgera was updated to ${result.version}"
    UpdateOutcome.RolledBack ->
        "Version ${result.version} did not work on this computer, so the previous one was brought back. Your data is as it was before the update."
    UpdateOutcome.NotInstalled -> when (result.reason) {
        "installer_cancelled" -> "The update was cancelled. Nothing was changed."
        "app_still_running" -> "The update did not start because Ledgera was still running. Try again."
        else -> "The update to ${result.version} was not installed. Nothing was changed."
    }
}

/** Texts of a release in the app's language, English when there is no translation. */
internal fun <T> Map<String, T>.inLanguage(code: String): T? = this[code] ?: this["en"]

internal fun updateMegabytes(bytes: Long): Long = (bytes + 999_999) / 1_000_000

/** `last check` as a catalog key. */
internal fun lastCheckText(lastCheckSeconds: Long?, nowSeconds: Long): String {
    if (lastCheckSeconds == null) return "Updates have not been checked yet"
    val hours = (nowSeconds - lastCheckSeconds).coerceAtLeast(0) / 3_600
    return when {
        hours < 1 -> "Checked just now"
        hours < 48 -> "Checked $hours h ago"
        else -> "Checked ${hours / 24} days ago"
    }
}
