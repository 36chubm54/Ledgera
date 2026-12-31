package app.ledgera.runtime

import app.ledgera.localization.regionCurrency
import app.ledgera.theme.isPhoneWindow
import app.ledgera.theme.LocalFullScreenForms
import android.util.Log
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalConfiguration
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LocalizationCatalogs
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.lock.LockedLedgerScreen
import app.ledgera.profiles.LedgerView
import app.ledgera.profiles.OtherProfiles
import app.ledgera.resources.Res
import app.ledgera.settings.InitialSetupWizard
import app.ledgera.shell.AppShell
import app.ledgera.shell.LedgerBusyDialog
import app.ledgera.shell.SectionBar
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraTheme
import app.ledgera.ui.LaunchSplash
import app.ledgera.shell.DesktopSection
import app.ledgera.ui.ContrastingSystemBars
import app.ledgera.ui.LocalTouchHints
import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.TouchHints
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LedgeraAndroidApp(app: AndroidLedger) {
    val settings = app.settings
    var appearance by remember { mutableStateOf(settings.appearance) }
    var language by remember { mutableStateOf(settings.language) }
    var region by remember { mutableStateOf(settings.region.also { RegionFormatRuntime.regionCode = it }) }
    var catalogs by remember { mutableStateOf<LocalizationCatalogs?>(null) }
    LaunchedEffect(Unit) { catalogs = withContext(Dispatchers.Default) { loadCatalogs() } }
    val hostState by app.host.state.collectAsState()
    app.files.Connect()

    val hints = remember { TouchHints(settings.sparklineOpened) { settings.sparklineOpened = true } }
    val phone = LocalConfiguration.current.let { isPhoneWindow(it.screenWidthDp, it.screenHeightDp) }
    LedgeraTheme(appearance = appearance, phone = phone) {
        // The theme of the app may differ from that of the system.
        ContrastingSystemBars()
        // The surface also lies under the system bars; the content keeps clear of them.
        Surface(Modifier.fillMaxSize(), color = Ledgera.colors.page) {
            // Until the texts are there nothing is said in the wrong language.
            val loaded = catalogs ?: return@Surface
            CompositionLocalProvider(
                LocalAppLocalization provides AppLocalization(language, region, loaded),
                LocalTouchHints provides hints,
                LocalFullScreenForms provides phone,
            ) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    val view = hostState.view
                    if (view is LedgerView.Locked) {
                        val scope = rememberCoroutineScope()
                        val locked = remember(view) { app.locked(view, hostState.current, scope) }
                        CompositionLocalProvider(LocalViewOnly provides hostState.current.isArchived) {
                            LockedLedgerScreen(locked, others = { OtherProfiles(app.profiles) }) { onChosen ->
                                app.files.settings.openBackupPath(onChosen)
                            }
                        }
                        return@Box
                    }
                    if (view !is LedgerView.Open) {
                        LaunchSplash(
                            failed = view is LedgerView.Failed,
                            failure = if ((view as? LedgerView.Failed)?.tooNew == true) {
                                "This ledger was written by a newer version of Ledgera. Install the latest version to open it."
                            } else {
                                "The ledger database could not be opened"
                            },
                            actions = {
                                Spacer(Modifier.height(LedgeraSpacing.xl))
                                OtherProfiles(app.profiles, Modifier.widthIn(max = LedgeraDialogWidth.form))
                            },
                        )
                        return@Box
                    }
                    val ledger = view.ledger
                    val setupPending by ledger.setupPending.collectAsState()
                    val navigation by ledger.navigation.state.collectAsState()
                    val settled by ledger.settled.collectAsState()
                    val activity by ledger.activity.collectAsState()
                    var notice by remember(view) { mutableStateOf(view.notice) }
                    ledger.protection?.let { protection ->
                        val change by protection.change.collectAsState()
                        LaunchedEffect(change) { change?.let(app.host::changeProtection) }
                        LaunchedEffect(protection, settled) {
                            if (settled) protection.takeNotice()?.let { notice = it }
                        }
                        if (setupPending) LaunchedEffect(protection) { protection.look() }
                    }
                    val regions = remember(language) { regionOptions(language) }
                    val currency = remember(region) { regionCurrency(region) }
                    // An installation of an earlier version keeps a region taken from the language of the system.
                    val homeCurrency = remember(currency) { settings.homeRegion?.let(::regionCurrency) ?: currency }
                    val changeLanguage: (AppLanguage) -> Unit = {
                        settings.language = it
                        language = it
                    }
                    val changeRegion: (String) -> Unit = { chosen ->
                        val previous = region
                        settings.region = chosen
                        RegionFormatRuntime.regionCode = chosen
                        region = chosen
                        if (chosen != previous) ledger.onRegionChanged(previous)
                    }
                    val sectionBar = when {
                        !phone -> SectionBar.Side
                        // Over the keyboard it would take the little room that is left for the field.
                        WindowInsets.isImeVisible -> SectionBar.Hidden
                        else -> SectionBar.Bottom
                    }
                    BackHandler(enabled = navigation.canGoBack && !setupPending) { ledger.navigation.goBack() }
                    val shell by ledger.shell.state.collectAsState()
                    val onSettingsPage = phone && navigation.section == DesktopSection.Settings && !shell.settingsListOpen
                    BackHandler(enabled = onSettingsPage && !setupPending) { ledger.shell.openSettingsList() }
                    val kept = remember(ledger) { app.settings(hostState.current) }
                    var reserveDays by remember(ledger) { mutableStateOf(kept.distributionReserveDays()) }
                    // The system turns the Back button of a mouse or a keyboard into the gesture, but its
                    // Forward button only into a key.
                    val forwardButton = Modifier.onPreviewKeyEvent { event ->
                        val pressed = event.type == KeyEventType.KeyDown && event.key == Key.Forward && !setupPending
                        if (pressed) ledger.navigation.goForward()
                        pressed
                    }
                    val backgroundWork = app.background.work()
                    // What Android kept of one profile is not for the form of another.
                    key(hostState.current.id) {
                        AppShell(
                            ledger = ledger,
                            modifier = forwardButton,
                            distributionReserveDays = reserveDays,
                            onDistributionReserveDaysChange = {
                                kept.saveDistributionReserveDays(it)
                                reserveDays = it
                                ledger.distribution.updateAutoFreezeGraceDays(it)
                            },
                            appearance = appearance,
                            onAppearanceChange = {
                                settings.appearance = it
                                appearance = it
                            },
                            regionOptions = regions,
                            onLanguageChange = changeLanguage,
                            onRegionChange = changeRegion,
                            startupNotice = notice,
                            onStartupNoticeShown = { notice = null },
                            suggestedCurrency = homeCurrency,
                            sectionBar = sectionBar,
                            appBuild = app.build,
                            outOfSight = { !app.isVisible },
                            profiles = app.profiles,
                            backgroundWork = backgroundWork,
                            operationsFileActions = app.files.operations,
                            mandatoryFileActions = app.files.mandatory,
                            reportsFileActions = app.files.reports,
                            settingsFileActions = app.files.settings,
                        )
                        if (setupPending) {
                            InitialSetupWizard(
                                engine = ledger.engine,
                                suggestedCurrency = currency,
                                language = language,
                                region = region,
                                regionOptions = regions,
                                onLanguageChange = changeLanguage,
                                onRegionChange = changeRegion,
                                appearance = appearance,
                                onAppearanceChange = {
                                    settings.appearance = it
                                    appearance = it
                                },
                                syncViewModel = ledger.sync,
                                accountViewModel = ledger.account,
                                fileActions = app.files.settings,
                                canProtect = ledger.protection?.state?.collectAsState()?.value?.storeAvailable == true,
                            ) { protect ->
                                ledger.setupCompleted()
                                if (protect) {
                                    ledger.showProtection()
                                    ledger.protection?.enable()
                                }
                                notice = "Initial setup saved"
                            }
                        }
                    }
                    app.background.FirstQuestion(backgroundWork)
                    LedgerBusyDialog(activity)
                }
            }
        }
    }
}

internal suspend fun loadCatalogs(): LocalizationCatalogs = runCatching {
    buildLocalizationCatalogs(
        english = parseLocalizationCatalog(Res.readBytes("files/i18n/en.tsv")),
        russian = parseLocalizationCatalog(Res.readBytes("files/i18n/ru.tsv")),
        kazakh = parseLocalizationCatalog(Res.readBytes("files/i18n/kk.tsv")),
    ).also { it.warmUp() }
}.getOrElse { failure ->
    Log.e("Ledgera", "localization catalogs failed to load: ${failure::class.java.simpleName}")
    LocalizationCatalogs.Empty
}
