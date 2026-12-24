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
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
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
import app.ledgera.bridge.RustUpdaterEngine
import app.ledgera.model.UpdateMessages
import app.ledgera.settings.InitialSetupWizard
import app.ledgera.analytics.AnalyticsViewModel
import app.ledgera.budget.BudgetViewModel
import app.ledgera.distribution.DesktopDistributionPreferences
import app.ledgera.distribution.DistributionViewModel
import app.ledgera.dashboard.DashboardViewModel
import app.ledgera.debts.DebtsViewModel
import app.ledgera.mandatory.MandatoryViewModel
import app.ledgera.mandatory.MandatoryFileActions
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.operations.OperationsViewModel
import app.ledgera.operations.OperationsFileActions
import app.ledgera.settings.AccountViewModel
import app.ledgera.settings.SettingsViewModel
import app.ledgera.settings.SettingsFileActions
import app.ledgera.settings.SyncViewModel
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
import app.ledgera.ui.ToastHost
import app.ledgera.reports.ReportsViewModel
import app.ledgera.reports.ReportsFileActions
import app.ledgera.shell.AppShell
import app.ledgera.shell.AppShellViewModel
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
import app.ledgera.runtime.DesktopTray
import app.ledgera.runtime.DesktopTraySettingsStore
import app.ledgera.runtime.TrayActions
import app.ledgera.runtime.TrayTexts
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
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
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
/** Pause after the first screen has loaded before the hidden tabs, sync and rates start. */
private const val DeferredStartupDelayMillis = 1_000L
private const val MinWindowHeight = 480
/** How often the tray looks for a new day and for the reminder hour. */
private const val TrayCheckMillis = 60_000L

/** What the tray needs from the open ledger. */
private class TrayContent(
    val mandatoryViewModel: MandatoryViewModel,
    val syncViewModel: SyncViewModel,
    val accountViewModel: AccountViewModel,
    val localization: AppLocalization,
)

