package app.ledgera


import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPlacement
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.bridge.RustUpdaterEngine
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerGate
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.ProtectionOutcome
import app.ledgera.lock.LockedLedgerScreen
import app.ledgera.lock.LockedLedgerViewModel
import app.ledgera.model.UpdateMessages
import app.ledgera.settings.InitialSetupWizard
import app.ledgera.mandatory.MandatoryFileActions
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.operations.OperationsFileActions
import app.ledgera.settings.RecoveryKeyPlaceException
import app.ledgera.settings.SettingsFileActions
import app.ledgera.settings.UpdateViewModel
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.DesktopLocalizationPreferences
import app.ledgera.localization.DesktopLocalizationPreferencesValue
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.ui.EmptyState
import app.ledgera.ui.LaunchSplash
import app.ledgera.reports.ReportsFileActions
import app.ledgera.shell.AppShell
import app.ledgera.shell.HandOver
import app.ledgera.shell.LedgerActivity
import app.ledgera.shell.LedgerBusyDialog
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.OpenLedger
import app.ledgera.shell.TrayCommand
import app.ledgera.shell.TrayNotices
import app.ledgera.shell.TraySnapshot
import app.ledgera.shell.WindowTrayModel
import app.ledgera.shell.WindowTrayState
import app.ledgera.shell.groupKeyChanged
import app.ledgera.shell.trayError
import app.ledgera.shell.trayTooltipLines
import app.ledgera.shortcuts.ShortcutRuntime
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.LedgeraTheme
import app.ledgera.theme.DesktopThemePreferences
import app.ledgera.resources.Res
import app.ledgera.runtime.ClassArchives
import app.ledgera.runtime.DefaultDatabasePath
import app.ledgera.runtime.StartupClassPreloader
import app.ledgera.runtime.DesktopInstallation
import app.ledgera.runtime.DesktopWindowIcons
import app.ledgera.runtime.DesktopShortcutTrace
import app.ledgera.runtime.DesktopCloudSettingsStore
import app.ledgera.runtime.DesktopLedgerKeyStore
import app.ledgera.runtime.DesktopSyncSettingsStore
import app.ledgera.runtime.LedgerProfileId
import app.ledgera.runtime.ProfileSettings
import app.ledgera.runtime.DesktopTray
import app.ledgera.runtime.DesktopTraySettingsStore
import app.ledgera.runtime.TrayActions
import app.ledgera.runtime.TrayTexts
import app.ledgera.validation.currentEpochSeconds
import java.awt.Window as AwtWindow
import java.awt.Dimension
import java.awt.FileDialog
import java.awt.GraphicsEnvironment
import java.awt.Frame
import java.awt.event.ComponentEvent
import java.io.File
import java.io.FilenameFilter
import java.nio.file.Path
import java.time.LocalDateTime
import java.util.Locale
import javax.swing.SwingUtilities
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.system.exitProcess

fun main(args: Array<String>) {
    if (ClassArchives.isRecording()) {
        ClassArchives.loadClasses()
        return
    }
    // A second launch asks this one for its window; a request may come before the window exists.
    val activations = Channel<Unit>(Channel.CONFLATED)
    val singleInstance = SingleInstanceSupport.acquire(onActivate = { activations.trySend(Unit) })
    if (singleInstance == null) {
        SingleInstanceSupport.requestActivation()
        return
    }
    // The first composition spends most of its time loading Compose and screen classes on the
    // UI thread; load them ahead on a spare core while the window starts and the ledger opens.
    StartupClassPreloader.start()

    singleInstance.use {
        runApplication(args, activations)
    }
}

private fun applyLocaleSettings(preferences: DesktopLocalizationPreferencesValue) {
    RegionFormatRuntime.regionCode = preferences.region
    Locale.setDefault(Locale.forLanguageTag("${preferences.language.code}-${preferences.region}"))
}

private const val MinWindowWidth = 640
private const val MinWindowHeight = 480
/** How often the tray looks for a new day and for the reminder hour. */
private const val TrayCheckMillis = 60_000L

/** The ledger in the window, for everything outside it: the tray, the exit and an update. */
private class LedgerOnScreen(val ledger: OpenLedger, val localization: AppLocalization)

