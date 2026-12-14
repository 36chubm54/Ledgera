package app.ledgera

import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.OutlinedTextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPlacement
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import app.ledgera.bridge.RustEngineAdapter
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
import app.ledgera.settings.SettingsViewModel
import app.ledgera.settings.SettingsFileActions
import app.ledgera.bridge.SettingsEngine
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.DesktopLocalizationPreferences
import app.ledgera.localization.DesktopLocalizationPreferencesValue
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.ui.EmptyState
import app.ledgera.ui.ToastHost
import app.ledgera.validation.MoneyValidation
import app.ledgera.reports.ReportsViewModel
import app.ledgera.reports.ReportsFileActions
import app.ledgera.shell.AppShell
import app.ledgera.shell.AppShellViewModel
import app.ledgera.shortcuts.ShortcutRuntime
import app.ledgera.theme.LedgeraTheme
import app.ledgera.theme.DesktopThemePreferences
import app.ledgera.resources.Res
import app.ledgera.runtime.DefaultDatabasePath
import app.ledgera.runtime.DesktopShortcutTrace
import java.awt.Window as AwtWindow
import java.awt.FileDialog
import java.awt.Frame
import java.awt.event.ComponentEvent
import java.io.File
import java.io.FilenameFilter
import java.util.Locale
import javax.swing.SwingUtilities
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

fun main(args: Array<String>) {
    val singleInstance = SingleInstanceSupport.acquire()
    if (singleInstance == null) {
        SingleInstanceSupport.requestActivation()
        return
    }

    singleInstance.use {
        runApplication(args)
    }
}

private fun applyLocaleSettings(preferences: DesktopLocalizationPreferencesValue) {
    RegionFormatRuntime.regionCode = preferences.region
    Locale.setDefault(Locale.forLanguageTag("${preferences.language.code}-${preferences.region}"))
}