private fun runApplication(args: Array<String>, activations: ReceiveChannel<Unit>) = application {
    val dbPath = args.asList().windowed(2, 1)
        .firstOrNull { it.first() == "--db-path" }
        ?.last()
        // Installer shortcuts pass no arguments: fall back to the per-user data directory.
        ?: DefaultDatabasePath.resolve().toString()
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
    // Set while a ledger is on screen; before that the close button just quits.
    var trayContent by remember { mutableStateOf<TrayContent?>(null) }
    var mainWindow by remember { mutableStateOf<Frame?>(null) }
    // Everything about the tray lives outside the window: a hidden window does not recompose.
    val updateViewModel by produceState<UpdateViewModel?>(null) {
        value = UpdateViewModel(RustUpdaterEngine.open(DesktopInstallation.app, listOf(Path.of(dbPath))), DesktopInstallation.app)
    }
    LaunchedEffect(trayState.exiting) {
        if (!trayState.exiting) return@LaunchedEffect
        val updates = updateViewModel?.takeIf { it.state.value.installRequested }
        val content = trayContent
        if (updates != null && content != null) {
            // Nothing may reach the ledger after its copy is made.
            // The cloud first: its polling would start it again, and it runs on top of local sync.
            content.accountViewModel.pauseForUpdate()
            content.syncViewModel.pauseForUpdate()
            if (!updates.handOver(updateMessages(content.localization))) {
                content.syncViewModel.start()
                content.accountViewModel.resumeAfterUpdate()
                trayModel.cancelExit()
                return@LaunchedEffect
            }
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
        onPreviewKeyEvent = shortcutRuntime::previewKeyEvent,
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
            mutableStateOf(DesktopDistributionPreferences.loadAutoFreezeGraceDays())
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
                    val engineOpening = rememberEngineOpening(dbPath)
                    // No crossfade into the app: its first composition holds the UI thread, so a fade
                    // never got a frame and only froze the splash longer.
                    key(engineOpening) {
                    val opening = engineOpening
                    // An early return@key here compiled into an illegal "<anonymous>" method name.
                    if (opening !is EngineOpening.Ready) {
                        if (opening is EngineOpening.TooNew) {
                            LaunchSplash(
                                failed = true,
                                failure = "This ledger was written by a newer version of Ledgera. Install the latest version to open it.",
                            )
                        } else {
                            LaunchSplash(failed = opening is EngineOpening.Failed)
                        }
                    } else {
                    val engine = opening.engine
                    val operationsViewModel = remember(engine) {
                        OperationsViewModel(
                            engine,
                            importFileSnapshotProvider = DesktopImportFileSnapshotProvider,
                        ).also { it.startStartupLoad() }
                    }
                    val debtsViewModel = remember(engine) { DebtsViewModel(engine) }
                    val mandatoryViewModel = remember(engine) {
                        MandatoryViewModel(
                            engine,
                            importFileSnapshotProvider = DesktopImportFileSnapshotProvider,
                        )
                    }
                    val reportsViewModel = remember(engine) { ReportsViewModel(engine) }
                    // Tabs hidden at startup load later (see startupSettled below), so the first
                    // screen does not share the engine and the CPU with four snapshots nobody sees yet.
                    val budgetViewModel = remember(engine) { BudgetViewModel(engine, loadOnStart = false) }
                    val analyticsViewModel = remember(engine) { AnalyticsViewModel(engine, loadOnStart = false) }
                    val distributionViewModel = remember(engine) {
                        DistributionViewModel(
                            engine,
                            autoFreezeGraceDays = distributionReserveDays,
                            loadOnStart = false,
                        )
                    }
                    val dashboardViewModel = remember(engine) { DashboardViewModel(engine, loadOnStart = false) }
                    val settingsViewModel = remember(engine) {
                        SettingsViewModel(
                            engine,
                            onCurrencyRefreshSuccess = {
                                operationsViewModel.refresh()
                                debtsViewModel.refresh()
                                mandatoryViewModel.refresh()
                                reportsViewModel.refreshLookups()
                                budgetViewModel.refresh()
                                analyticsViewModel.generate()
                                distributionViewModel.refresh()
                                dashboardViewModel.refresh()
                            },
                            onWalletProfileChanged = {
                                operationsViewModel.refresh()
                                debtsViewModel.refresh()
                                mandatoryViewModel.refresh()
                                reportsViewModel.refreshLookups()
                                dashboardViewModel.refresh()
                            },
                        )
                    }
                    val syncViewModel = remember(engine) {
                        app.ledgera.settings.SyncViewModel(
                            engine = engine,
                            store = app.ledgera.runtime.DesktopSyncSettingsStore,
                            deviceName = app.ledgera.runtime.DesktopSyncSettingsStore.deviceName(),
                            // Another device's changes landed in this ledger: reload every screen,
                            // keeping open dialogs, drafts and messages as the user left them.
                            onChangesReceived = {
                                operationsViewModel.reloadAfterSync()
                                debtsViewModel.reloadAfterSync()
                                mandatoryViewModel.reloadAfterSync()
                                reportsViewModel.refreshLookups()
                                budgetViewModel.reloadAfterSync()
                                analyticsViewModel.reloadAfterSync()
                                distributionViewModel.reloadAfterSync()
                                dashboardViewModel.refresh()
                                settingsViewModel.reloadAfterSync()
                            },
                            // A locked keyring may hold a thread for as long as its password dialog is open.
                            storeDispatcher = Dispatchers.IO,
                        )
                    }
                    val accountViewModel = remember(engine) {
                        app.ledgera.settings.AccountViewModel(
                            engine = engine,
                            store = app.ledgera.runtime.DesktopCloudSettingsStore,
                            host = syncViewModel,
                            storeDispatcher = Dispatchers.IO,
                        )
                    }
                    // True once the first screen has its data: background work waits for it.
                    var startupSettled by remember { mutableStateOf(false) }
                    LaunchedEffect(engine) {
                        operationsViewModel.state.first { !it.loading }
                        delay(DeferredStartupDelayMillis)
                        startupSettled = true
                        StartupClassPreloader.stop()
                        launch(Dispatchers.IO) { ClassArchives.refresh() }
                        dashboardViewModel.ensureLoaded()
                        budgetViewModel.ensureLoaded()
                        analyticsViewModel.ensureLoaded()
                        distributionViewModel.ensureLoaded()
                    }
                    if (startupSettled) {
                        LaunchedEffect(syncViewModel) {
                            syncViewModel.start()
                            accountViewModel.start()
                        }
                        // Seen working by now: an update that was just installed is confirmed.
                        updateViewModel?.let { LaunchedEffect(it) { it.start() } }
                    }
                    DisposableEffect(syncViewModel) {
                        onDispose {
                            accountViewModel.close()
                            syncViewModel.close()
                        }
                    }
                    val appShellViewModel = remember(engine) { AppShellViewModel(engine) }
                    var showInitialSetup by remember { mutableStateOf(opening.initialSetupPending) }
                    // Rates are fetched against the base currency, so the refresh waits until the
                    // first-launch setup has chosen it. A successful refresh reloads every screen,
                    // so it also waits for the first screen to settle.
                    if (!showInitialSetup && startupSettled) {
                        DisposableEffect(settingsViewModel) {
                            settingsViewModel.startCurrencyRefresh(autoUpdate = true, intervalMinutes = 60)
                            onDispose { settingsViewModel.stopCurrencyRefresh() }
                        }
                    }
                    // The first-launch setup has nothing to keep running in the tray yet.
                    if (!showInitialSetup) {
                        DisposableEffect(mandatoryViewModel, syncViewModel, accountViewModel, appLocalization) {
                            trayContent = TrayContent(mandatoryViewModel, syncViewModel, accountViewModel, appLocalization)
                            onDispose { trayContent = null }
                        }
                    }
                    DisposableEffect(dashboardViewModel) {
                        onDispose { dashboardViewModel.close() }
                    }
                    var startupNotice by remember { mutableStateOf<String?>(null) }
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
                            operationsViewModel.onRegionChanged(previousRegion)
                            debtsViewModel.onRegionChanged(previousRegion)
                            mandatoryViewModel.onRegionChanged(previousRegion)
                            reportsViewModel.onRegionChanged(previousRegion)
                            budgetViewModel.onRegionChanged(previousRegion)
                            analyticsViewModel.onRegionChanged(previousRegion)
                        }
                    }
                    val onAppearanceChange: (AppearanceSettings) -> Unit = { updated ->
                        appearance = updated
                        DesktopThemePreferences.save(updated)
                    }
                    val settingsFileActions = remember(window, appLocalization) {
                        DesktopSettingsFileActions(window, appLocalization)
                    }
                    ToastHost(
                        message = startupNotice,
                        onDismiss = { startupNotice = null },
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        Box(Modifier.fillMaxSize()) {
                            AppShell(
                            viewModel = appShellViewModel,
                            operationsViewModel = operationsViewModel,
                            debtsViewModel = debtsViewModel,
                            mandatoryViewModel = mandatoryViewModel,
                            settingsViewModel = settingsViewModel,
                            syncViewModel = syncViewModel,
                            accountViewModel = accountViewModel,
                            reportsViewModel = reportsViewModel,
                            budgetViewModel = budgetViewModel,
                            analyticsViewModel = analyticsViewModel,
                            distributionViewModel = distributionViewModel,
                            dashboardViewModel = dashboardViewModel,
                            appearance = appearance,
                            regionOptions = regionOptions,
                            onLanguageChange = onLanguageChange,
                            onRegionChange = onRegionChange,
                            onAppearanceChange = onAppearanceChange,
                            distributionReserveDays = distributionReserveDays,
                            onDistributionReserveDaysChange = { days ->
                                distributionReserveDays = days
                                DesktopDistributionPreferences.saveAutoFreezeGraceDays(days)
                                distributionViewModel.updateAutoFreezeGraceDays(days)
                            },
                            operationsFileActions = DesktopOperationsFileActions(window, appLocalization),
                            mandatoryFileActions = DesktopMandatoryFileActions(window, appLocalization),
                            reportsFileActions = DesktopReportsFileActions(window, appLocalization),
                            settingsFileActions = settingsFileActions,
                            shortcutTrace = DesktopShortcutTrace.sink(),
                            shortcutRuntime = shortcutRuntime,
                            trayModel = trayModel,
                            updateViewModel = updateViewModel,
                            )
                            if (showInitialSetup) {
                                InitialSetupWizard(
                                    engine = engine,
                                    suggestedCurrency = regionCurrency(localizationPreferences.region),
                                    language = localizationPreferences.language,
                                    region = localizationPreferences.region,
                                    regionOptions = regionOptions,
                                    onLanguageChange = onLanguageChange,
                                    onRegionChange = onRegionChange,
                                    appearance = appearance,
                                    onAppearanceChange = onAppearanceChange,
                                    syncViewModel = syncViewModel,
                                    fileActions = settingsFileActions,
                                    accountViewModel = accountViewModel,
                                ) {
                                    showInitialSetup = false
                                    startupNotice = "Initial setup saved"
                                    // Every screen loaded its first snapshot from the empty database
                                    // while this dialog was open; reload them so the base currency,
                                    // dashboard and wallet totals reflect the setup.
                                    settingsViewModel.refresh()
                                    operationsViewModel.refresh()
                                    debtsViewModel.refresh()
                                    mandatoryViewModel.refresh()
                                    reportsViewModel.refreshLookups()
                                    budgetViewModel.refresh()
                                    analyticsViewModel.generate()
                                    distributionViewModel.refresh()
                                    dashboardViewModel.refresh()
                                }
                            }
                        }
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
private fun TrayPresence(model: WindowTrayModel, state: WindowTrayState, content: TrayContent, updates: UpdateViewModel?) {
    val payments by content.mandatoryViewModel.pendingPayments.state.collectAsState()
    val sync by content.syncViewModel.state.collectAsState()
    val notices = remember { TrayNotices() }
    val currentContent by rememberUpdatedState(content)
    val tray = remember {
        DesktopTray(
            object : TrayActions {
                override fun open() = model.show()
                override fun addExpense() = model.show(TrayCommand.AddExpense)
                override fun addIncome() = model.show(TrayCommand.AddIncome)
                override fun sync() {
                    currentContent.syncViewModel.exchangeAll()
                }
                override fun exit() = model.requestExit()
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
            if (model.state.value.hidden) currentContent.mandatoryViewModel.pendingPayments.reloadOnNewDay()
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
    class Ready(val engine: RustEngineAdapter, val initialSetupPending: Boolean) : EngineOpening
}

/**
 * Opens the engine off the UI thread. The constructor loads the native library and normalizes tag
 * colours in the database: run inside composition it blocked the first frame, and a failure
 * crashed the whole window instead of showing an error.
 */
@Composable
private fun rememberEngineOpening(dbPath: String): EngineOpening =
    produceState<EngineOpening>(EngineOpening.Pending, dbPath) {
        value = withContext(Dispatchers.IO) {
            runCatching<EngineOpening> {
                File(dbPath).parentFile?.mkdirs()
                if (!RustUpdaterEngine.canOpenLedger(dbPath)) return@runCatching EngineOpening.TooNew
                val engine = RustEngineAdapter(dbPath)
                // The engine marks a ledger it creates; the mark stays until setup completes, so
                // closing the app during the first launch asks again next time.
                EngineOpening.Ready(engine, engine.initialSetupPending())
            }.getOrElse { failure ->
                // Seam log: the exception type only, never the message (it may carry the DB path).
                System.err.println("Ledgera: engine failed to open: ${failure::class.simpleName}")
                EngineOpening.Failed
            }.also { opening ->
                // The first start of an update that cannot open the ledger: the helper restores the old version.
                if (opening !is EngineOpening.Ready && runCatching { RustUpdaterEngine.reportFailedStart() }.getOrDefault(false)) {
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
) : SettingsFileActions {
    override fun openBackupPath(): String? =
        FileDialog(owner as? Frame, localization.text("Restore full backup"), FileDialog.LOAD)
            .apply {
                file = "*.json"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".json", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = "json")

    override fun saveBackupPath(): String? =
        FileDialog(owner as? Frame, localization.text("Export full backup"), FileDialog.SAVE)
            .apply {
                file = "ledgera-backup.json"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".json", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = "json")

    override fun saveRecoveryKey(text: String): String? {
        val path = FileDialog(owner as? Frame, localization.text("Save the recovery key"), FileDialog.SAVE)
            .apply {
                file = "ledgera-recovery-key.txt"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".txt", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = "txt") ?: return null
        File(path).writeText(text.replace("\n", System.lineSeparator()), Charsets.UTF_8)
        return path
    }

    override fun copyText(text: String): Boolean = runCatching {
        java.awt.Toolkit.getDefaultToolkit().systemClipboard
            .setContents(java.awt.datatransfer.StringSelection(text), null)
    }.isSuccess
}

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