private fun runApplication(args: Array<String>, activations: ReceiveChannel<Unit>) = application {
    val dbPath = args.asList().windowed(2, 1)
        .firstOrNull { it.first() == "--db-path" }
        ?.last()
        // Installer shortcuts pass no arguments: fall back to the per-user data directory.
        ?: DefaultDatabasePath.resolve().toString()
    // A ledger given by --db-path is outside the list of profiles and has the settings of the first one.
    val profile = remember { ProfileSettings(LedgerProfileId.First) }
    // Start with the bounds the maximized window will have: Compose draws its first frame at the
    // window's initial size, and a smaller one left the rest of the maximized window white.
    val workArea = remember { GraphicsEnvironment.getLocalGraphicsEnvironment().maximumWindowBounds }
    val windowState = rememberWindowState(
        placement = WindowPlacement.Maximized,
        position = WindowPosition(workArea.x.dp, workArea.y.dp),
        size = DpSize(workArea.width.dp, workArea.height.dp),
    )
    val shortcutRuntime = remember { ShortcutRuntime() }
    // The window starts hidden and is shown once its native background has the theme colour.
    var windowShown by remember { mutableStateOf(false) }

    val trayModel = remember { WindowTrayModel(DesktopTraySettingsStore(), available = DesktopTray.isSupported()) }
    val trayState by trayModel.state.collectAsState()
    var onScreen by remember { mutableStateOf<LedgerOnScreen?>(null) }
    // The ledger file is being rewritten: the app does not exit in the middle.
    var changingProtection by remember { mutableStateOf(false) }
    // The first-launch setup has nothing to keep running in the tray yet: the close button just quits.
    val trayContent = onScreen?.takeUnless { it.ledger.setupPending.collectAsState().value }
    var mainWindow by remember { mutableStateOf<Frame?>(null) }
    // Everything about the tray lives outside the window: a hidden window does not recompose.
    val updateViewModel by produceState<UpdateViewModel?>(null) {
        value = UpdateViewModel(RustUpdaterEngine.open(DesktopInstallation.app, listOf(Path.of(dbPath))), DesktopInstallation.app)
    }
    LaunchedEffect(trayState.exiting) {
        if (!trayState.exiting) return@LaunchedEffect
        snapshotFlow { changingProtection }.first { !it }
        val updates = updateViewModel?.takeIf { it.state.value.installRequested }
        val content = onScreen
        if (updates != null && content != null) {
            when (content.ledger.handOver { updates.handOver(updateMessages(content.localization)) }) {
                HandOver.Done -> Unit
                HandOver.Refused -> {
                    trayModel.cancelExit()
                    return@LaunchedEffect
                }
                HandOver.StillWriting -> {
                    updates.stillWriting()
                    trayModel.cancelExit()
                    return@LaunchedEffect
                }
            }
        } else {
            content?.ledger?.finishWork()
        }
        exitApplication()
    }
    LaunchedEffect(Unit) { for (request in activations) trayModel.show() }
    LaunchedEffect(trayState.shownVersion) {
        if (trayState.shownVersion > 0 && windowShown) mainWindow?.let(::bringToFront)
    }
    trayContent?.let { content -> TrayPresence(trayModel, trayState, content, updateViewModel) }

    Window(
        onCloseRequest = { trayModel.requestClose(canHide = trayContent != null) },
        state = windowState,
        visible = windowShown && !trayState.hidden,
        title = "Ledgera ${DesktopInstallation.app.shortName}",
        onPreviewKeyEvent = { event ->
            val closing = onScreen?.ledger?.activity?.value
            (closing != null && closing != LedgerActivity.Open) || shortcutRuntime.previewKeyEvent(event)
        },
    ) {
        // Set during the first composition, before the window is shown, so the taskbar never shows
        // the Java icon.
        remember(window) { window.iconImages = DesktopWindowIcons.load() }
        RefreshDpiAfterStartup(window)
        DisposableEffect(window) {
            mainWindow = window
            onDispose { mainWindow = null }
        }
        // Below this size the navigation rail leaves too little room for the two-pane screens.
        LaunchedEffect(window) { window.minimumSize = Dimension(MinWindowWidth, MinWindowHeight) }
        var appearance by remember { mutableStateOf(DesktopThemePreferences.load()) }
        var distributionReserveDays by remember {
            mutableStateOf(profile.distribution.loadAutoFreezeGraceDays())
        }
        var localizationPreferences by remember {
            mutableStateOf(
                DesktopLocalizationPreferences.load().also(::applyLocaleSettings),
            )
        }
        var catalogs by remember { mutableStateOf(app.ledgera.localization.LocalizationCatalogs.Empty) }
        LaunchedEffect(Unit) {
            // Parsed off the UI thread: it ran right before the first frames and held the splash still.
            catalogs = withContext(Dispatchers.Default) { runCatching {
                buildLocalizationCatalogs(
                    english = parseLocalizationCatalog(Res.readBytes("files/i18n/en.tsv")),
                    russian = parseLocalizationCatalog(Res.readBytes("files/i18n/ru.tsv")),
                    kazakh = parseLocalizationCatalog(Res.readBytes("files/i18n/kk.tsv")),
                ).also { it.warmUp() }
            }.getOrElse { failure ->
                // A single malformed row disables every translation; make that visible in the console.
                System.err.println("Ledgera: localization catalogs failed to load, falling back to English: ${failure.message}")
                app.ledgera.localization.LocalizationCatalogs.Empty
            } }
        }
        LaunchedEffect(localizationPreferences.language, localizationPreferences.region) {
            applyLocaleSettings(localizationPreferences)
        }
        val appLocalization = AppLocalization(
            language = localizationPreferences.language,
            region = localizationPreferences.region,
            catalogs = catalogs,
        )
        LedgeraTheme(appearance = appearance) {
            // Paint the native window in the theme background before it is shown: Skia's first frame
            // covers only part of the maximized window, and the rest showed the white AWT default.
            val windowBackground = MaterialTheme.colorScheme.background.toArgb()
            SideEffect {
                val awtBackground = java.awt.Color(windowBackground)
                window.background = awtBackground
                window.contentPane.background = awtBackground
            }
            // Runs after the SideEffect above has painted the native background.
            LaunchedEffect(Unit) { windowShown = true }
            CompositionLocalProvider(LocalAppLocalization provides appLocalization) {
                Surface {
                if (dbPath.isNullOrBlank()) {
                    EmptyState("Start with --db-path <ledger.db>.")
                } else {
                    var entry by remember { mutableStateOf(LedgerEntry()) }
                    val engineOpening = rememberEngineOpening(dbPath, entry)
                    // No crossfade into the app: its first composition holds the UI thread, so a fade
                    // never got a frame and only froze the splash longer.
                    key(engineOpening) {
                    val opening = engineOpening
                    // An early return@key here compiled into an illegal "<anonymous>" method name.
                    if (opening is EngineOpening.Locked) {
                        val scope = rememberCoroutineScope()
                        val locked = remember(opening) {
                            LockedLedgerViewModel(
                                gate = ledgerGate(dbPath),
                                locked = opening.door,
                                scope = scope,
                                dispatcher = Dispatchers.IO,
                                leaveSync = {
                                    profile.sync.setEnabled(false)
                                    runCatching { DesktopCloudSettingsStore.clearDeviceToken() }
                                },
                                onOpen = { notice -> entry = LedgerEntry(unlocked = true, notice = notice) },
                            )
                        }
                        // The version works, only the key is missing: the previous one could not open the ledger either.
                        updateViewModel?.let { LaunchedEffect(it) { it.start() } }
                        LockedLedgerScreen(locked) { DesktopSettingsFileActions(window, appLocalization, dbPath).openBackupPath() }
                    } else if (opening !is EngineOpening.Ready) {
                        if (opening is EngineOpening.TooNew) {
                            LaunchSplash(
                                failed = true,
                                failure = "This ledger was written by a newer version of Ledgera. Install the latest version to open it.",
                            )
                        } else {
                            LaunchSplash(failed = opening is EngineOpening.Failed)
                        }
                    } else {
                    val ledger = remember(opening) {
                        OpenLedger(
                            opening.engine,
                            setupPending = opening.initialSetupPending,
                            LedgerSurroundings(
                                syncStore = profile.sync,
                                cloudStore = DesktopCloudSettingsStore,
                                deviceName = DesktopSyncSettingsStore.deviceName(),
                                importFiles = DesktopImportFileSnapshotProvider,
                                distributionReserveDays = distributionReserveDays,
                                storeDispatcher = Dispatchers.IO,
                                protection = opening.protection,
                                protectionFailure = entry.protection?.takeIf { it.failed }?.message,
                            ),
                        ).also {
                            // Back to the card the change was made on.
                            if (entry.protection != null) it.showProtection()
                        }
                    }
                    LaunchedEffect(ledger) {
                        ledger.start(windowHidden = trayModel.state.map { it.hidden })
                        ledger.settled.first { it }
                        StartupClassPreloader.stop()
                        launch(Dispatchers.IO) { ClassArchives.refresh() }
                    }
                    val settled by ledger.settled.collectAsState()
                    val setupPending by ledger.setupPending.collectAsState()
                    val activity by ledger.activity.collectAsState()
                    // Seen working by now: an update that was just installed is confirmed.
                    if (settled) updateViewModel?.let { LaunchedEffect(it) { it.start() } }
                    DisposableEffect(ledger, appLocalization) {
                        onScreen = LedgerOnScreen(ledger, appLocalization)
                        onDispose { onScreen = null }
                    }
                    var startupNotice by remember { mutableStateOf(entry.notice ?: entry.protection?.message) }
                    ledger.protection?.let { protection ->
                        val change by protection.change.collectAsState()
                        LaunchedEffect(change) {
                            val decided = change ?: return@LaunchedEffect
                            changingProtection = true
                            // Leaving the window does not stop it: only its end opens the ledger again.
                            val outcome = withContext(NonCancellable) {
                                ledger.close(LedgerActivity.ChangingProtection)
                                withContext(Dispatchers.IO) { opening.protection.apply(decided) }
                            }
                            changingProtection = false
                            entry = LedgerEntry(protection = outcome)
                        }
                        LaunchedEffect(settled) {
                            if (settled && protection.takeReminder()) {
                                startupNotice = "Do you still have the recovery key of the ledger? Check it in Settings, on the Data page"
                            }
                        }
                        if (setupPending) LaunchedEffect(protection) { protection.look() }
                    }
                    val regionOptions = remember(localizationPreferences.language, localizationPreferences.region) {
                        DesktopLocalizationPreferences.regionOptions(
                            localizationPreferences.language,
                            localizationPreferences.region,
                        )
                    }
                    val onLanguageChange: (AppLanguage) -> Unit = { language ->
                        val updated = localizationPreferences.copy(language = language)
                        applyLocaleSettings(updated)
                        localizationPreferences = updated
                        DesktopLocalizationPreferences.saveLanguage(language)
                    }
                    val onRegionChange: (String) -> Unit = { region ->
                        val previousRegion = localizationPreferences.region
                        val updated = localizationPreferences.copy(region = region)
                        applyLocaleSettings(updated)
                        localizationPreferences = updated
                        DesktopLocalizationPreferences.saveRegion(region)
                        if (!previousRegion.equals(region, ignoreCase = true)) {
                            ledger.onRegionChanged(previousRegion)
                        }
                    }
                    val onAppearanceChange: (AppearanceSettings) -> Unit = { updated ->
                        appearance = updated
                        DesktopThemePreferences.save(updated)
                    }
                    val settingsFileActions = remember(window, appLocalization) {
                        DesktopSettingsFileActions(window, appLocalization, dbPath)
                    }
                    Box(Modifier.fillMaxSize()) {
                        AppShell(
                        ledger = ledger,
                        appearance = appearance,
                        regionOptions = regionOptions,
                        onLanguageChange = onLanguageChange,
                        onRegionChange = onRegionChange,
                        onAppearanceChange = onAppearanceChange,
                        distributionReserveDays = distributionReserveDays,
                        onDistributionReserveDaysChange = { days ->
                            distributionReserveDays = days
                            profile.distribution.saveAutoFreezeGraceDays(days)
                            ledger.distribution.updateAutoFreezeGraceDays(days)
                        },
                        operationsFileActions = DesktopOperationsFileActions(window, appLocalization),
                        mandatoryFileActions = DesktopMandatoryFileActions(window, appLocalization),
                        reportsFileActions = DesktopReportsFileActions(window, appLocalization),
                        settingsFileActions = settingsFileActions,
                        shortcutTrace = DesktopShortcutTrace.sink(),
                        shortcutRuntime = shortcutRuntime,
                        trayModel = trayModel,
                        updateViewModel = updateViewModel,
                        startupNotice = startupNotice,
                        onStartupNoticeShown = { startupNotice = null },
                        )
                        if (setupPending) {
                            InitialSetupWizard(
                                engine = ledger.engine,
                                suggestedCurrency = regionCurrency(localizationPreferences.region),
                                language = localizationPreferences.language,
                                region = localizationPreferences.region,
                                regionOptions = regionOptions,
                                onLanguageChange = onLanguageChange,
                                onRegionChange = onRegionChange,
                                appearance = appearance,
                                onAppearanceChange = onAppearanceChange,
                                syncViewModel = ledger.sync,
                                fileActions = settingsFileActions,
                                accountViewModel = ledger.account,
                                canProtect = ledger.protection?.state?.collectAsState()?.value?.storeAvailable == true,
                            ) { protect ->
                                ledger.setupCompleted()
                                if (protect) {
                                    ledger.showProtection()
                                    ledger.protection?.enable()
                                }
                                startupNotice = "Initial setup saved"
                            }
                        }
                        LedgerBusyDialog(activity)
                    }
                    }
                    }
                }
            }
            }
        }
    }
}

