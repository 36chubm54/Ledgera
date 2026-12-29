package app.ledgera.runtime

import app.ledgera.theme.LocalFullScreenForms
import android.util.Log
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LocalizationCatalogs
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.resources.Res
import app.ledgera.settings.InitialSetupWizard
import app.ledgera.shell.AppShell
import app.ledgera.shell.SectionBar
import app.ledgera.theme.LedgeraTheme
import app.ledgera.ui.LaunchSplash
import app.ledgera.ui.ContrastingSystemBars
import app.ledgera.ui.LocalTouchHints
import app.ledgera.ui.TouchHints
import java.util.Currency
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** From here on, a tablet or a phone on its side, the screens are laid out as on the desktop. */
private const val PHONE_MAX_WIDTH_DP = 600

/** Below this, a phone on its side, a dialog leaves no room for the keyboard. */
private const val FORM_DIALOG_MIN_HEIGHT_DP = 480

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LedgeraAndroidApp(app: AndroidLedger) {
    val settings = app.settings
    var appearance by remember { mutableStateOf(settings.appearance) }
    var language by remember { mutableStateOf(settings.language) }
    var region by remember { mutableStateOf(settings.region.also { RegionFormatRuntime.regionCode = it }) }
    var catalogs by remember { mutableStateOf<LocalizationCatalogs?>(null) }
    LaunchedEffect(Unit) { catalogs = withContext(Dispatchers.Default) { loadCatalogs() } }
    val state by app.state.collectAsState()
    app.files.Connect()

    val hints = remember { TouchHints(settings.sparklineOpened) { settings.sparklineOpened = true } }
    val phone = LocalConfiguration.current.screenWidthDp < PHONE_MAX_WIDTH_DP
    LedgeraTheme(appearance = appearance, phone = phone) {
        // The theme of the app may differ from that of the system.
        ContrastingSystemBars()
        // The surface also lies under the system bars; the content keeps clear of them.
        Surface(Modifier.fillMaxSize()) {
            // Until the texts are there nothing is said in the wrong language.
            val loaded = catalogs ?: return@Surface
            CompositionLocalProvider(
                LocalAppLocalization provides AppLocalization(language, region, loaded),
                LocalTouchHints provides hints,
                LocalFullScreenForms provides (phone || LocalConfiguration.current.screenHeightDp < FORM_DIALOG_MIN_HEIGHT_DP),
            ) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    val open = state as? AndroidLedgerState.Open
                    if (open == null) {
                        LaunchSplash(failed = state is AndroidLedgerState.Failed)
                        return@Box
                    }
                    val ledger = open.ledger
                    val setupPending by ledger.setupPending.collectAsState()
                    val navigation by ledger.navigation.state.collectAsState()
                    var notice by remember { mutableStateOf<String?>(null) }
                    val regions = remember(language) { regionOptions(language) }
                    val currency = remember(region) { regionCurrency(region) }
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
                    AppShell(
                        ledger = ledger,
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
                        suggestedCurrency = currency,
                        // Both need the Android Keystore.
                        syncAvailable = false,
                        sectionBar = sectionBar,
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
                            // Both need the Android Keystore.
                            syncViewModel = null,
                            accountViewModel = null,
                            fileActions = app.files.settings,
                        ) {
                            ledger.setupCompleted()
                            notice = "Initial setup saved"
                        }
                    }
                }
            }
        }
    }
}

private suspend fun loadCatalogs(): LocalizationCatalogs = runCatching {
    buildLocalizationCatalogs(
        english = parseLocalizationCatalog(Res.readBytes("files/i18n/en.tsv")),
        russian = parseLocalizationCatalog(Res.readBytes("files/i18n/ru.tsv")),
        kazakh = parseLocalizationCatalog(Res.readBytes("files/i18n/kk.tsv")),
    ).also { it.warmUp() }
}.getOrElse { failure ->
    Log.e("Ledgera", "localization catalogs failed to load: ${failure::class.java.simpleName}")
    LocalizationCatalogs.Empty
}

private fun regionCurrency(region: String): String? = runCatching {
    Currency.getInstance(Locale.Builder().setRegion(region).build()).currencyCode
}.getOrNull()