private fun runApplication(args: Array<String>) = application {
    val dbPath = args.asList().windowed(2, 1)
        .firstOrNull { it.first() == "--db-path" }
        ?.last()
        // Installer shortcuts pass no arguments: fall back to the per-user data directory.
        ?: DefaultDatabasePath.resolve().toString()
    val windowState = rememberWindowState(placement = WindowPlacement.Maximized)
    val shortcutRuntime = remember { ShortcutRuntime() }

    Window(
        onCloseRequest = ::exitApplication,
        state = windowState,
        title = "Ledgera Beta.1",
        onPreviewKeyEvent = shortcutRuntime::previewKeyEvent,
    ) {
        RefreshDpiAfterStartup(window)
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
            catalogs = runCatching {
                buildLocalizationCatalogs(
                    english = parseLocalizationCatalog(Res.readBytes("files/i18n/en.tsv")),
                    russian = parseLocalizationCatalog(Res.readBytes("files/i18n/ru.tsv")),
                    kazakh = parseLocalizationCatalog(Res.readBytes("files/i18n/kk.tsv")),
                )
            }.getOrElse { failure ->
                // A single malformed row disables every translation; make that visible in the console.
                System.err.println("Ledgera: localization catalogs failed to load, falling back to English: ${failure.message}")
                app.ledgera.localization.LocalizationCatalogs.Empty
            }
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
            CompositionLocalProvider(LocalAppLocalization provides appLocalization) {
                Surface {
                if (dbPath.isNullOrBlank()) {
                    EmptyState("Start with --db-path <ledger.db>.")
                } else {
                    val opening = rememberEngineOpening(dbPath)
                    if (opening !is EngineOpening.Ready) {
                        EmptyState(
                            if (opening is EngineOpening.Failed) {
                                "The ledger database could not be opened"
                            } else {
                                "Opening the ledger…"
                            },
                        )
                        return@Surface
                    }
                    val engine = opening.engine
                    val newDatabase = opening.newDatabase
                    val operationsViewModel = remember(engine) {
                        OperationsViewModel(
                            engine,
                            importFileSnapshotProvider = DesktopImportFileSnapshotProvider,
                        )
                    }
                    val debtsViewModel = remember(engine) { DebtsViewModel(engine) }
                    val mandatoryViewModel = remember(engine) {
                        MandatoryViewModel(
                            engine,
                            importFileSnapshotProvider = DesktopImportFileSnapshotProvider,
                        )
                    }
                    val reportsViewModel = remember(engine) { ReportsViewModel(engine) }
                    val budgetViewModel = remember(engine) { BudgetViewModel(engine) }
                    val analyticsViewModel = remember(engine) { AnalyticsViewModel(engine) }
                    val distributionViewModel = remember(engine) {
                        DistributionViewModel(engine, autoFreezeGraceDays = distributionReserveDays)
                    }
                    val dashboardViewModel = remember(engine) { DashboardViewModel(engine) }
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
                            // Another device's changes landed in this ledger: reload every screen.
                            onChangesReceived = {
                                operationsViewModel.refresh()
                                debtsViewModel.refresh()
                                mandatoryViewModel.refresh()
                                reportsViewModel.refreshLookups()
                                budgetViewModel.refresh()
                                analyticsViewModel.generate()
                                distributionViewModel.refresh()
                                dashboardViewModel.refresh()
                                settingsViewModel.refresh()
                            },
                        )
                    }
                    DisposableEffect(syncViewModel) {
                        syncViewModel.start()
                        onDispose { syncViewModel.close() }
                    }
                    val appShellViewModel = remember(engine) { AppShellViewModel(engine) }
                    DisposableEffect(settingsViewModel) {
                        settingsViewModel.startCurrencyRefresh(autoUpdate = true, intervalMinutes = 60)
                        onDispose { settingsViewModel.stopCurrencyRefresh() }
                    }
                    DisposableEffect(dashboardViewModel) {
                        onDispose { dashboardViewModel.close() }
                    }
                    var showInitialBalanceDialog by remember { mutableStateOf(newDatabase) }
                    var startupNotice by remember { mutableStateOf<String?>(null) }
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
                            reportsViewModel = reportsViewModel,
                            budgetViewModel = budgetViewModel,
                            analyticsViewModel = analyticsViewModel,
                            distributionViewModel = distributionViewModel,
                            dashboardViewModel = dashboardViewModel,
                            appearance = appearance,
                            regionOptions = remember(localizationPreferences.language, localizationPreferences.region) {
                                DesktopLocalizationPreferences.regionOptions(
                                    localizationPreferences.language,
                                    localizationPreferences.region,
                                )
                            },
                            onLanguageChange = { language ->
                                val updated = localizationPreferences.copy(language = language)
                                applyLocaleSettings(updated)
                                localizationPreferences = updated
                                DesktopLocalizationPreferences.saveLanguage(language)
                            },
                            onRegionChange = { region ->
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
                            },
                            onAppearanceChange = { updated ->
                                appearance = updated
                                DesktopThemePreferences.save(updated)
                            },
                            distributionReserveDays = distributionReserveDays,
                            onDistributionReserveDaysChange = { days ->
                                distributionReserveDays = days
                                DesktopDistributionPreferences.saveAutoFreezeGraceDays(days)
                                distributionViewModel.updateAutoFreezeGraceDays(days)
                            },
                            operationsFileActions = DesktopOperationsFileActions(window, appLocalization),
                            mandatoryFileActions = DesktopMandatoryFileActions(window, appLocalization),
                            reportsFileActions = DesktopReportsFileActions(window, appLocalization),
                            settingsFileActions = DesktopSettingsFileActions(window, appLocalization),
                            shortcutTrace = DesktopShortcutTrace.sink(),
                            shortcutRuntime = shortcutRuntime,
                            )
                            if (showInitialBalanceDialog) {
                                InitialBalanceDialog(engine) {
                                    showInitialBalanceDialog = false
                                    startupNotice = "Initial balance saved"
                                    // Every screen loaded its first snapshot from the empty database
                                    // while this dialog was open; reload them so the dashboard and
                                    // wallet totals include the starting balance.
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

private sealed interface EngineOpening {
    data object Pending : EngineOpening
    data object Failed : EngineOpening
    class Ready(val engine: RustEngineAdapter, val newDatabase: Boolean) : EngineOpening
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
            runCatching {
                val file = File(dbPath)
                file.parentFile?.mkdirs()
                // Checked before the engine creates the file.
                val newDatabase = !file.exists()
                EngineOpening.Ready(RustEngineAdapter(dbPath), newDatabase)
            }.getOrElse { failure ->
                // Seam log: the exception type only, never the message (it may carry the DB path).
                System.err.println("Ledgera: engine failed to open: ${failure::class.simpleName}")
                EngineOpening.Failed
            }
        }
    }.value

@Composable
private fun InitialBalanceDialog(engine: SettingsEngine, onCompleted: () -> Unit) {
    val localization = LocalAppLocalization.current
    // The catalog may still be loading when the dialog first composes, so the default name
    // follows the current translation until the user types their own.
    var customName by remember { mutableStateOf<String?>(null) }
    val name = customName ?: localization.text("Main Wallet")
    var value by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var submitting by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = {},
        title = { LText("Initial system wallet balance") },
        text = {
            Column {
                LText("Enter the starting balance for the system wallet.")
                OutlinedTextField(
                    value = name,
                    onValueChange = { customName = it; error = null },
                    label = { LText("Wallet name") },
                    singleLine = true,
                    isError = error != null && name.trim().isEmpty(),
                )
                OutlinedTextField(
                    value = value,
                    onValueChange = { value = it; error = null },
                    label = { LText("Balance") },
                    singleLine = true,
                    isError = error != null,
                    supportingText = { error?.let { LErrorText(it) } },
                )
            }
        },
        confirmButton = {
            Button(
                enabled = !submitting,
                onClick = {
                    if (name.trim().isEmpty()) {
                        error = "Enter a wallet name"
                        return@Button
                    }
                    if (!MoneyValidation.isNonNegativeMoneyAmount(value)) {
                        error = "Enter a valid non-negative number"
                        return@Button
                    }
                    val canonicalValue = MoneyValidation.normalizeDecimalText(value).removePrefix("+")
                    submitting = true
                    scope.launch {
                        runCatching { engine.setSystemWalletDetails(name.trim(), canonicalValue) }
                            .onSuccess { onCompleted() }
                            .onFailure { failure ->
                                submitting = false
                                error = failure.message ?: "Unable to save balance"
                            }
                    }
                },
            ) { LText("Continue") }
        },
    )
}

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
