package app.ledgera.profiles

import app.ledgera.bridge.EngineAdapter
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.ProtectionChange
import app.ledgera.lock.ProtectionOutcome
import app.ledgera.model.ProfileGroup
import app.ledgera.shell.LedgerActivity
import app.ledgera.shell.OpenLedger
import app.ledgera.ui.SaveTarget
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What became of an attempt to open a ledger file. */
sealed interface LedgerOpening {
    data object Failed : LedgerOpening

    /** A newer version of the app wrote the ledger; opening it here could damage it. */
    data object TooNew : LedgerOpening
    class Locked(val door: LedgerDoor.Locked) : LedgerOpening
    class Ready(
        val engine: EngineAdapter,
        val setupPending: Boolean,
        /** Null where the ledger cannot be encrypted (tests). */
        val protection: LedgerProtection?,
    ) : LedgerOpening
}

/** How the host reaches the ledgers. */
interface LedgerOpener {
    /** Off the UI thread. [unlocked]: the locked screen has let the ledger through already. */
    suspend fun open(profile: LedgerProfile, unlocked: Boolean): LedgerOpening

    /** The models of an open ledger. [change]: how the change of its protection that closed it ended. */
    fun load(profile: LedgerProfile, ready: LedgerOpening.Ready, change: ProtectionOutcome?): OpenLedger

    fun isEncrypted(profile: LedgerProfile): Boolean

    /** The sync groups of all profiles. Reads secure storage. */
    fun groups(): List<ProfileGroup> = emptyList()

    /** Before a new profile is opened for the first time. Throws when its key cannot be kept. */
    fun prepare(profile: LedgerProfile, start: ProfileStart) = Unit

    /**
     * Writes a backup of a profile that is not open to [path] and reads it back. Throws
     * [ProfileCopyException] when the person can do something about it.
     */
    suspend fun saveCopy(profile: LedgerProfile, path: String, password: String?)

    /**
     * Before the profile is deleted: what this returns forgets its keys and settings on this device
     * afterwards; false when some of them stayed.
     */
    fun forgetDeleted(profile: LedgerProfile): () -> Boolean

    /** True when this was the first start after an update: quit, the previous version comes back. */
    fun reportFailedStart(): Boolean
}

/** [message] is a catalog text. */
class ProfileCopyException(message: String) : Exception(message)

/** What the window shows. */
sealed interface LedgerView {
    data object Opening : LedgerView
    data class Failed(val tooNew: Boolean) : LedgerView
    class Locked(val door: LedgerDoor.Locked) : LedgerView

    /** [notice]: a catalog text to show once. */
    class Open(val ledger: OpenLedger, val protection: LedgerProtection?, val notice: String?) : LedgerView
}

data class LedgerHostState(
    /** The one in the window; while another opens, still the one before. */
    val current: LedgerProfile,
    /** With those in the archive. */
    val profiles: List<LedgerProfile> = listOf(current),
    val view: LedgerView = LedgerView.Opening,
) {
    /** With one profile the window says nothing about profiles. */
    val several: Boolean get() = profiles.size > 1
    /** To work in: without the archive. */
    val active: List<LedgerProfile> get() = profiles.filter { !it.isArchived }
    val archived: List<LedgerProfile> get() = profiles.filter { it.isArchived }
    val others: List<LedgerProfile> get() = active.filter { it.id != current.id }

    /** Not the open one, whose file is in use, and not the first one, which belongs to the installation. */
    fun canDelete(profile: LedgerProfile): Boolean = !profile.isFirst && profile.id != current.id && canLeave(profile)

    /** One profile always stays to work in. */
    fun canLeave(profile: LedgerProfile): Boolean = active.any { it.id != profile.id }
}

/**
 * Keeps one ledger open and puts another in its place without a restart (ADR 0014). It outlives
 * the ledger, so nothing that belongs to one profile is left when the next one opens. All calls
 * come from one thread; while [busy], new ones are ignored.
 */
