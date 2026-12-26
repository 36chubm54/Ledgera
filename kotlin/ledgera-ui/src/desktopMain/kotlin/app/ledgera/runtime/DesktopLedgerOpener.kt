package app.ledgera.runtime

import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.bridge.RustUpdaterEngine
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerGate
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.ProtectionOutcome
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.profiles.LedgerOpener
import app.ledgera.profiles.LedgerOpening
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.CloudOfFirstProfile
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.OpenLedger
import app.ledgera.validation.currentEpochSeconds
import java.io.File
import kotlinx.coroutines.Dispatchers

/** The way to a ledger file through its lock, and what this device keeps for each profile. */
internal class DesktopLedgerOpener(
    /** The ledgers of all profiles; empty when there is no list. */
    private val ledgers: () -> List<String>,
    private val importFiles: ImportFileSnapshotProvider,
) : LedgerOpener {
    fun gate(profile: LedgerProfile) = LedgerGate(profile.ledger, RustLedgerLock, DesktopLedgerKeyStore)

    fun settings(profile: LedgerProfile) = ProfileSettings(LedgerProfileId(profile.id))

    /** A new ledger starts on its own: the sync and the sign-in of this profile belonged to the locked one. */
    fun leaveSync(profile: LedgerProfile) {
        settings(profile).sync.setEnabled(false)
        if (profile.isFirst) runCatching { DesktopCloudSettingsStore.clearDeviceToken() }
    }

    private fun protection(profile: LedgerProfile) = LedgerProtection(
        ledger = profile.ledger,
        engine = RustLedgerLock,
        store = DesktopLedgerKeyStore,
        forgetUpdateCopies = RustUpdaterEngine::forgetCopies,
        nowSeconds = ::currentEpochSeconds,
        others = { ledgers() - profile.ledger },
    )

    override suspend fun open(profile: LedgerProfile, unlocked: Boolean): LedgerOpening = try {
        File(profile.ledger).parentFile?.mkdirs()
        when (val door = if (unlocked) LedgerDoor.Open else gate(profile).open()) {
            LedgerDoor.Damaged -> LedgerOpening.Failed
            is LedgerDoor.Locked -> LedgerOpening.Locked(door)
            LedgerDoor.Open -> if (RustUpdaterEngine.canOpenLedger(profile.ledger)) ready(profile) else LedgerOpening.TooNew
        }
    } catch (failure: Exception) {
        // Seam log: the exception type only, never the message (it may carry the DB path).
        System.err.println("Ledgera: engine failed to open: ${failure::class.simpleName}")
        LedgerOpening.Failed
    }

    private suspend fun ready(profile: LedgerProfile): LedgerOpening.Ready {
        protection(profile).catchUp()
        val engine = RustEngineAdapter(profile.ledger)
        // The engine marks a ledger it creates; the mark stays until setup completes, so
        // closing the app during the first launch asks again next time.
        return LedgerOpening.Ready(engine, engine.initialSetupPending(), protection(profile))
    }

    override fun load(profile: LedgerProfile, ready: LedgerOpening.Ready, change: ProtectionOutcome?): OpenLedger {
        val settings = settings(profile)
        return OpenLedger(
            ready.engine,
            setupPending = ready.setupPending,
            LedgerSurroundings(
                syncStore = settings.sync,
                cloudStore = DesktopCloudSettingsStore.let { if (profile.isFirst) it else CloudOfFirstProfile(it) },
                deviceName = DesktopSyncSettingsStore.deviceName(),
                importFiles = importFiles,
                distributionReserveDays = settings.distribution.loadAutoFreezeGraceDays(),
                storeDispatcher = Dispatchers.IO,
                protection = ready.protection,
                protectionFailure = change?.takeIf { it.failed }?.message,
            ),
        ).also {
            // Back to the card the change was made on.
            if (change != null) it.showProtection()
        }
    }

    override fun reportFailedStart(): Boolean = RustUpdaterEngine.reportFailedStart()
}
