package app.ledgera.runtime

import app.ledgera.bridge.RustUpdaterEngine
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.ProfileRestorer
import java.nio.file.Path

/** The ledgers of a computer: the keys in its password store, the settings in the preferences of the user. */
internal class DesktopLedgerOpener(
    profiles: () -> List<LedgerProfile>,
    importFiles: ImportFileSnapshotProvider,
    restorer: () -> ProfileRestorer?,
    settingsOf: (LedgerProfileId) -> ProfileSettings = { ProfileSettings(it) },
    account: CloudSettingsStore = DesktopCloudSettingsStore,
) : ProfileLedgerOpener<ProfileSettings>(
    profiles, importFiles, restorer, settingsOf, account, DesktopLedgerKeyStore, DesktopLedgerMarks,
) {
    override fun deviceName(): String = DesktopSyncSettingsStore.deviceName()
    override fun canOpen(ledger: String): Boolean = RustUpdaterEngine.canOpenLedger(ledger)
    override fun forgetUpdateCopies() = RustUpdaterEngine.forgetCopies()
    override fun isOwnFolder(path: String, profile: LedgerProfile): Boolean =
        DefaultDatabasePath.isLedgeraFolder(Path.of(path), Path.of(profile.ledger))
    override fun log(failure: String) = System.err.println("Ledgera: $failure")
    override fun reportFailedStart(): Boolean = RustUpdaterEngine.reportFailedStart()
}
