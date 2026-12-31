package app.ledgera


import app.ledgera.runtime.DesktopHomeRegion
import app.ledgera.localization.regionCurrency
import app.ledgera.ui.SaveTarget
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import app.ledgera.bridge.RustProfiles
import app.ledgera.profiles.DEFAULT_PROFILE_NAME
import app.ledgera.profiles.LedgerHost
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.LedgerView
import app.ledgera.profiles.OtherProfiles
import app.ledgera.profiles.ProfilesViewModel
import app.ledgera.runtime.DesktopLedgerOpener
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.LocalViewOnly
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPlacement
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import app.ledgera.bridge.RustUpdaterEngine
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
import app.ledgera.ui.LaunchSplash
import app.ledgera.reports.ReportsFileActions
import app.ledgera.shell.AppShell
import app.ledgera.shell.HandOver
import app.ledgera.shell.LedgerActivity
import app.ledgera.shell.LedgerBusyDialog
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
import app.ledgera.runtime.ReducedMotion
import app.ledgera.shell.LocalReducedMotion
import app.ledgera.theme.LedgeraTheme
import app.ledgera.theme.DesktopThemePreferences
import app.ledgera.resources.Res
import app.ledgera.runtime.ClassArchives
import app.ledgera.runtime.DefaultDatabasePath
import app.ledgera.runtime.StartupClassPreloader
import app.ledgera.runtime.DesktopInstallation
import app.ledgera.runtime.DesktopWindowIcons
import app.ledgera.runtime.DesktopShortcutTrace
import app.ledgera.runtime.DesktopSyncSettingsStore
import app.ledgera.runtime.LedgerProfileId
import app.ledgera.runtime.ProfileSettings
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
    // Installer shortcuts pass no arguments: the profiles are in the per-user data directory.
    val givenPath = args.asList().windowed(2, 1).firstOrNull { it.first() == "--db-path" }?.last()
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
    val running = remember { LedgeraApp(givenPath, trayModel) { exitProcess(1) } }
    val host = running.host
    LaunchedEffect(host) { host.start() }
    var onScreen by remember { mutableStateOf<LedgerOnScreen?>(null) }
    // The first-launch setup has nothing to keep running in the tray yet: the close button just quits.
    val trayContent = onScreen?.takeUnless { it.ledger.setupPending.collectAsState().value }
    var mainWindow by remember { mutableStateOf<Frame?>(null) }
    // Everything about the tray lives outside the window: a hidden window does not recompose.
    val updateViewModel by produceState<UpdateViewModel?>(null) {
        value = UpdateViewModel(RustUpdaterEngine.open(DesktopInstallation.app, running::updateFiles), DesktopInstallation.app)
    }
    LaunchedEffect(trayState.exiting) {
        if (!trayState.exiting) return@LaunchedEffect
        // Not while a ledger file is being rewritten or another profile opens.
        host.idle()
        val updates = updateViewModel?.takeIf { it.state.value.installRequested }
        val ledger = host.open?.ledger
        val localization = onScreen?.localization
        if (updates != null && ledger != null && localization != null) {
            when (ledger.handOver { updates.handOver(updateMessages(localization)) }) {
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
            ledger?.finishWork()
        }
        exitApplication()
    }
    LaunchedEffect(Unit) { for (request in activations) trayModel.show() }
    LaunchedEffect(trayState.shownVersion) {
        if (trayState.shownVersion > 0 && windowShown) mainWindow?.let(::bringToFront)
    }
    trayContent?.let { content -> TrayPresence(trayModel, trayState, content, host, updateViewModel) }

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
            val reducedMotion by produceState(false) { value = withContext(Dispatchers.IO) { ReducedMotion().isAsked() } }
            CompositionLocalProvider(LocalAppLocalization provides appLocalization, LocalReducedMotion provides reducedMotion) {
                Surface {
                val hostState by host.state.collectAsState()
                val current = hostState.current
                val homeRegion by produceState<String?>(null) { value = withContext(Dispatchers.IO) { DesktopHomeRegion().find() } }
                // No crossfade into the app: its first composition holds the UI thread, so a fade
                // never got a frame and only froze the splash longer.
                key(hostState.view) {
                    val view = hostState.view
                    // An early return@key here compiled into an illegal "<anonymous>" method name.
                    if (view is LedgerView.Locked) {
                        val scope = rememberCoroutineScope()
                        val locked = remember(view) {
                            LockedLedgerViewModel(
                                gate = running.opener.gate(current),
                                locked = view.door,
                                scope = scope,
                                dispatcher = Dispatchers.IO,
                                leavingSync = { replace -> running.opener.leavingSync(current, replace) },
                                onOpen = host::unlocked,
                            )
                        }
                        // The version works, only the key is missing: the previous one could not open the ledger either.
                        updateViewModel?.let { LaunchedEffect(it) { it.start() } }
                        CompositionLocalProvider(LocalViewOnly provides current.isArchived) {
                            LockedLedgerScreen(locked, others = { running.profiles?.let { OtherProfiles(it) } }) { onChosen ->
                                DesktopSettingsFileActions(window, appLocalization, current.ledger).openBackupPath(onChosen)
                            }
                        }
                    } else if (view !is LedgerView.Open) {
                        val failed = view as? LedgerView.Failed
                        LaunchSplash(
                            failed = failed != null,
                            failure = if (failed?.tooNew == true) {
                                "This ledger was written by a newer version of Ledgera. Install the latest version to open it."
                            } else {
                                "The ledger database could not be opened"
                            },
                            actions = {
                                running.profiles?.let {
                                    Spacer(Modifier.height(LedgeraSpacing.xl))
                                    OtherProfiles(it, Modifier.widthIn(max = LedgeraDialogWidth.form))
                                }
                            },
                        )
                    } else {
                    val ledger = view.ledger
                    val settings = remember(view) { running.opener.settings(current) }
                    var distributionReserveDays by remember(view) {
                        mutableStateOf(settings.distribution.loadAutoFreezeGraceDays())
                    }
                    LaunchedEffect(ledger) {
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
                    var startupNotice by remember { mutableStateOf(view.notice) }
                    ledger.protection?.let { protection ->
                        val change by protection.change.collectAsState()
                        // Not in this composition: leaving the window must not stop it half way.
                        LaunchedEffect(change) { change?.let(host::changeProtection) }
                        LaunchedEffect(settled) {
                            if (settled) protection.takeNotice()?.let { startupNotice = it }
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
                        val updated = localizationPreferences.copy(region = region, regionWasChosen = true)
                        applyLocaleSettings(updated)
                        localizationPreferences = updated
                        DesktopLocalizationPreferences.saveRegion(region)
                        if (!previousRegion.equals(region, ignoreCase = true)) {
                            ledger.onRegionChanged(previousRegion)
                        }
                    }
                    // The first start: amounts and dates look as in the country of this computer. A ledger that
                    // is already in use keeps the look it has.
                    if (setupPending && !localizationPreferences.regionWasChosen) {
                        LaunchedEffect(homeRegion) { homeRegion?.let(onRegionChange) }
                    }
                    val onAppearanceChange: (AppearanceSettings) -> Unit = { updated ->
                        appearance = updated
                        DesktopThemePreferences.save(updated)
                    }
                    val settingsFileActions = remember(window, appLocalization) {
                        DesktopSettingsFileActions(window, appLocalization, current.ledger)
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
                            settings.distribution.saveAutoFreezeGraceDays(days)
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
                        profiles = running.profiles,
                        suggestedCurrency = regionCurrency(homeRegion ?: localizationPreferences.region),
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

/** The tray icon with its menu, tooltip and notifications, while hiding to the tray is on. */
@Composable
private fun TrayPresence(
    model: WindowTrayModel,
    state: WindowTrayState,
    content: LedgerOnScreen,
    host: LedgerHost,
    updates: UpdateViewModel?,
) {
    val profiles by host.state.collectAsState()
    val payments by content.ledger.mandatory.pendingPayments.state.collectAsState()
    val waitingPayments = if (content.ledger.viewOnly) 0 else payments.waitingCount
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

                private fun add(command: TrayCommand) =
                    model.show(command.takeIf { takesInput() && !currentContent.ledger.viewOnly })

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
    val name = profiles.current.name.ifEmpty { text(DEFAULT_PROFILE_NAME) }.takeIf { profiles.several }
    val tooltip = (listOfNotNull(DesktopTray.APP_NAME, name) + trayTooltipLines(waitingPayments, sync.trayError()).map(text))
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
        waitingPayments = waitingPayments,
        paymentsRemindedOn = payments.remindedOn,
        replacedEdits = sync.conflictTotal.takeIf { sync.status != null },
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

/** What lives as long as the app does, whichever ledger is open. */
private class LedgeraApp(givenPath: String?, tray: WindowTrayModel, quit: () -> Unit) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val first = LedgerProfile(
        id = LedgerProfile.FIRST_ID,
        name = "",
        colour = "",
        ledger = givenPath ?: DefaultDatabasePath.resolve().toString(),
    )

    // A ledger given by --db-path is outside the list of profiles and has the settings of the first one.
    private val list = if (givenPath != null) null else {
        RustProfiles(
            Path.of(first.ledger).parent,
            installId = { ProfileSettings(LedgerProfileId.First).sync.installId() },
            deviceName = DesktopSyncSettingsStore::deviceName,
        )
    }
    val opener = DesktopLedgerOpener(
        profiles = { list?.list()?.profiles.orEmpty() },
        importFiles = DesktopImportFileSnapshotProvider,
        restorer = { profiles },
    )
    val host = LedgerHost(opener, list, first, scope, Dispatchers.IO, tray.state.map { it.hidden }, quit)
    val profiles: ProfilesViewModel? = list?.let { ProfilesViewModel(host, it, scope, Dispatchers.IO) }

    fun updateFiles(): Pair<List<Path>, List<Path>> {
        val open = host.state.value.current.ledger
        return list?.files(open) ?: (listOf(Path.of(open)) to emptyList())
    }
}

private class DesktopOperationsFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
) : OperationsFileActions {
    override fun openImportPath(onChosen: (path: String) -> Unit) {
        FileDialog(ownerFrame(), localization.text("Import operations"), FileDialog.LOAD)
            .apply {
                file = "*.csv;*.xlsx"
                filenameFilter = operationsFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")
            ?.let(onChosen)
    }

    override fun saveExportPath(onChosen: (SaveTarget) -> Unit) {
        FileDialog(ownerFrame(), localization.text("Export operations"), FileDialog.SAVE)
            .apply {
                file = "operations.xlsx"
                filenameFilter = operationsFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")
            ?.let { onChosen(SaveTarget(it)) }
    }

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
    override fun openImportPath(onChosen: (path: String) -> Unit) {
        FileDialog(ownerFrame(), localization.text("Import mandatory templates"), FileDialog.LOAD)
            .apply {
                file = "*.csv;*.xlsx"
                filenameFilter = tabularFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")
            ?.let(onChosen)
    }

    override fun saveExportPath(onChosen: (SaveTarget) -> Unit) {
        FileDialog(ownerFrame(), localization.text("Export mandatory templates"), FileDialog.SAVE)
            .apply {
                file = "mandatory.xlsx"
                filenameFilter = tabularFileFilter
                isVisible = true
            }
            .selectedPath(defaultExtension = "xlsx")
            ?.let { onChosen(SaveTarget(it)) }
    }

    private fun ownerFrame(): Frame? = owner as? Frame
}

private class DesktopReportsFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
) : ReportsFileActions {
    override fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit) {
        FileDialog(owner as? Frame, localization.text("Export report"), FileDialog.SAVE)
            .apply {
                file = "report.$extension"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".$extension", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = extension)
            ?.let { onChosen(SaveTarget(it)) }
    }
}

private class DesktopSettingsFileActions(
    private val owner: AwtWindow,
    private val localization: AppLocalization,
    private val ledger: String,
) : SettingsFileActions {
    override fun openBackupPath(onChosen: (path: String) -> Unit) {
        FileDialog(owner as? Frame, localization.text("Restore full backup"), FileDialog.LOAD)
            .apply {
                file = "*.json;*.ledgera"
                filenameFilter = FilenameFilter { _, name -> backupExtensions.any { name.endsWith(".$it", ignoreCase = true) } }
                isVisible = true
            }
            // As it is: what the file holds decides, not its name.
            .run { file?.let { File(directory, it).absolutePath } }
            ?.let(onChosen)
    }

    override fun saveBackupPath(protectedCopy: Boolean, onChosen: (SaveTarget) -> Unit) {
        val extension = if (protectedCopy) "ledgera" else "json"
        FileDialog(owner as? Frame, localization.text("Export full backup"), FileDialog.SAVE)
            .apply {
                file = "ledgera-backup.$extension"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".$extension", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = extension)
            ?.let { onChosen(SaveTarget(it)) }
    }

    override fun saveRecoveryKey(text: String, onResult: (Result<String>) -> Unit) {
        val path = FileDialog(owner as? Frame, localization.text("Save the recovery key"), FileDialog.SAVE)
            .apply {
                file = "ledgera-recovery-key.txt"
                filenameFilter = FilenameFilter { _, name -> name.endsWith(".txt", ignoreCase = true) }
                isVisible = true
            }
            .selectedPath(defaultExtension = "txt") ?: return
        onResult(
            runCatching {
                if (DefaultDatabasePath.isLedgeraFolder(Path.of(path), Path.of(ledger))) throw RecoveryKeyPlaceException()
                File(path).writeText(text.replace("\n", System.lineSeparator()), Charsets.UTF_8)
                path
            },
        )
    }

    override fun copySecret(text: String): Boolean = runCatching {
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