/** The tray icon with its menu, tooltip and notifications, while hiding to the tray is on. */
@Composable
private fun TrayPresence(model: WindowTrayModel, state: WindowTrayState, content: LedgerOnScreen, updates: UpdateViewModel?) {
    val payments by content.ledger.mandatory.pendingPayments.state.collectAsState()
    val sync by content.ledger.sync.state.collectAsState()
    val notices = remember { TrayNotices() }
    val currentContent by rememberUpdatedState(content)
    val tray = remember {
        DesktopTray(
            object : TrayActions {
                override fun open() = model.show()
                override fun addExpense() = add(TrayCommand.AddExpense)
                override fun addIncome() = add(TrayCommand.AddIncome)
                override fun sync() {
                    if (!takesInput()) return
                    currentContent.ledger.sync.exchangeAll()
                }
                override fun exit() = model.requestExit()

                private fun add(command: TrayCommand) = model.show(command.takeIf { takesInput() })

                private fun takesInput() = currentContent.ledger.activity.value == LedgerActivity.Open
            },
        )
    }
    if (state.iconVisible) {
        DisposableEffect(tray) {
            if (!tray.install()) model.trayUnavailable()
            onDispose { tray.remove() }
        }
    }
    val text = content.localization::text
    val tooltip = (listOf(DesktopTray.APP_NAME) + trayTooltipLines(payments.waitingCount, sync.trayError()).map(text))
        .joinToString("\n")
    SideEffect {
        tray.update(
            TrayTexts(
                tooltip = tooltip,
                open = text("Open window"),
                addExpense = text("Add expense"),
                addIncome = text("Add income"),
                sync = text("Sync now"),
                exit = text("Exit"),
            ),
            syncEnabled = sync.enabled && sync.status != null && !sync.busy,
        )
    }
    var now by remember { mutableStateOf(LocalDateTime.now()) }
    LaunchedEffect(Unit) {
        while (true) {
            now = LocalDateTime.now()
            delay(TrayCheckMillis)
        }
    }
    val snapshot = TraySnapshot(
        hidden = state.hidden,
        today = now.toLocalDate().toString(),
        hour = now.hour,
        waitingPayments = payments.waitingCount,
        paymentsRemindedOn = payments.remindedOn,
        replacedEdits = sync.conflictTotal,
        groupKeyChanged = sync.groupKeyChanged(),
    )
    // Runs while the icon is off too: what the open window showed is not news later.
    val updateState = updates?.state?.collectAsState()?.value
    LaunchedEffect(snapshot, updateState?.labelVisible) {
        val newVersion = updateState?.visibleOffer?.version.takeIf { snapshot.hidden && updates?.takeAnnouncement() == true }
        notices.next(snapshot.copy(newVersion = newVersion)).forEach { tray.notify(text(it.title), text(it.text)) }
    }
}

