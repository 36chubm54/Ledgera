package app.ledgera.runtime

import android.util.Log
import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.engine.ledgerSupported
import app.ledgera.engine.trustRootCertificates
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerGate
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.ProtectionOutcome
import app.ledgera.profiles.LedgerOpener
import app.ledgera.profiles.LedgerOpening
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.discardGroupKey
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.OpenLedger
import app.ledgera.validation.currentEpochSeconds
import java.security.KeyStore
import kotlinx.coroutines.Dispatchers

/** The way to the ledger file through its lock. There is one profile here yet. */
internal class AndroidLedgerOpener(
    private val settings: AndroidSettings,
    /** The name the other devices see. */
    private val deviceName: String,
    relayServer: String,
) : LedgerOpener {
    private val sync = AndroidSyncSettingsStore(settings)
    private val cloud = AndroidCloudSettingsStore(settings, relayServer)
    private val marks = AndroidLedgerMarks(settings)

    fun gate(profile: LedgerProfile) = LedgerGate(profile.ledger, RustLedgerLock, AndroidLedgerKeyStore, marks)

    /**
     * Runs [replace], which puts a new ledger in place of the locked one: its sync and sign-in are not
     * for the new one. A crash between the two is made good at the next opening.
     */
    fun leavingSync(profile: LedgerProfile, replace: () -> Unit) {
        settings.leavingSync = true
        try {
            replace()
        } finally {
            runCatching { finishLeaving(profile) }
        }
    }

    private fun finishLeaving(profile: LedgerProfile) {
        if (!settings.leavingSync) return
        // Still encrypted: it was not replaced and keeps its sync.
        if (!isEncrypted(profile)) {
            sync.setEnabled(false)
            sync.discardGroupKey()
            runCatching { cloud.clearDeviceToken() }
        }
        settings.leavingSync = false
    }

    /** Before the engine's first request; once is enough. */
    private val certificatesTrusted by lazy { trustRootCertificates(systemCertificates()) }

    private fun protection(profile: LedgerProfile) = LedgerProtection(
        ledger = profile.ledger,
        engine = RustLedgerLock,
        store = AndroidLedgerKeyStore,
        marks = marks,
        // Android updates the app and leaves no copies of the ledger.
        forgetUpdateCopies = {},
        nowSeconds = ::currentEpochSeconds,
    )

    override suspend fun open(profile: LedgerProfile, unlocked: Boolean): LedgerOpening = try {
        certificatesTrusted
        runCatching { RustLedgerLock.removeUnfinished(profile.ledger) }
        runCatching { finishLeaving(profile) }
        when (val door = if (unlocked) LedgerDoor.Open else gate(profile).open()) {
            LedgerDoor.Damaged -> LedgerOpening.Failed
            is LedgerDoor.Locked -> LedgerOpening.Locked(door)
            LedgerDoor.Open -> if (ledgerSupported(profile.ledger)) ready(profile) else LedgerOpening.TooNew
        }
    } catch (failure: Throwable) {
        // Also a missing or broken engine library (an Error). The type only: a message may carry the path.
        Log.e("Ledgera", "engine failed to open: ${failure::class.java.simpleName}")
        LedgerOpening.Failed
    }

    private suspend fun ready(profile: LedgerProfile): LedgerOpening.Ready {
        protection(profile).catchUp()
        val engine = RustEngineAdapter(profile.ledger)
        return LedgerOpening.Ready(engine, engine.initialSetupPending(), protection(profile))
    }

    override fun load(profile: LedgerProfile, ready: LedgerOpening.Ready, change: ProtectionOutcome?): OpenLedger =
        OpenLedger(
            ready.engine,
            setupPending = ready.setupPending,
            LedgerSurroundings(
                syncStore = sync,
                cloudStore = cloud,
                deviceName = deviceName,
                importFiles = { null },
                distributionReserveDays = settings.distributionReserveDays,
                storeDispatcher = Dispatchers.IO,
                protection = ready.protection,
                protectionFailure = change?.takeIf { it.failed }?.message,
            ),
        ).also {
            // Back to the card the change was made on.
            if (change != null) it.showProtection()
        }

    override fun isEncrypted(profile: LedgerProfile): Boolean =
        RustLedgerLock.lock(profile.ledger).kind == LedgerFileKind.Encrypted

    override suspend fun saveCopy(profile: LedgerProfile, path: String, password: String?) = error("There is one profile")
    override fun forgetDeleted(profile: LedgerProfile): () -> Boolean = error("There is one profile")
    override fun reportFailedStart(): Boolean = false
}

/** What an app trusts by default: the authorities of the system, not those the person or an employer added. */
private fun systemCertificates(): List<ByteArray> {
    val store = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
    return store.aliases().toList().filter { it.startsWith("system:") }.mapNotNull { store.getCertificate(it)?.encoded }
}
