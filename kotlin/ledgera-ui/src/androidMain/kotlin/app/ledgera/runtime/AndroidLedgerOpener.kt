package app.ledgera.runtime

import android.util.Log
import app.ledgera.bridge.NativeLibraryLoader
import app.ledgera.engine.ledgerSupported
import app.ledgera.engine.trustRootCertificates
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.ProfileRestorer
import java.security.KeyStore

/** The ledgers of a phone: the keys in the Android Keystore, everything in the private folder of the app. */
internal class AndroidLedgerOpener(
    settings: AndroidSettings,
    private val name: String,
    relayServer: String,
    first: LedgerProfile,
    profiles: () -> List<LedgerProfile>,
    restorer: () -> ProfileRestorer?,
) : ProfileLedgerOpener<AndroidProfileSettings>(
    profiles,
    importFiles = { null },
    restorer,
    settingsOf = { AndroidProfileSettings(settings, it) },
    account = AndroidCloudSettingsStore(settings, relayServer),
    keys = AndroidLedgerKeyStore,
    marks = AndroidLedgerMarks(settings, first.ledger),
) {
    /** Before the engine's first request; once is enough. */
    private val certificatesTrusted by lazy {
        NativeLibraryLoader.ensureAvailable()
        trustRootCertificates(systemCertificates())
    }

    override fun beforeOpening() = certificatesTrusted
    override fun deviceName(): String = name
    override fun canOpen(ledger: String): Boolean = ledgerSupported(ledger)

    // Android updates the app and leaves no copies of the ledger.
    override fun forgetUpdateCopies() = Unit

    // The engine writes to a private file; the copy goes where the window of the system says, and that is never here.
    override fun isOwnFolder(path: String, profile: LedgerProfile): Boolean = false
    override fun log(failure: String) {
        Log.e("Ledgera", failure)
    }
    override fun reportFailedStart(): Boolean = false
}

/** What an app trusts by default: the authorities of the system, not those the person or an employer added. */
private fun systemCertificates(): List<ByteArray> {
    val store = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
    return store.aliases().toList().filter { it.startsWith("system:") }.mapNotNull { store.getCertificate(it)?.encoded }
}