private fun updateMessages(localization: AppLocalization) = UpdateMessages(
    title = localization.text("Updates"),
    restartNeeded = localization.text("Restart the computer to finish the update of Ledgera."),
    lost = localization.text(
        "Ledgera could not be installed. Your data is safe. Download the installer from the release page and run it.",
    ),
    passwordAgain = if (DesktopInstallation.app.asksForPassword) {
        localization.text(
            "The new version of Ledgera did not work. To bring the previous one back, the system will ask for the administrator password again.",
        )
    } else {
        ""
    },
)

private sealed interface EngineOpening {
    data object Pending : EngineOpening
    data object Failed : EngineOpening

    /** A newer version of the app wrote the ledger; opening it here could damage it. */
    data object TooNew : EngineOpening
    class Locked(val door: LedgerDoor.Locked) : EngineOpening
    class Ready(
        val engine: RustEngineAdapter,
        val initialSetupPending: Boolean,
        val protection: LedgerProtection,
    ) : EngineOpening
}

/** One attempt to open the ledger. [unlocked]: the locked screen has let it through already. */
private class LedgerEntry(
    val unlocked: Boolean = false,
    val notice: String? = null,
    /** The ledger was closed to change its protection. */
    val protection: ProtectionOutcome? = null,
)

private fun ledgerGate(dbPath: String) = LedgerGate(dbPath, RustLedgerLock, DesktopLedgerKeyStore)

