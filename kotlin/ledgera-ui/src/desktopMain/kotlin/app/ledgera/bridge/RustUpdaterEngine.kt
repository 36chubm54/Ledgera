package app.ledgera.bridge

import app.ledgera.SingleInstanceSupport
import app.ledgera.engine.UpdateInstallDto
import app.ledgera.engine.UpdateService
import app.ledgera.engine.UpdateSettingsDto
import app.ledgera.engine.ledgerSupported
import app.ledgera.engine.updateForgetCopies
import app.ledgera.engine.updateReportFailedStart
import app.ledgera.engine.updateServiceOpen
import app.ledgera.model.AppBuild
import app.ledgera.model.UpdateMessages
import app.ledgera.model.UpdateOffer
import app.ledgera.model.UpdateOutcome
import app.ledgera.model.UpdatePhase
import app.ledgera.model.UpdateResult
import app.ledgera.model.UpdateStatus
import app.ledgera.runtime.DefaultDatabasePath
import app.ledgera.runtime.DesktopInstallation
import java.nio.file.Path
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import app.ledgera.engine.UpdateOutcome as NativeUpdateOutcome
import app.ledgera.engine.UpdatePhase as NativeUpdatePhase

/** Updates of an installed copy. The native library loads on the first call, not on the UI thread. */
internal class RustUpdaterEngine(
    private val installation: DesktopInstallation,
    private val app: AppBuild,
    /**
     * Asked when an update begins: every ledger of the user, the open one first, and other files
     * that belong to them. All are copied and come back together.
     */
    private val files: () -> Pair<List<Path>, List<Path>>,
    private val folder: Path = DefaultDatabasePath.updatesFolder(),
) : UpdaterEngine {
    private val service: UpdateService by lazy {
        NativeLibraryLoader.ensureAvailable()
        updateServiceOpen(
            UpdateSettingsDto(
                folder = folder.toString(),
                version = app.version,
                build = installation.build,
                platform = installation.platform,
                channel = DesktopInstallation.CHANNEL,
            ),
        ) ?: error("[update:unsupported]")
    }

    override suspend fun status(): UpdateStatus = io {
        val status = service.status()
        UpdateStatus(
            phase = when (status.phase) {
                NativeUpdatePhase.UP_TO_DATE -> UpdatePhase.UpToDate
                NativeUpdatePhase.AVAILABLE -> UpdatePhase.Available
                NativeUpdatePhase.CHECKING -> UpdatePhase.Checking
                NativeUpdatePhase.DOWNLOADING -> UpdatePhase.Downloading
                NativeUpdatePhase.READY -> UpdatePhase.Ready
            },
            offer = status.offer?.let {
                UpdateOffer(
                    version = it.version,
                    build = it.build,
                    page = it.page,
                    important = it.important,
                    reason = it.reason,
                    notes = it.notes,
                    sizeBytes = it.size,
                    skipped = it.skipped,
                    installable = it.installable,
                )
            },
            downloadedBytes = status.downloaded,
            lastCheckSeconds = status.lastCheckS,
            automatic = status.automatic,
        )
    }

    override suspend fun checkDue(): Boolean = io { service.checkDue() }
    override suspend fun check(): Boolean = io { service.check() }
    override suspend fun download() = io { service.download() }
    override suspend fun cancelDownload() = io { service.cancelDownload() }
    override suspend fun setSkipped(build: Long, skipped: Boolean) = io { service.setSkipped(build, skipped) }
    override suspend fun setAutomatic(automatic: Boolean) = io { service.setAutomatic(automatic) }
    override suspend fun takeReminder(): Boolean = io { service.takeReminder() }
    override suspend fun takeAnnouncement(): Boolean = io { service.takeAnnouncement() }

    override suspend fun install(messages: UpdateMessages) = io {
        // Everything that keeps the program's files in use: this process, the launcher that waits for
        // it, and the bundled javaw.exe recording a class archive in the background (ClassArchives).
        val own = ProcessHandle.current().pid()
        val processes = ProcessHandle.allProcesses().filter { process ->
            process.pid() == own ||
                process.info().command().map { installation.owns(Path.of(it)) }.orElse(false)
        }.map { it.pid() }.toList()
        val (ledgers, others) = files()
        service.install(
            UpdateInstallDto(
                ledgers = ledgers.map { it.toAbsolutePath().toString() },
                dataFiles = others.map { it.toAbsolutePath().toString() },
                launcher = installation.launcher.toString(),
                installDir = installation.directory.toString(),
                helper = installation.helper.toString(),
                processes = processes,
                appLock = SingleInstanceSupport.defaultLockPath().toString(),
                messageTitle = messages.title,
                messageRestart = messages.restartNeeded,
                messageLost = messages.lost,
                messagePasswordAgain = messages.passwordAgain,
            ),
        )
    }

    override suspend fun confirmStarted(): UpdateResult? = io {
        service.confirmStarted()?.let {
            UpdateResult(
                outcome = when (it.outcome) {
                    NativeUpdateOutcome.UPDATED -> UpdateOutcome.Updated
                    NativeUpdateOutcome.ROLLED_BACK -> UpdateOutcome.RolledBack
                    NativeUpdateOutcome.NOT_INSTALLED -> UpdateOutcome.NotInstalled
                },
                version = it.version,
                reason = it.reason,
            )
        }
    }

    private suspend fun <T> io(action: () -> T): T = withContext(Dispatchers.IO) { action() }

    companion object {
        /** Null for a copy without an installer, or a build that trusts no signing key. */
        suspend fun open(app: AppBuild, files: () -> Pair<List<Path>, List<Path>>): RustUpdaterEngine? {
            val installation = DesktopInstallation.current ?: return null
            val engine = RustUpdaterEngine(installation, app, files)
            return engine.takeIf { runCatching { it.status() }.isSuccess }
        }

        /** False when a newer version of the app wrote the ledger. The first engine call of a start. */
        fun canOpenLedger(path: String): Boolean {
            NativeLibraryLoader.ensureAvailable()
            return ledgerSupported(path)
        }

        /** Deletes the ledger copies of earlier updates, which are plain while the ledger no longer is. */
        fun forgetCopies() {
            NativeLibraryLoader.ensureAvailable()
            updateForgetCopies(DefaultDatabasePath.updatesFolder().toString())
        }

        /** True when this was the first start after an update: quit, the previous version comes back. */
        fun reportFailedStart(): Boolean {
            if (DesktopInstallation.current == null) return false
            NativeLibraryLoader.ensureAvailable()
            return updateReportFailedStart(DefaultDatabasePath.updatesFolder().toString())
        }
    }
}
