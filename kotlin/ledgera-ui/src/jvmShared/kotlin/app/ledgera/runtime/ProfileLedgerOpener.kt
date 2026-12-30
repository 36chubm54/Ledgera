package app.ledgera.runtime

import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerGate
import app.ledgera.lock.LedgerKeyStore
import app.ledgera.lock.LedgerMarks
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.ProtectionOutcome
import app.ledgera.model.ProfileGroup
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.profiles.LedgerOpener
import app.ledgera.profiles.LedgerOpening
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.ProfileCopyException
import app.ledgera.profiles.ProfileStart
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.ProfileRestorer
import app.ledgera.settings.discardGroupKey
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.OpenLedger
import app.ledgera.validation.currentEpochSeconds
import java.io.File
import kotlinx.coroutines.Dispatchers

/** The way to a ledger file through its lock, and what this device keeps for each profile. */
internal abstract class ProfileLedgerOpener<S : KeptForProfile>(
    /** Empty when there is no list. */
    private val profiles: () -> List<LedgerProfile>,
    private val importFiles: ImportFileSnapshotProvider,
    private val restorer: () -> ProfileRestorer?,
    private val settingsOf: (LedgerProfileId) -> S,
    /** The sign-in all profiles share. */
    private val account: CloudSettingsStore,
    private val keys: LedgerKeyStore,
    private val marks: LedgerMarks,
) : LedgerOpener {
    /** The name the other devices see. */
    protected abstract fun deviceName(): String

    /** False for a ledger of a newer version. */
    protected abstract fun canOpen(ledger: String): Boolean

    /** Copies of the ledger an update left are plain, while the ledger no longer is. */
    protected abstract fun forgetUpdateCopies()

    /** Whether a copy at [path] would be deleted with the profile. */
    protected abstract fun isOwnFolder(path: String, profile: LedgerProfile): Boolean

    /** The type of the failure only: a message may carry the path. */
    protected abstract fun log(failure: String)

    /** Off the UI thread, before every opening. */
    protected open fun beforeOpening() = Unit

    fun gate(profile: LedgerProfile) = LedgerGate(profile.ledger, RustLedgerLock, keys, marks)

    fun settings(profile: LedgerProfile) = settingsOf(LedgerProfileId(profile.id))

    /**
     * Runs [replace], which puts a new ledger in place of the locked one. It starts on its own: the
     * sync, the group key and the sign-in of this profile belonged to the locked one. A crash
     * between the two is made good at the next opening.
     */
    fun leavingSync(profile: LedgerProfile, replace: () -> Unit) {
        settings(profile).memory.leavingSync = true
        try {
            replace()
        } finally {
            runCatching { finishLeaving(profile) }
        }
    }

    private fun finishLeaving(profile: LedgerProfile) {
        val memory = settings(profile).memory
        if (!memory.leavingSync) return
        // Still encrypted: it was not replaced and keeps its sync.
        if (!isEncrypted(profile)) leaveSync(profile)
        memory.leavingSync = false
    }

    private fun leaveSync(profile: LedgerProfile) {
        val settings = settings(profile)
        settings.sync.setEnabled(false)
        settings.sync.discardGroupKey()
        settings.memory.forgetLedger()
        val cloud = cloudStore(profile)
        cloud.setParticipates(false)
        if (!cloud.othersParticipate()) runCatching { cloud.clearDeviceToken() }
    }

    private fun cloudStore(profile: LedgerProfile): CloudSettingsStore {
        // Before the cloud worked with every profile, being signed in meant the first one.
        val first = settingsOf(LedgerProfileId.First).memory
        if (first.inCloud == null) first.inCloud = account.email() != null
        return ProfileCloudStore(account, profile, profiles) { settingsOf(it).memory }
    }

    override fun groups(): List<ProfileGroup> = profiles().map(::groupOf)

    private fun groupOf(profile: LedgerProfile): ProfileGroup = profile.group(settings(profile))

    override fun prepare(profile: LedgerProfile, start: ProfileStart) {
        val settings = settings(profile)
        start.groupKey?.let {
            settings.sync.saveGroupKey(it)
            settings.sync.setEnabled(true)
        }
        start.ledger?.let { settings.memory.remember(it, baseCurrency = null) }
        // Nobody was revoked from it on this device.
        settings.memory.revokesDone()
        if (start.cloud) {
            settings.sync.setEnabled(true)
            settings.memory.inCloud = true
        }
    }

    private fun protection(profile: LedgerProfile) = LedgerProtection(
        ledger = profile.ledger,
        engine = RustLedgerLock,
        store = keys,
        marks = marks,
        forgetUpdateCopies = ::forgetUpdateCopies,
        nowSeconds = ::currentEpochSeconds,
        others = { profiles().map { it.ledger } - profile.ledger },
    )

    /** Once, at the start: a profile that is not opened again must not keep a readable copy either. */
    private val othersCleaned by lazy { profiles().forEach(::removeUnfinished) }

    private fun removeUnfinished(profile: LedgerProfile) {
        // One that is in use now is tried again at the next opening.
        runCatching { RustLedgerLock.removeUnfinished(profile.ledger) }
    }

    override suspend fun open(profile: LedgerProfile, unlocked: Boolean): LedgerOpening = try {
        File(profile.ledger).parentFile?.mkdirs()
        beforeOpening()
        othersCleaned
        removeUnfinished(profile)
        finishLeaving(profile)
        when (val door = if (unlocked) LedgerDoor.Open else gate(profile).open()) {
            LedgerDoor.Damaged -> LedgerOpening.Failed
            is LedgerDoor.Locked -> LedgerOpening.Locked(door)
            LedgerDoor.Open -> if (canOpen(profile.ledger)) ready(profile) else LedgerOpening.TooNew
        }
    } catch (failure: Throwable) {
        // Also a missing or broken engine library (an Error).
        log("engine failed to open: ${failure::class.simpleName}")
        LedgerOpening.Failed
    }

    private suspend fun ready(profile: LedgerProfile): LedgerOpening.Ready {
        protection(profile).catchUp()
        val engine = RustEngineAdapter(profile.ledger, viewOnly = profile.isArchived)
        // The engine marks a ledger it creates; the mark stays until setup completes, so
        // closing the app during the first launch asks again next time.
        return LedgerOpening.Ready(engine, !profile.isArchived && engine.initialSetupPending(), protection(profile))
    }

    override fun load(profile: LedgerProfile, ready: LedgerOpening.Ready, change: ProtectionOutcome?): OpenLedger {
        val settings = settings(profile)
        return OpenLedger(
            ready.engine,
            setupPending = ready.setupPending,
            LedgerSurroundings(
                syncStore = settings.sync,
                cloudStore = cloudStore(profile),
                deviceName = deviceName(),
                importFiles = importFiles,
                distributionReserveDays = settings.distributionReserveDays(),
                storeDispatcher = Dispatchers.IO,
                viewOnly = profile.isArchived,
                protection = ready.protection,
                protectionFailure = change?.takeIf { it.failed }?.message,
                profiles = OpenProfileGroups(profile, profiles, settings.memory, ::groupOf),
                restorer = restorer,
            ),
        ).also {
            // Back to the card the change was made on.
            if (change != null) it.showProtection()
        }
    }

    override fun isEncrypted(profile: LedgerProfile): Boolean =
        RustLedgerLock.lock(profile.ledger).kind == LedgerFileKind.Encrypted

    override suspend fun saveCopy(profile: LedgerProfile, path: String, password: String?) {
        if (isOwnFolder(path, profile)) {
            throw ProfileCopyException("Choose a folder outside the data of Ledgera: the copy would be deleted with the profile")
        }
        val engine = when (val opening = open(profile, unlocked = false)) {
            is LedgerOpening.Ready -> opening.engine
            is LedgerOpening.Locked ->
                throw ProfileCopyException("The profile is locked. Open it with the recovery key first")
            else -> throw ProfileCopyException("The profile could not be opened, so no copy was made. It was not deleted")
        }
        try {
            engine.exportFullBackup(path, password)
            // The ledger goes only when its copy is known to open.
            engine.previewFullBackup(path, password)
        } finally {
            engine.close()
        }
    }

    override fun forgetDeleted(profile: LedgerProfile): () -> Boolean {
        val keys = protection(profile).forgetDeleted()
        return {
            val settings = runCatching { settings(profile).forget() }.isSuccess
            keys() && settings
        }
    }
}