private fun ledgerProtection(dbPath: String) = LedgerProtection(
    ledger = dbPath,
    engine = RustLedgerLock,
    store = DesktopLedgerKeyStore,
    forgetUpdateCopies = RustUpdaterEngine::forgetCopies,
    nowSeconds = ::currentEpochSeconds,
)

/**
 * Opens the engine off the UI thread. The constructor loads the native library and normalizes tag
 * colours in the database: run inside composition it blocked the first frame, and a failure
 * crashed the whole window instead of showing an error.
 */
@Composable
private fun rememberEngineOpening(dbPath: String, entry: LedgerEntry): EngineOpening =
    produceState<EngineOpening>(EngineOpening.Pending, dbPath, entry) {
        value = EngineOpening.Pending
        value = withContext(Dispatchers.IO) {
            runCatching<EngineOpening> {
                File(dbPath).parentFile?.mkdirs()
                when (val door = if (entry.unlocked) LedgerDoor.Open else ledgerGate(dbPath).open()) {
                    LedgerDoor.Open -> Unit
                    LedgerDoor.Damaged -> return@runCatching EngineOpening.Failed
                    is LedgerDoor.Locked -> return@runCatching EngineOpening.Locked(door)
                }
                if (!RustUpdaterEngine.canOpenLedger(dbPath)) return@runCatching EngineOpening.TooNew
                val engine = RustEngineAdapter(dbPath)
                // The engine marks a ledger it creates; the mark stays until setup completes, so
                // closing the app during the first launch asks again next time.
                EngineOpening.Ready(engine, engine.initialSetupPending(), ledgerProtection(dbPath))
            }.getOrElse { failure ->
                // Seam log: the exception type only, never the message (it may carry the DB path).
                System.err.println("Ledgera: engine failed to open: ${failure::class.simpleName}")
                EngineOpening.Failed
            }.also { opening ->
                // The first start of an update that cannot open the ledger: the helper restores the old version.
                val failed = opening is EngineOpening.Failed || opening is EngineOpening.TooNew
                if (failed && runCatching { RustUpdaterEngine.reportFailedStart() }.getOrDefault(false)) {
                    exitProcess(1)
                }
            }
        }
    }.value