class LedgerHost(
    private val opener: LedgerOpener,
    /** Null for a ledger outside the list (`--db-path`): there are no profiles then. */
    private val list: ProfileEngine?,
    /** Opened when there is no list, or it cannot be read. */
    first: LedgerProfile,
    private val scope: CoroutineScope,
    private val dispatcher: CoroutineDispatcher,
    private val windowHidden: Flow<Boolean>,
    /** The app has to end now. */
    private val quit: () -> Unit,
) {
    private val mutableState = MutableStateFlow(LedgerHostState(first))
    val state: StateFlow<LedgerHostState> = mutableState.asStateFlow()

    private val mutableBusy = MutableStateFlow(false)

    /** A ledger is being closed, opened or rewritten: the app does not exit in the middle. */
    val busy: StateFlow<Boolean> = mutableBusy.asStateFlow()

    val open: LedgerView.Open? get() = state.value.view as? LedgerView.Open

    suspend fun idle() {
        busy.first { !it }
    }

    /** Opens the profile that was open last. When it does not open, no other one does by itself. */
    fun start() = work {
        val known = withContext(dispatcher) {
            list?.let {
                runCatching { it.clearDrafts() }
                runCatching { it.list() }.getOrNull()
            }
        }
        if (known != null && known.profiles.isNotEmpty()) {
            mutableState.update { state ->
                val active = known.profiles.filter { !it.isArchived }
                val last = active.find { it.id == known.last } ?: active.firstOrNull() ?: known.profiles.first()
                state.copy(current = last, profiles = known.profiles)
            }
        }
        open(state.value.current)
    }

    /** The locked screen has unlocked the ledger. */
    fun unlocked(notice: String?) = work {
        mutableState.update { it.copy(view = LedgerView.Opening) }
        open(state.value.current, unlocked = true, notice = notice)
    }

    /** Closes the ledger, changes its protection and opens it again. */
    fun changeProtection(change: ProtectionChange) = work {
        val open = open ?: return@work
        val protection = open.protection ?: return@work
        if (!runCatching { open.ledger.closeWhenDone(LedgerActivity.ChangingProtection) }.getOrDefault(true)) {
            open.ledger.protection?.notChanged()
            return@work
        }
        val outcome = withContext(dispatcher) { protection.apply(change) }
        mutableState.update { it.copy(view = LedgerView.Opening) }
        open(state.value.current, change = outcome)
    }

    /**
     * Opens another profile. When it cannot be opened, the one before comes back: its file was
     * closed in order, and an update is not blamed for a profile that fails later than the start.
     */
    fun switchTo(id: String) = work {
        val next = state.value.profiles.find { it.id == id && it.id != state.value.current.id } ?: return@work
        val previous = state.value.current
        close(LedgerActivity.Switching)
        mutableState.update { it.copy(view = LedgerView.Opening) }
        val opening = attempt(next, unlocked = false)
        if (opening is LedgerOpening.Ready || opening is LedgerOpening.Locked) {
            show(next, opening)
        } else {
            val notice = if (opening is LedgerOpening.TooNew) {
                "The profile was written by a newer version of Ledgera. The previous one is open again"
            } else {
                "The profile could not be opened. The previous one is open again"
            }
            show(previous, attempt(previous, unlocked = false), notice)
        }
    }

    /** Closes the open profile and opens it again as the list has it now: for viewing only, or to work in. */
    fun reopen() = work {
        val id = state.value.current.id
        close(LedgerActivity.Switching)
        mutableState.update { it.copy(view = LedgerView.Opening) }
        reload()
        open(state.value.profiles.find { it.id == id } ?: state.value.current)
    }

    /**
     * Deletes a profile that is not open, once its copy is where [copy] says. Returns false when some of
     * its keys or settings stayed on this device. Throws when the profile is still there.
     */
    suspend fun delete(profile: LedgerProfile, copy: SaveTarget, password: String?): Boolean {
        check(!mutableBusy.value && profile.id != state.value.current.id)
        mutableBusy.value = true
        try {
            return withContext(dispatcher) {
                copy.write { path -> opener.saveCopy(profile, path, password) }
                val forget = opener.forgetDeleted(profile)
                checkNotNull(list).delete(profile.id)
                forget()
            }.also { reload() }
        } finally {
            mutableBusy.value = false
        }
    }

    suspend fun isEncrypted(profile: LedgerProfile): Boolean =
        withContext(dispatcher) { runCatching { opener.isEncrypted(profile) }.getOrDefault(false) }

    fun groups(): List<ProfileGroup> = opener.groups()

    fun prepare(profile: LedgerProfile, start: ProfileStart) = opener.prepare(profile, start)

    /** Reads the list again after it was changed. */
    suspend fun reload() {
        val known = withContext(dispatcher) { runCatching { list?.list() }.getOrNull() } ?: return
        mutableState.update { state ->
            state.copy(
                profiles = known.profiles,
                current = known.profiles.find { it.id == state.current.id } ?: state.current,
            )
        }
    }

    private suspend fun close(activity: LedgerActivity) {
        val ledger = open?.ledger ?: return
        runCatching { ledger.close(activity) }
    }

    private suspend fun open(
        profile: LedgerProfile,
        unlocked: Boolean = false,
        notice: String? = null,
        change: ProtectionOutcome? = null,
    ) {
        val opening = attempt(profile, unlocked)
        val failed = opening is LedgerOpening.Failed || opening is LedgerOpening.TooNew
        if (failed && withContext(dispatcher) { runCatching(opener::reportFailedStart).getOrDefault(false) }) {
            quit()
            return
        }
        show(profile, opening, notice, change)
    }

    private suspend fun attempt(profile: LedgerProfile, unlocked: Boolean): LedgerOpening =
        withContext(dispatcher) { runCatching { opener.open(profile, unlocked) }.getOrDefault(LedgerOpening.Failed) }

    private suspend fun show(
        profile: LedgerProfile,
        opening: LedgerOpening,
        notice: String? = null,
        change: ProtectionOutcome? = null,
    ) {
        val view = when (opening) {
            LedgerOpening.Failed -> LedgerView.Failed(tooNew = false)
            LedgerOpening.TooNew -> LedgerView.Failed(tooNew = true)
            is LedgerOpening.Locked -> LedgerView.Locked(opening.door)
            is LedgerOpening.Ready -> {
                val ledger = opener.load(profile, opening, change)
                ledger.start(windowHidden)
                LedgerView.Open(ledger, opening.protection, notice ?: change?.message)
            }
        }
        mutableState.update { it.copy(current = profile, view = view) }
        // The next start opens another one then; not worth failing for. From the archive nothing opens by itself.
        if (view is LedgerView.Open && !profile.isArchived) withContext(dispatcher) { runCatching { list?.opened(profile.id) } }
    }

    private fun work(action: suspend () -> Unit) {
        if (mutableBusy.value) return
        mutableBusy.value = true
        scope.launch {
            try {
                action()
            } finally {
                mutableBusy.value = false
            }
        }
    }
}