/** The region's currency, offered as the default base currency on first launch. */
private fun regionCurrency(region: String): String? = runCatching {
    java.util.Currency.getInstance(Locale.Builder().setRegion(region).build()).currencyCode
}.getOrNull()

private class DesktopOperationsFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
) : OperationsFileActions {
    override fun openImportPath(): String? =
        FileDialog(ownerFrame(), localization.text("Import operations"), FileDialog.LOAD)
            .apply {
                file = "*.csv;*.xlsx"
                filenameFilter = operationsFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")

    override fun saveExportPath(): String? =
        FileDialog(ownerFrame(), localization.text("Export operations"), FileDialog.SAVE)
            .apply {
                file = "operations.xlsx"
                filenameFilter = operationsFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")

    private fun ownerFrame(): Frame? = owner as? Frame

    private fun FileDialog.selectedPath(defaultExtension: String): String? {
        val selectedDirectory = directory ?: return null
        val selectedFile = file ?: return null
        val path = File(selectedDirectory, selectedFile).absolutePath
        return if (path.endsWith(".csv", ignoreCase = true) || path.endsWith(".xlsx", ignoreCase = true)) {
            path
        } else {
            "$path.$defaultExtension"
        }
    }

    private companion object {
        val operationsFileFilter = FilenameFilter { _, name ->
            name.endsWith(".csv", ignoreCase = true) || name.endsWith(".xlsx", ignoreCase = true)
        }
    }
}

private class DesktopMandatoryFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
) : MandatoryFileActions {
    override fun openImportPath(): String? =
        FileDialog(ownerFrame(), localization.text("Import mandatory templates"), FileDialog.LOAD)
            .apply {
                file = "*.csv;*.xlsx"
                filenameFilter = tabularFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")

    override fun saveExportPath(): String? =
        FileDialog(ownerFrame(), localization.text("Export mandatory templates"), FileDialog.SAVE)
            .apply {
                file = "mandatory.xlsx"
                filenameFilter = tabularFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")

    private fun ownerFrame(): Frame? = owner as? Frame
}

private class DesktopReportsFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
) : ReportsFileActions {
    override fun saveReportPath(extension: String): String? =
        FileDialog(owner as? Frame, localization.text("Export report"), FileDialog.SAVE)
            .apply {
                file = "report.$extension"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".$extension", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = extension)
}

private class DesktopSettingsFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
    private val ledger: String,
) : SettingsFileActions {
    override fun openBackupPath(): String? =
        FileDialog(owner as? Frame, localization.text("Restore full backup"), FileDialog.LOAD)
            .apply {
                file = "*.json;*.ledgera"
                filenameFilter = FilenameFilter { _, name -> backupExtensions.any { name.endsWith(".$it", ignoreCase = true) } }
                isVisible = true
            }
            // As it is: what the file holds decides, not its name.
            .run { file?.let { File(directory, it).absolutePath } }

    override fun saveBackupPath(protectedCopy: Boolean): String? {
        val extension = if (protectedCopy) "ledgera" else "json"
        return FileDialog(owner as? Frame, localization.text("Export full backup"), FileDialog.SAVE)
            .apply {
                file = "ledgera-backup.$extension"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".$extension", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = extension)
    }

    override fun saveRecoveryKey(text: String): String? {
        val path = FileDialog(owner as? Frame, localization.text("Save the recovery key"), FileDialog.SAVE)
            .apply {
                file = "ledgera-recovery-key.txt"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".txt", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = "txt") ?: return null
        if (DefaultDatabasePath.isLedgeraFolder(Path.of(path), Path.of(ledger))) throw RecoveryKeyPlaceException()
        File(path).writeText(text.replace("\n", System.lineSeparator()), Charsets.UTF_8)
        return path
    }

    override fun copyText(text: String): Boolean = runCatching {
        java.awt.Toolkit.getDefaultToolkit().systemClipboard
            .setContents(java.awt.datatransfer.StringSelection(text), null)
    }.isSuccess
}

private val backupExtensions = listOf("json", "ledgera")

private object DesktopImportFileSnapshotProvider : ImportFileSnapshotProvider {
    override fun snapshot(path: String): String? {
        val file = File(path)
        return if (file.isFile) "${file.length()}:${file.lastModified()}" else null
    }
}

private fun FileDialog.selectedPath(defaultExtension: String): String? {
    val selectedDirectory = directory ?: return null
    val selectedFile = file ?: return null
    val path = File(selectedDirectory, selectedFile).absolutePath
    return if (path.endsWith(".$defaultExtension", ignoreCase = true) ||
        path.endsWith(".csv", ignoreCase = true) || path.endsWith(".xlsx", ignoreCase = true) || path.endsWith(".pdf", ignoreCase = true)) {
        path
    } else {
        "$path.$defaultExtension"
    }
}

private val tabularFileFilter = FilenameFilter { _, name ->
    name.endsWith(".csv", ignoreCase = true) || name.endsWith(".xlsx", ignoreCase = true)
}

@Composable
private fun RefreshDpiAfterStartup(window: AwtWindow) {
    LaunchedEffect(window) {
        repeat(2) {
            delay(50)
            SwingUtilities.invokeLater {
                window.dispatchEvent(ComponentEvent(window, ComponentEvent.COMPONENT_RESIZED))
                window.invalidate()
                window.validate()
                window.repaint()
            }
        }
    }
}
