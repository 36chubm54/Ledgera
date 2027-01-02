package app.ledgera.settings

import app.ledgera.ui.Expanding
import app.ledgera.ui.Caption
import app.ledgera.ui.SecretKeyboard
import app.ledgera.ui.SectionCard
import app.ledgera.model.AutomaticBackup
import app.ledgera.ui.rememberEditedEntry
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.LocalTextStyle
import app.ledgera.ui.LedgerTextField
import app.ledgera.ui.isMissingInput
import app.ledgera.ui.FormProblem
import app.ledgera.ui.DestructiveTextButton
import app.ledgera.ui.CheckRow
import app.ledgera.ui.SwitchLine
import app.ledgera.theme.LocalFullScreenForms
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.selectable
import app.ledgera.ui.SplitRow
import app.ledgera.ui.SaveTarget
import app.ledgera.ui.formMaxHeight
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.FormDialog
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.AdaptiveRow
import app.ledgera.localization.regionAmount
import app.ledgera.localization.regionNumber

import app.ledgera.distribution.DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS
import app.ledgera.distribution.MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS
import app.ledgera.localization.LText
import app.ledgera.lock.ProtectionViewModel
import app.ledgera.localization.systemDisplayName
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LedgeraCard
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.Switch
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.ledgera.model.AuditFinding
import app.ledgera.model.AuditSummary
import app.ledgera.model.CreateWalletRequest
import app.ledgera.model.CurrencyRate
import app.ledgera.model.CurrencyProviderDefinition
import app.ledgera.model.CurrencyProviderDefinitionRequest
import app.ledgera.model.CurrencyProviderSettingRequest
import app.ledgera.model.CurrencyProviderTestRequest
import app.ledgera.model.WalletSettingsItem
import app.ledgera.model.UpdateWalletProfileRequest
import app.ledgera.theme.AppearanceSettings
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.RegionOption
import app.ledgera.model.AppBuild
import app.ledgera.theme.localizedLabel
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.ui.LedgerDateField
import app.ledgera.profiles.ProfilesSection
import app.ledgera.profiles.ProfilesViewModel
import app.ledgera.ui.LocalViewOnly
import app.ledgera.ui.WalletBadge
import app.ledgera.ui.WalletIconKeys
import app.ledgera.ui.WhenEditable
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.FormField
import app.ledgera.ui.formProperties
import app.ledgera.ui.openFormProperties
import app.ledgera.ui.rememberOpenForm
import app.ledgera.ui.toComposeTagColor
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.DateValidation
import app.ledgera.validation.RateValidation
import app.ledgera.validation.currentLedgerDate

interface SettingsFileActions {
    /** Asks for a file; without one [onChosen] is not called. On Android the answer comes later. */
    fun openBackupPath(onChosen: (path: String) -> Unit)
    /** [protectedCopy] decides the extension: `.ledgera` or `.json`. */
    fun saveBackupPath(protectedCopy: Boolean, onChosen: (SaveTarget) -> Unit)
    /**
     * Asks where to save the recovery key and writes [text] there. [onResult] gets the place as the person
     * knows it, or what went wrong: [RecoveryKeyPlaceException] for a folder of Ledgera itself. Cancelled, it
     * is not called. No default here and below: a platform without them would have buttons that do nothing.
     */
    fun saveRecoveryKey(text: String, onResult: (Result<String>) -> Unit)
    /** Puts a secret on the clipboard; false when that failed. */
    fun copySecret(text: String): Boolean
}

/** Next to the ledger the key would protect nothing. */
class RecoveryKeyPlaceException : Exception("This folder holds Ledgera's own data. Save the key somewhere else, best not on this device")

@Composable
fun SettingsScreen(
    viewModel: SettingsViewModel,
    page: SettingsPage,
    onPageChange: (SettingsPage) -> Unit,
    pageScroll: SettingsPageScroll,
    appearance: AppearanceSettings = AppearanceSettings(),
    onAppearanceChange: (AppearanceSettings) -> Unit,
    distributionReserveDays: Int = DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
    onDistributionReserveDaysChange: (Int) -> Unit,
    regionOptions: List<RegionOption> = emptyList(),
    onLanguageChange: (AppLanguage) -> Unit,
    onRegionChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    fileActions: SettingsFileActions,
    syncViewModel: SyncViewModel? = null,
    /** Null where there is no tray to hide to. */
    hideOnClose: Boolean? = null,
    onHideOnCloseChange: (Boolean) -> Unit = {},
    backgroundWork: BackgroundWork? = null,
    updateViewModel: UpdateViewModel? = null,
    onInstallUpdate: () -> Unit = {},
    accountViewModel: AccountViewModel? = null,
    protectionViewModel: ProtectionViewModel? = null,
    profiles: ProfilesViewModel? = null,
    /** Something typed anywhere in the app that switching the profile would lose. */
    unsavedInput: () -> Boolean = { false },
    appBuild: AppBuild? = null,
    /** On a phone: the list of pages is shown instead of [page]. */
    listOpen: Boolean = false,
) {
    val state by viewModel.state.collectAsState()
    val localization = LocalAppLocalization.current
    var showCreateWalletDialog by rememberSaveable { mutableStateOf(false) }
    var showCurrencyRateDialog by rememberSaveable { mutableStateOf(false) }
    var showCurrencyRateHistory by remember { mutableStateOf(false) }
    val editedRate = rememberEditedEntry(CurrencyRate::id)
    var editingCurrencyRate by editedRate
    var walletPendingDelete by remember { mutableStateOf<WalletSettingsItem?>(null) }
    val editedWallet = rememberEditedEntry(WalletSettingsItem::id)
    var walletPendingEdit by editedWallet
    var showAuditReport by remember { mutableStateOf(false) }
    var showBackupExport by remember { mutableStateOf(false) }
    var showProviderDialog by rememberSaveable { mutableStateOf(false) }
    val editedProvider = rememberEditedEntry(CurrencyProviderDefinition::providerId)
    var editingProvider by editedProvider
    var showExchangeRateCredentialDialog by remember { mutableStateOf(false) }
    var credentialProvider by remember { mutableStateOf<CurrencyProviderDefinition?>(null) }
    val shortcutController = app.ledgera.shortcuts.LocalShortcutController.current
    val dialogOpen = showCreateWalletDialog || showCurrencyRateDialog || showCurrencyRateHistory || editingCurrencyRate != null ||
        walletPendingDelete != null || walletPendingEdit != null || showAuditReport || showProviderDialog || editingProvider != null ||
        showExchangeRateCredentialDialog || credentialProvider != null || state.backupPreview != null ||
        state.protectedBackup != null || showBackupExport
    DisposableEffect(dialogOpen) {
        if (dialogOpen) shortcutController.openModal()
        onDispose { if (dialogOpen) shortcutController.closeModal() }
    }

    LaunchedEffect(Unit) {
        // The data is LedgerRefresh's business; a message from the last visit is not shown again.
        viewModel.clearFeedback()
    }
    // After Android ended the app a form is there again before what it is about has been read.
    val settingsRead = state.wallets.isNotEmpty() || !state.loading
    LaunchedEffect(settingsRead) {
        if (!settingsRead) return@LaunchedEffect
        val rateGone = !editedRate.findIn(state.currencyRates)
        val providerGone = !editedProvider.findIn(state.currencyProviderDefinitions)
        if (rateGone) showCurrencyRateDialog = false
        if (providerGone) showProviderDialog = false
        if (!editedWallet.findIn(state.wallets) || rateGone || providerGone) viewModel.reportEntryGone()
    }
    LaunchedEffect(showCreateWalletDialog, state.notice) {
        if (showCreateWalletDialog && state.notice?.startsWith("Wallet created") == true) {
            showCreateWalletDialog = false
        }
    }
    LaunchedEffect(showCurrencyRateDialog, state.notice) {
        if (showCurrencyRateDialog && state.notice?.startsWith("Currency rate saved") == true) {
            showCurrencyRateDialog = false
            editingCurrencyRate = null
        }
    }
    LaunchedEffect(walletPendingDelete, state.notice) {
        if (
            walletPendingDelete != null &&
            (state.notice?.startsWith("Wallet deleted") == true ||
                state.notice?.startsWith("Wallet deactivated") == true)
        ) {
            walletPendingDelete = null
        }
    }
    LaunchedEffect(walletPendingEdit, state.notice) {
        if (walletPendingEdit != null && state.notice?.startsWith("Wallet profile saved") == true) {
            walletPendingEdit = null
        }
    }
    LaunchedEffect(state.notice) {
        if (state.notice?.startsWith("Provider saved") == true) {
            showProviderDialog = false
            editingProvider = null
        }
        if (state.notice == "Credential saved") {
            showExchangeRateCredentialDialog = false
            credentialProvider = null
        }
    }

    val syncBadge = syncViewModel?.let { syncPageBadge(it.state.collectAsState().value) }
    val keyWarning = protectionViewModel?.keyMatch?.collectAsState()?.value?.warning != null
    val protection = protectionViewModel?.state?.collectAsState()?.value
    // Also for the mark on the page list: the reminder is there before the page is open.
    protectionViewModel?.let {
        LaunchedEffect(it) { it.look() }
        OneRecoveryKeyDialog(it)
    }
    SettingsPagesLayout(
        page = page,
        onPageChange = onPageChange,
        scroll = pageScroll,
        badges = buildMap {
            if (keyWarning) put(SettingsPage.Sync, "!") else syncBadge?.let { put(SettingsPage.Sync, it) }
            if (protection != null && (protection.reminder || protection.keyFileLost || protection.error != null || keyWarning)) put(SettingsPage.Data, "!")
        },
        modifier = modifier,
        listOpen = listOpen,
        summaries = mapOf(
            SettingsPage.General to listOf(
                localization.language.nativeName,
                regionOptions.firstOrNull { it.code == localization.region }?.displayName ?: localization.region,
            ).joinToString(" · "),
            SettingsPage.Appearance to "${appearance.mode.localizedLabel(localization)} · ${localization.text(appearance.theme.label)}",
            SettingsPage.Wallets to localization.text("Active wallets: ${state.wallets.count { it.active }}"),
            SettingsPage.Currencies to localization.text("Base currency: ${state.baseCurrency}"),
            SettingsPage.Sync to localization.text(if (syncViewModel?.state?.collectAsState()?.value?.enabled == true) "On" else "Off"),
            SettingsPage.Data to localization.text("Encryption, backups and the audit"),
            SettingsPage.About to appBuild?.let { localization.text("Version ${it.version}") }.orEmpty(),
        ).filterValues { it.isNotEmpty() },
    ) { shown ->
        when (shown) {
            SettingsPage.About -> {
                AboutSection(appBuild)
                updateViewModel?.let { UpdateSection(it, onInstall = onInstallUpdate) }
            }
            SettingsPage.General -> {
                LocalizationSection(
                    language = localization.language,
                    region = localization.region,
                    regionOptions = regionOptions,
                    onLanguageChange = onLanguageChange,
                    onRegionChange = onRegionChange,
                )
                profiles?.let { ProfilesSection(it, unsavedInput) }
                hideOnClose?.let { TraySection(hideOnClose = it, onHideOnCloseChange = onHideOnCloseChange) }
                backgroundWork?.let { BackgroundWorkSection(it) }
                WhenEditable {
                    DistributionReserveSection(
                        reserveDays = distributionReserveDays,
                        onReserveDaysChange = onDistributionReserveDaysChange,
                    )
                }
            }
            SettingsPage.Appearance -> {
                AppearanceSection(appearance = appearance, onAppearanceChange = onAppearanceChange)
            }
            SettingsPage.Wallets -> {
                WalletsSection(
                    wallets = state.wallets,
                    loading = state.loading,
                    onAddWallet = {
                        viewModel.clearFeedback()
                        showCreateWalletDialog = true
                    },
                    onDeleteWallet = { wallet ->
                        viewModel.clearFeedback()
                        walletPendingDelete = wallet
                    },
                    onEditWallet = { wallet ->
                        viewModel.clearFeedback()
                        walletPendingEdit = wallet
                    },
                )
            }
            SettingsPage.Currencies -> {
                CurrencySection(
                    baseCurrency = state.baseCurrency,
                    currencies = state.supportedCurrencies,
                    rates = state.currencyRates,
                    refreshStatus = state.currencyRefreshStatus,
                    providerStatuses = state.currencyProviderStatuses,
                    loading = state.loading,
                    error = state.error,
                    onAddRate = { viewModel.clearFeedback(); editingCurrencyRate = null; showCurrencyRateDialog = true },
                    onUpdateRate = { rate ->
                        viewModel.clearFeedback()
                        editingCurrencyRate = rate
                        showCurrencyRateDialog = true
                    },
                    onDeleteRate = viewModel::deleteCurrencyRate,
                    onSetBase = viewModel::setBaseCurrency,
                    onRefresh = viewModel::refreshCurrencyRates,
                    onShowHistory = { showCurrencyRateHistory = true },
                )
                WhenEditable {
                    OnlineProvidersSection(
                        definitions = state.currencyProviderDefinitions,
                        statuses = state.currencyProviderStatuses,
                        settings = state.currencyProviderSettings,
                        credentialStatuses = state.currencyProviderCredentialStatuses,
                        exchangeRateCredentialStatus = state.exchangeRateCredentialStatus,
                        loading = state.loading || state.currencyProviderUpdating,
                        onAdd = { viewModel.clearFeedback(); editingProvider = null; showProviderDialog = true },
                        onEdit = { provider -> viewModel.clearFeedback(); editingProvider = provider; showProviderDialog = true },
                        onDelete = viewModel::deleteCurrencyProvider,
                        onConfigureExchangeRate = { viewModel.clearFeedback(); showExchangeRateCredentialDialog = true },
                        onConfigureCredential = { provider ->
                            viewModel.clearFeedback()
                            credentialProvider = provider
                        },
                        onSetMode = { provider, mode ->
                            viewModel.setCurrencyProviderMode(
                                CurrencyProviderSettingRequest(
                                    providerId = provider.providerId,
                                    mode = mode,
                                    primaryEnabled = mode == "primary",
                                    fallbackEnabled = mode == "fallback",
                                    credentialStatus = state.currencyProviderCredentialStatuses[provider.providerId]
                                        .toProviderCredentialStatus(),
                                )
                            )
                        },
                        onSetBuiltinMode = { providerId, mode ->
                            viewModel.setCurrencyProviderMode(
                                CurrencyProviderSettingRequest(
                                    providerId = providerId,
                                    mode = mode,
                                    primaryEnabled = mode == "primary",
                                    fallbackEnabled = mode == "fallback",
                                    credentialStatus = state.currencyProviderCredentialStatuses[providerId]
                                        .toProviderCredentialStatus(),
                                )
                            )
                        },
                        onTest = { provider ->
                            viewModel.testCurrencyProvider(
                                CurrencyProviderTestRequest(
                                    providerId = provider.providerId,
                                    baseCurrency = state.baseCurrency,
                                    effectiveDate = currentSettingsDate(),
                                    testedAt = currentSettingsDate(),
                                )
                            )
                        },
                    )
                }
            }
            SettingsPage.Sync -> {
                if (LocalViewOnly.current) {
                    LText(
                        "A profile in the archive does not sync. When it returns, it catches up with the other devices.",
                        color = Ledgera.colors.muted,
                    )
                } else {
                    accountViewModel?.let { AccountSection(it, fileActions, protectionViewModel) }
                    syncViewModel?.let { SyncSection(it) }
                }
            }
            SettingsPage.Data -> {
                protectionViewModel?.let { ProtectionSection(it, fileActions) }
                BackupSection(
                    loading = state.loading,
                    onRestore = { fileActions.openBackupPath { viewModel.previewBackup(it) } },
                    onExport = { viewModel.clearFeedback(); showBackupExport = true },
                )
                LaunchedEffect(Unit) { viewModel.readAutomaticBackups() }
                AutomaticBackupsSection(
                    copies = state.automaticBackups,
                    loading = state.loading,
                    onRestore = { viewModel.previewBackup(it.path) },
                    onSave = { copy ->
                        fileActions.saveBackupPath(copy.protected) { target -> viewModel.saveAutomaticBackup(copy, target) }
                    },
                )
                AuditSection(
                    running = state.auditRunning,
                    summary = state.auditSummary,
                    hasFindings = state.auditFindings.isNotEmpty(),
                    onRunAudit = {
                        viewModel.clearFeedback()
                        viewModel.runAudit()
                    },
                    onViewReport = { showAuditReport = true },
                )
            }
        }
    }

    if (showCreateWalletDialog && settingsRead) {
        CreateWalletDialog(
            baseCurrency = state.baseCurrency,
            supportedCurrencies = state.supportedCurrencies,
            engineError = state.error,
            submitting = state.loading,
            onSubmit = viewModel::createWallet,
            onCancel = { showCreateWalletDialog = false },
            colorPalette = state.walletColorPalette,
            iconCatalog = state.walletIconCatalog,
        )
    }
    // The wallets as they are now: another device may change or delete the one in the window.
    val walletInWindow = (walletPendingEdit ?: walletPendingDelete)
        ?.let { opened -> state.wallets.firstOrNull { it.id == opened.id } }
    LaunchedEffect(walletPendingEdit, walletPendingDelete, state.wallets, state.loading) {
        // While a deletion of this device is on its way, its own notice closes the window.
        if ((walletPendingEdit != null || walletPendingDelete != null) && walletInWindow == null && !state.loading &&
            state.notice?.startsWith("Wallet deleted") != true && state.notice?.startsWith("Wallet deactivated") != true
        ) {
            walletPendingEdit = null
            walletPendingDelete = null
            viewModel.reportEntryGone()
        }
    }
    walletPendingEdit?.let { opened ->
        WalletProfileDialog(
            wallet = walletInWindow ?: opened,
            colorPalette = state.walletColorPalette,
            iconCatalog = state.walletIconCatalog,
            engineError = state.error,
            submitting = state.loading,
            onSave = viewModel::updateWalletProfile,
            onCancel = { walletPendingEdit = null },
        )
    }
    if (showCurrencyRateDialog && settingsRead && !editedRate.waiting) {
        CurrencyRateDialog(
            baseCurrency = state.baseCurrency,
            existingRate = editingCurrencyRate,
            existingRates = state.currencyRates,
            error = state.error,
            submitting = state.loading,
            onSave = { base, currency, rate, date, source -> viewModel.saveCurrencyRate(base, currency, rate, date, source) },
            onCancel = { showCurrencyRateDialog = false; editingCurrencyRate = null },
        )
    }
    if (showCurrencyRateHistory) {
        CurrencyRateHistoryDialog(
            rates = state.currencyRates,
            loading = state.loading,
            error = state.error,
            onUpdate = { rate ->
                viewModel.clearFeedback()
                editingCurrencyRate = rate
                showCurrencyRateHistory = false
                showCurrencyRateDialog = true
            },
            onDelete = viewModel::deleteCurrencyRate,
            onClose = { showCurrencyRateHistory = false },
        )
    }
    if (showProviderDialog && settingsRead && !editedProvider.waiting) {
        CustomProviderDialog(
            baseCurrency = state.baseCurrency,
            existingProvider = editingProvider,
            loading = state.loading,
            error = state.error,
            check = state.providerDefinitionCheck,
            onCheck = viewModel::checkCurrencyProvider,
            onSave = { request -> viewModel.saveCurrencyProvider(request) },
            onCancel = { showProviderDialog = false; editingProvider = null },
        )
    }
    if (showExchangeRateCredentialDialog) {
        ExchangeRateCredentialDialog(
            status = state.exchangeRateCredentialStatus,
            loading = state.loading,
            error = state.error,
            onSave = { secret ->
                viewModel.saveCurrencyProviderCredential("exchange_rate", secret)
            },
            onCancel = { showExchangeRateCredentialDialog = false },
        )
    }
    credentialProvider?.let { provider ->
        ExchangeRateCredentialDialog(
            status = state.currencyProviderCredentialStatuses[provider.providerId] ?: "Missing",
            loading = state.loading,
            error = state.error,
            title = "${provider.displayName} API key",
            onSave = { secret -> viewModel.saveCurrencyProviderCredential(provider.providerId, secret) },
            onCancel = { credentialProvider = null },
        )
    }
    walletPendingDelete?.let { wallet ->
        DeleteWalletConfirmDialog(
            wallet = walletInWindow ?: wallet,
            engineError = state.error,
            submitting = state.loading,
            onConfirm = { viewModel.deleteWallet(wallet.id) },
            onCancel = { walletPendingDelete = null },
        )
    }
    if (showAuditReport) {
        AuditReportDialog(
            findings = state.auditFindings,
            onClose = { showAuditReport = false },
        )
    }
    if (showBackupExport) {
        BackupExportDialog(
            encrypted = protection?.encrypted == true,
            onExport = { password ->
                fileActions.saveBackupPath(protectedCopy = password != null) { target ->
                    showBackupExport = false
                    viewModel.exportBackup(target, password)
                }
            },
            onCancel = { showBackupExport = false },
        )
    }
    state.protectedBackup?.let { path ->
        BackupSecretDialog(
            busy = state.loading,
            error = state.backupSecretError ?: state.error,
            onSubmit = { viewModel.previewBackup(path, it) },
            onCancel = viewModel::cancelBackupPreview,
        )
    }
    state.backupPreview?.let { preview ->
        AlertDialog(
            onDismissRequest = viewModel::cancelBackupPreview,
            title = { LText("Restore backup?") },
            text = {
                Column(
                    Modifier.verticalScroll(rememberScrollState()).formKeyboardNavigation(
                        viewModel::cancelBackupPreview,
                        { if (!state.loading) viewModel.restoreBackup() },
                    ),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    LText("Current wallets, operations, debts, mandatory templates, tags, budgets, and Distribution will be replaced.")
                    if (preview.syncedDevices > 0) {
                        // A restore re-creates every row: paired devices delete their copies,
                        // including entries made there after this backup.
                        LText(
                            "This ledger syncs with other devices: their data will be replaced too, and entries added there after this backup will be deleted.",
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                    LText("Operations: ${preview.recordRows} · Assets: ${preview.assetRows} · Snapshots: ${preview.assetSnapshotRows} · Goals: ${preview.goalRows} · Distribution: ${preview.distributionRows} · Rates: ${preview.currencyRateRows}")
                    FormErrors(state.error)
                }
            },
            confirmButton = {
                Button(onClick = viewModel::restoreBackup, enabled = !state.loading) { LText("Restore") }
            },
            dismissButton = { TextButton(onClick = viewModel::cancelBackupPreview) { LText("Cancel") } },
        )
    }
}

@Composable
internal fun LocalizationSection(
    language: AppLanguage,
    region: String,
    regionOptions: List<RegionOption>,
    onLanguageChange: (AppLanguage) -> Unit,
    onRegionChange: (String) -> Unit,
) {
    var languageMenuExpanded by remember { mutableStateOf(false) }
    var regionMenuExpanded by remember { mutableStateOf(false) }
    var regionSearchQuery by remember { mutableStateOf("") }
    val regionSearchFocusRequester = remember { FocusRequester() }
    val regionName = regionOptions.firstOrNull { it.code == region }?.displayName ?: region

    LaunchedEffect(regionMenuExpanded) {
        if (!regionMenuExpanded) regionSearchQuery = ""
    }

    LedgeraCard(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(LedgeraSpacing.card),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        ) {
            LText("Language and region", style = MaterialTheme.typography.titleMedium)
            LText(
                "Choose interface language and number/date formats separately",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                maxItemsInEachRow = if (LocalPhoneLayout.current) 1 else 2,
            ) {
                Column(Modifier.weight(1f)) {
                    LText("Interface language", style = MaterialTheme.typography.labelMedium)
                    Box {
                        Button(onClick = { languageMenuExpanded = true }) {
                            Text(language.nativeName)
                        }
                        DropdownMenu(
                            expanded = languageMenuExpanded,
                            onDismissRequest = { languageMenuExpanded = false },
                        ) {
                            AppLanguage.entries.forEach { option ->
                                DropdownMenuItem(
                                    text = { Text(option.nativeName) },
                                    onClick = {
                                        languageMenuExpanded = false
                                        onLanguageChange(option)
                                    },
                                )
                            }
                        }
                    }
                }
                Column(Modifier.weight(1f)) {
                    LText("Regional format", style = MaterialTheme.typography.labelMedium)
                    Box {
                        Button(onClick = {
                            regionSearchQuery = ""
                            regionMenuExpanded = true
                        }) {
                            Text("$region · $regionName")
                        }
                        val sheet = LocalFullScreenForms.current
                        if (sheet && regionMenuExpanded) {
                            RegionSheet(regionOptions, region, onRegionChange, onClosed = { regionMenuExpanded = false })
                        }
                        DropdownMenu(
                            expanded = regionMenuExpanded && !sheet,
                            onDismissRequest = { regionMenuExpanded = false },
                            modifier = Modifier.heightIn(max = 360.dp),
                        ) {
                            LedgerTextField(
                                value = regionSearchQuery,
                                onValueChange = { regionSearchQuery = it },
                                label = { LText("Search by code or country") },
                                singleLine = true,
                                modifier = Modifier
                                    .width(320.dp)
                                    .padding(horizontal = 8.dp)
                                    .focusRequester(regionSearchFocusRequester)
                                    .shortcutTextInput(),
                            )
                            // The menu composes in its own popup after the caller; request focus from
                            // inside it, once the field above is attached, so the requester is ready.
                            LaunchedEffect(Unit) { regionSearchFocusRequester.requestFocus() }
                            val filteredRegions = regionsMatching(regionOptions, regionSearchQuery)
                            if (filteredRegions.isEmpty()) {
                                DropdownMenuItem(
                                    text = { LText("No matching regions") },
                                    onClick = {},
                                    enabled = false,
                                )
                            }
                            filteredRegions.forEach { option ->
                                DropdownMenuItem(
                                    text = { Text("${option.code} · ${option.displayName}") },
                                    onClick = {
                                        regionMenuExpanded = false
                                        onRegionChange(option.code)
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TraySection(hideOnClose: Boolean, onHideOnCloseChange: (Boolean) -> Unit) {
    LedgeraCard(modifier = Modifier.fillMaxWidth()) {
        SwitchRow(
            "Hide to tray when closed",
            "The close button leaves Ledgera running next to the clock: it keeps syncing and reminds you about auto-payments.",
            checked = hideOnClose,
            onCheckedChange = onHideOnCloseChange,
        )
    }
}

/** What a phone does while the app is closed. */
data class BackgroundWork(
    val on: Boolean,
    val onChange: (Boolean) -> Unit,
    /** Chosen here and allowed by the system. */
    val notifications: Boolean,
    val onNotificationsChange: (Boolean) -> Unit,
)

@Composable
private fun BackgroundWorkSection(work: BackgroundWork) {
    LedgeraCard(modifier = Modifier.fillMaxWidth()) {
        SwitchRow(
            "Work in the background",
            "About once an hour Ledgera wakes up for a moment to sync and to look for waiting auto-payments. To save the battery, the system may do it less often.",
            checked = work.on,
            onCheckedChange = work.onChange,
        )
        SwitchRow(
            "Notifications",
            "About auto-payments that are waiting, from 9 in the morning, and about sync when it needs your answer.",
            checked = work.on && work.notifications,
            onCheckedChange = work.onNotificationsChange,
            enabled = work.on,
        )
    }
}

@Composable
private fun SwitchRow(
    title: String,
    text: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    enabled: Boolean = true,
) {
    SwitchLine(checked, onCheckedChange, Modifier.padding(LedgeraSpacing.card), enabled) {
        LText(title, style = MaterialTheme.typography.titleMedium)
        LText(text, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
    }
}

@Composable
private fun DistributionReserveSection(
    reserveDays: Int,
    onReserveDaysChange: (Int) -> Unit,
) {
    LedgeraCard(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(LedgeraSpacing.card),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        ) {
            LText("Distribution reserve", style = MaterialTheme.typography.titleMedium)
            LText(
                "Days a finished month stays editable before Distribution fixes it automatically.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
            CompactChipFlow {
                (0..MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS).forEach { days ->
                    FilterChip(
                        selected = reserveDays == days,
                        onClick = { onReserveDaysChange(days) },
                        label = { Text(days.toString()) },
                    )
                }
            }
            LText(
                "Months that are already fixed are not reopened.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun BackupSection(loading: Boolean, onRestore: () -> Unit, onExport: () -> Unit) {
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            LText("Full backup", style = MaterialTheme.typography.titleMedium)
            LText("Save the whole ledger to a file, or restore it from one")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = onExport, enabled = !loading) { LText("Save a copy") }
                WhenEditable {
                    TextButton(onClick = onRestore, enabled = !loading) { LText("Restore from backup") }
                }
            }
        }
    }
}

/** Not there without a copy: most people never replace their entries. */
@Composable
internal fun AutomaticBackupsSection(
    copies: List<AutomaticBackup>,
    loading: Boolean,
    onRestore: (AutomaticBackup) -> Unit,
    onSave: (AutomaticBackup) -> Unit,
) {
    if (copies.isEmpty()) return
    SectionCard("Entries before replacement") {
        Caption("Copies that Ledgera made by itself before the data of a sync group replaced your entries or before many of them were deleted")
        val moments = DateValidation.formatMoments(copies.map { it.madeAt })
        copies.zip(moments) { copy, moment ->
            AdaptiveRow(
                Modifier.fillMaxWidth(),
                leading = { Text(moment) },
                trailing = {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action)) {
                        WhenEditable {
                            TextButton(onClick = { onRestore(copy) }, enabled = !loading) { LText("Restore") }
                        }
                        TextButton(onClick = { onSave(copy) }, enabled = !loading) { LText("Save to a file") }
                    }
                },
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CurrencySection(
    baseCurrency: String,
    currencies: List<String>,
    rates: List<app.ledgera.model.CurrencyRate>,
    refreshStatus: app.ledgera.model.CurrencyRefreshStatus?,
    providerStatuses: List<app.ledgera.model.CurrencyProviderStatus>,
    loading: Boolean,
    error: String?,
    onAddRate: () -> Unit,
    onUpdateRate: (CurrencyRate) -> Unit,
    onDeleteRate: (Long) -> Unit,
    onSetBase: (String) -> Unit,
    onRefresh: () -> Unit,
    onShowHistory: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    var requestedBase by remember(baseCurrency) { mutableStateOf(baseCurrency) }
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            LText("Currencies", style = MaterialTheme.typography.titleMedium)
            WhenEditable {
                // On a phone the field has a line of its own: beside two buttons nothing is left for it.
                val phone = LocalPhoneLayout.current
                FlowRow(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    LedgerTextField(requestedBase, { requestedBase = it.uppercase().take(3) }, label = { LText("Base currency") }, modifier = (if (phone) Modifier.fillMaxWidth() else Modifier.weight(1f)).shortcutTextInput(), singleLine = true)
                    Button(onClick = { onSetBase(requestedBase) }, enabled = !loading && requestedBase.length == 3) { LText("Set") }
                    Button(onClick = onAddRate, enabled = !loading) { LText("Add rate") }
                }
            }
            if (LocalViewOnly.current) LText("Base currency: $baseCurrency")
            AdaptiveRow(
                Modifier.fillMaxWidth(),
                minLeadingWidth = 120.dp,
                leading = { LText("Supported: ${currencies.joinToString()}", style = MaterialTheme.typography.bodySmall) },
                trailing = {
                    FlowRow(itemVerticalAlignment = Alignment.CenterVertically) {
                        TextButton(onClick = onShowHistory, enabled = !loading && rates.size > 1) { LText("Rate history", maxLines = 1) }
                        WhenEditable {
                            TextButton(onClick = onRefresh, enabled = !loading) { LText("Refresh now", maxLines = 1) }
                        }
                    }
                },
            )
            refreshStatus?.let { status ->
                LText(
                    "Automatic refresh: ${listOfNotNull(localization.text(refreshStatusText(status.status)), status.selectedProvider.ifBlank { null }?.let { localization.text(rateSourceName(it)) }).joinToString(" · ")} · ${DateValidation.formatForDisplay(status.effectiveDate)}",
                    style = MaterialTheme.typography.bodySmall,
                    color = if (status.status == "success") MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.error,
                )
            }
            if (providerStatuses.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    LText(
                        "Available providers: ${providerStatuses.joinToString { localization.text(rateSourceName(it.name)) }}",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    LText(
                        "Selected provider: ${providerStatuses.filter { it.selected }.joinToString { localization.text(rateSourceName(it.name)) }.ifBlank { localization.text("Not selected") }}",
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val visibleRates = rates
                    .groupBy { it.baseCurrency.uppercase() to it.currency.uppercase() }
                    .values
                    .mapNotNull { group -> group.maxWithOrNull(compareBy<CurrencyRate> { it.effectiveDate }.thenBy { it.id }) }
                    .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.currency })
                visibleRates.forEach { rate ->
                    SplitRow {
                        Text("${rate.currency}/${rate.baseCurrency} = ${rate.rate.regionNumber()} · ${DateValidation.formatForDisplay(rate.effectiveDate)}")
                        WhenEditable {
                            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                TextButton(onClick = { onUpdateRate(rate) }, enabled = !loading) { LText("Update") }
                                DestructiveTextButton({ onDeleteRate(rate.id) }, "Delete", enabled = !loading)
                            }
                        }
                    }
                }
                error?.let { message -> LErrorText(message, color = MaterialTheme.colorScheme.error) }
            }
        }
    }
}

/** What the engine calls a source of rates, for the screen; a source the person named stays as it is. */
internal fun rateSourceName(source: String): String = when (source) {
    "nbk" -> "National Bank of Kazakhstan"
    "cbr" -> "Bank of Russia"
    "exchange_rate" -> "ExchangeRate-API"
    "static" -> "Built-in rates"
    "cache" -> "Saved rates"
    MANUAL_RATE_SOURCE -> "Entered by hand"
    else -> source
}

/** The source of a rate the person typed and gave no name for. */
private const val MANUAL_RATE_SOURCE = "manual"

/** What the engine calls the outcome of a refresh, for the screen. */
internal fun refreshStatusText(status: String): String = when (status) {
    "success" -> "Success"
    "error" -> "Failed"
    "never" -> "Not asked yet"
    "manual-only" -> "Manual-only"
    else -> status
}

private fun String?.toProviderCredentialStatus(): String = when {
    this.orEmpty().startsWith("Environment", ignoreCase = true) -> "environment"
    this.orEmpty().startsWith("Configured", ignoreCase = true) -> "configured"
    this.orEmpty().startsWith("Invalid", ignoreCase = true) -> "invalid"
    else -> "missing"
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OnlineProvidersSection(
    definitions: List<CurrencyProviderDefinition>,
    statuses: List<app.ledgera.model.CurrencyProviderStatus>,
    settings: List<app.ledgera.model.CurrencyProviderSetting>,
    credentialStatuses: Map<String, String>,
    exchangeRateCredentialStatus: String,
    loading: Boolean,
    onAdd: () -> Unit,
    onEdit: (CurrencyProviderDefinition) -> Unit,
    onDelete: (String) -> Unit,
    onConfigureExchangeRate: () -> Unit,
    onConfigureCredential: (CurrencyProviderDefinition) -> Unit,
    onSetMode: (CurrencyProviderDefinition, String) -> Unit,
    onSetBuiltinMode: (String, String) -> Unit,
    onTest: (CurrencyProviderDefinition) -> Unit,
) {
    val localization = LocalAppLocalization.current
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            SplitRow {
                LText("Online providers", style = MaterialTheme.typography.titleMedium)
                Button(onClick = onAdd, enabled = !loading) { LText("Add custom") }
            }
            LText("Built-in: ${statuses.filter { !it.name.startsWith("custom:") }.joinToString { localization.text(rateSourceName(it.name)) }}", style = MaterialTheme.typography.bodySmall)
            statuses.filter { !it.name.startsWith("custom:") }.forEach { provider ->
                val setting = settings.firstOrNull { it.providerId == provider.name }
                val enabled = setting?.mode?.let { it != "manual-only" }
                    ?: provider.selected
                SwitchLine(
                    enabled,
                    { checked -> onSetBuiltinMode(provider.name, if (checked) "primary" else "manual-only") },
                    enabled = !loading,
                ) {
                    LText(rateSourceName(provider.name), fontWeight = FontWeight.Medium)
                    LText(
                        if (setting?.mode == "fallback") "Fallback provider"
                        else if (enabled) "Primary provider"
                        else "Manual-only",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    if (provider.lastStatus != "never") {
                        LText("Status: ${localization.text(refreshStatusText(provider.lastStatus))}", style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            SplitRow {
                LText("Exchange rate credential: ${localization.text(exchangeRateCredentialStatus)}", style = MaterialTheme.typography.bodySmall)
                TextButton(onClick = onConfigureExchangeRate, enabled = !loading) { LText("Configure key") }
            }
            if (definitions.isEmpty()) {
                LText("No custom providers configured", style = MaterialTheme.typography.bodySmall)
            } else {
                Column(
                    Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    definitions.forEach { provider ->
                        val status = statuses.firstOrNull { it.name == provider.providerId }
                        val setting = settings.firstOrNull { it.providerId == provider.providerId }
                        AdaptiveRow(
                            Modifier.fillMaxWidth(),
                            minLeadingWidth = 240.dp,
                            leading = {
                                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                    Text(provider.displayName, fontWeight = FontWeight.Medium)
                                    LText("${provider.providerId} · ${localization.text(provider.authMode)} · ${localization.text(if (provider.active) "active" else "test required")}", style = MaterialTheme.typography.bodySmall)
                                    if (provider.authMode != "none") {
                                        LText("Credential: ${localization.text(credentialStatuses[provider.providerId] ?: "Missing")}", style = MaterialTheme.typography.bodySmall)
                                    }
                                    status?.let { providerStatus ->
                                        LText("Status: ${localization.text(refreshStatusText(providerStatus.lastStatus))}", style = MaterialTheme.typography.bodySmall)
                                        ratesFailure(providerStatus.diagnostic)?.let {
                                            LErrorText(it, style = MaterialTheme.typography.bodySmall)
                                        }
                                    }
                                }
                            },
                            trailing = {
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
                                    if (provider.authMode != "none") {
                                        TextButton(onClick = { onConfigureCredential(provider) }, enabled = !loading) { LText("Configure key") }
                                    }
                                    otherProviderModes(setting?.mode).forEach { (mode, label) ->
                                        TextButton(onClick = { onSetMode(provider, mode) }, enabled = !loading && provider.active) { LText(label) }
                                    }
                                    TextButton(onClick = { onTest(provider) }, enabled = !loading) { LText("Test") }
                                    TextButton(onClick = { onEdit(provider) }, enabled = !loading) { LText("Edit") }
                                    DestructiveTextButton({ onDelete(provider.providerId) }, "Delete", enabled = !loading)
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

/** The modes a custom provider can switch to, as mode id and button label; no mode yet means manual-only. */
internal fun otherProviderModes(current: String?): List<Pair<String, String>> =
    listOf("primary" to "Primary", "fallback" to "Fallback", "manual-only" to "Manual")
        .filter { (mode, _) -> mode != (current ?: "manual-only") }

@Composable
internal fun ExchangeRateCredentialDialog(
    status: String,
    loading: Boolean,
    error: String?,
    title: String = "ExchangeRate API key",
    onSave: (String) -> Unit,
    onCancel: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    var secret by remember { mutableStateOf("") }
    val initialFocus = rememberInitialFocusRequester()
    fun submit() { onSave(secret) }
    AlertDialog(
        onDismissRequest = onCancel,
        properties = formProperties(secret),
        title = { LText(title) },
        text = {
            Column(Modifier.width(DialogContentWidth).verticalScroll(rememberScrollState()).formKeyboardNavigation(onCancel, { if (secret.isNotBlank() && !loading) submit() }), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                LText("Status: ${localization.text(status)}", style = MaterialTheme.typography.bodySmall)
                LedgerTextField(
                    value = secret,
                    onValueChange = { secret = it },
                    label = { LText("API key") },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = SecretKeyboard,
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                )
                LText("The key is stored in the system password store and is not included in backups.", style = MaterialTheme.typography.bodySmall)
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(onClick = { onSave(secret) }, enabled = secret.isNotBlank() && !loading) { LText("Save") }
        },
        dismissButton = { TextButton(onClick = onCancel, enabled = !loading) { LText("Cancel") } },
    )
}

@Composable
private fun CustomProviderDialog(
    baseCurrency: String,
    existingProvider: CurrencyProviderDefinition? = null,
    loading: Boolean,
    error: String?,
    check: ProviderDefinitionCheck?,
    onCheck: (CurrencyProviderDefinitionRequest) -> Unit,
    onSave: (CurrencyProviderDefinitionRequest) -> Unit,
    onCancel: () -> Unit,
) {
    val initialFocus = rememberInitialFocusRequester()
    var slug by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.providerId?.removePrefix("custom:") ?: "") }
    var displayName by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.displayName ?: "") }
    var endpoint by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.endpoint ?: "") }
    var responseFormat by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.responseFormat ?: "json") }
    var currencyPath by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.currencyPath ?: "$.rates") }
    var ratePath by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.ratePath ?: "$.rates") }
    var effectiveDatePath by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.effectiveDatePath ?: "") }
    var aliasesJson by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.aliasesJson ?: "{}") }
    var responseBase by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.responseBaseCurrency ?: "USD") }
    var semantics by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.rateSemantics ?: "quote_per_base") }
    var authMode by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.authMode ?: "none") }
    var credentialRef by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.credentialRef ?: "") }
    var requestBody by rememberSaveable(existingProvider) { mutableStateOf(existingProvider?.requestBody ?: "") }
    var timeoutSeconds by rememberSaveable(existingProvider) { mutableStateOf((existingProvider?.timeoutSeconds ?: 10).toString()) }
    var retryCount by rememberSaveable(existingProvider) { mutableStateOf((existingProvider?.retryCount ?: 0).toString()) }
    var redirectLimit by rememberSaveable(existingProvider) { mutableStateOf((existingProvider?.redirectLimit ?: 3).toString()) }
    var advancedMode by remember(existingProvider?.providerId) { mutableStateOf(false) }
    var showAdvancedDialog by remember(existingProvider?.providerId) { mutableStateOf(false) }
    val effectiveSlug = if (existingProvider == null && !advancedMode) slugifyProviderName(displayName) else slug
    // The engine owns the provider rules (ADR 0009): the form only builds the request and
    // asks it. An empty number field is sent as -1 so the engine reports its range.
    val request = CurrencyProviderDefinitionRequest(
        providerId = "custom:$effectiveSlug",
        displayName = displayName,
        endpoint = endpoint,
        responseFormat = responseFormat,
        currencyPath = currencyPath,
        ratePath = ratePath,
        effectiveDatePath = effectiveDatePath,
        aliasesJson = aliasesJson,
        responseBaseCurrency = responseBase,
        rateSemantics = semantics,
        authMode = authMode,
        credentialRef = credentialRef,
        requestBody = requestBody,
        timeoutSeconds = timeoutSeconds.toLongOrNull() ?: -1,
        retryCount = retryCount.toLongOrNull() ?: -1,
        redirectLimit = redirectLimit.toLongOrNull() ?: -1,
    )
    LaunchedEffect(request) { onCheck(request) }
    val initialRequest = remember(existingProvider) { request }
    val problems = check?.takeIf { it.request == request }?.problems
    val valid = problems?.isEmpty() == true
    // A new, untouched form is not scolded for being empty.
    val shownProblems = if (existingProvider == null && request == initialRequest) emptyList() else problems.orEmpty()
    fun submit() {
        onSave(request)
    }
    FormDialog(
        onDismissRequest = { if (!loading) onCancel() },
        properties = formProperties(request),
        title = { LText(if (existingProvider == null) "Add custom provider" else "Edit custom provider") },
        text = {
            Column(
                Modifier.width(DialogContentWidth)
                    .formMaxHeight(520.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (valid && !loading) submit() }),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LText("Setup mode", style = MaterialTheme.typography.labelLarge)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = !advancedMode,
                        onClick = { advancedMode = false },
                        label = { LText("Simple") },
                    )
                    FilterChip(
                        selected = advancedMode,
                        onClick = {
                            if (slug.isBlank()) slug = slugifyProviderName(displayName)
                            advancedMode = true
                        },
                        label = { LText("Advanced") },
                    )
                }
                LText(
                    if (advancedMode) {
                        "Configure response mapping, authentication, and network policies"
                    } else {
                        "For a service that returns its rates as an ordinary JSON list. The technical settings stay hidden."
                    },
                    style = MaterialTheme.typography.bodySmall,
                )
                LedgerTextField(displayName, { displayName = it }, label = { LText("Display name") }, singleLine = true, modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus))
                Column {
                    LedgerTextField(endpoint, { endpoint = it }, label = { LText("Service address, starting with https://") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                    Expanding(advancedMode, Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            LedgerTextField(slug, { slug = it.lowercase() }, label = { LText("Provider slug") }, placeholder = { LText("my-provider") }, singleLine = true, modifier = Modifier.fillMaxWidth(), enabled = existingProvider == null)
                            LedgerTextField(responseFormat, { responseFormat = it.lowercase() }, label = { LText("Response format: json or xml") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            LedgerTextField(currencyPath, { currencyPath = it }, label = { LText("Currency code path") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            LedgerTextField(ratePath, { ratePath = it }, label = { LText("Rate value path") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            LedgerTextField(responseBase, { responseBase = it.uppercase().take(3) }, label = { LText("Response base currency") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            LedgerTextField(semantics, { semantics = it.lowercase() }, label = { LText("Rate semantics") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            LedgerTextField(authMode, { authMode = it.lowercase() }, label = { LText("Authentication mode") }, supportingText = { LText("none, api_key_header, api_key_query, or bearer") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            if (authMode != "none") LedgerTextField(credentialRef, { credentialRef = it }, label = { LText("Credential reference") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                            TextButton(onClick = { showAdvancedDialog = true }, enabled = !loading) { LText("Advanced network settings") }
                        }
                    }
                    Expanding(!advancedMode, Modifier.fillMaxWidth()) {
                        Box(Modifier.padding(top = 8.dp)) {
                            LedgerTextField(responseBase, { responseBase = it.uppercase().take(3) }, label = { LText("Provider base currency") }, supportingText = { LText("Example: USD") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                        }
                    }
                }
                LText("Base currency: $baseCurrency. Provider stays inactive until Test succeeds.", style = MaterialTheme.typography.bodySmall)
                shownProblems.forEach { problem ->
                    LErrorText(problem, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                }
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(
                    onClick = ::submit,
                enabled = valid && !loading,
            ) { LText("Save") }
        },
        dismissButton = { TextButton(onClick = onCancel, enabled = !loading) { LText("Cancel") } },
    )
    if (showAdvancedDialog) {
        AdvancedProviderParametersDialog(
            effectiveDatePath = effectiveDatePath,
            aliasesJson = aliasesJson,
            requestBody = requestBody,
            timeoutSeconds = timeoutSeconds,
            retryCount = retryCount,
            redirectLimit = redirectLimit,
            loading = loading,
            onEffectiveDatePathChange = { effectiveDatePath = it },
            onAliasesJsonChange = { aliasesJson = it },
            onRequestBodyChange = { requestBody = it },
            onTimeoutSecondsChange = { timeoutSeconds = it.filter(Char::isDigit) },
            onRetryCountChange = { retryCount = it.filter(Char::isDigit) },
            onRedirectLimitChange = { redirectLimit = it.filter(Char::isDigit) },
            onClose = { showAdvancedDialog = false },
        )
    }
}

private fun slugifyProviderName(value: String): String =
    value
        .trim()
        .lowercase()
        .replace(Regex("[^a-z0-9]+"), "-")
        .trim('-')
        .take(62)
        .ifBlank { "provider" }

@Composable
private fun AdvancedProviderParametersDialog(
    effectiveDatePath: String,
    aliasesJson: String,
    requestBody: String,
    timeoutSeconds: String,
    retryCount: String,
    redirectLimit: String,
    loading: Boolean,
    onEffectiveDatePathChange: (String) -> Unit,
    onAliasesJsonChange: (String) -> Unit,
    onRequestBodyChange: (String) -> Unit,
    onTimeoutSecondsChange: (String) -> Unit,
    onRetryCountChange: (String) -> Unit,
    onRedirectLimitChange: (String) -> Unit,
    onClose: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = { if (!loading) onClose() },
        title = { LText("Advanced provider parameters") },
        text = {
            Column(
                Modifier.width(DialogContentWidth)
                    .heightIn(max = 520.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onClose),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LText("These settings are kept in the provider draft until you save it.", style = MaterialTheme.typography.bodySmall)
                LedgerTextField(effectiveDatePath, onEffectiveDatePathChange, label = { LText("Effective date path") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(aliasesJson, onAliasesJsonChange, label = { LText("Currency aliases JSON") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(requestBody, onRequestBodyChange, label = { LText("POST request body") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(timeoutSeconds, onTimeoutSecondsChange, label = { LText("Timeout seconds (1-120)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(retryCount, onRetryCountChange, label = { LText("Retries (0-3)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(redirectLimit, onRedirectLimitChange, label = { LText("Redirects (0-5)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            }
        },
        confirmButton = { TextButton(onClick = onClose, enabled = !loading) { LText("Done") } },
    )
}

@Composable
private fun CurrencyRateHistoryDialog(
    rates: List<CurrencyRate>,
    loading: Boolean,
    error: String?,
    onUpdate: (CurrencyRate) -> Unit,
    onDelete: (Long) -> Unit,
    onClose: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    val history = rates.sortedWith(
        compareByDescending<CurrencyRate> { it.effectiveDate }
            .thenBy(String.CASE_INSENSITIVE_ORDER) { it.currency }
            .thenByDescending { it.id },
    )
    AlertDialog(
        onDismissRequest = onClose,
        title = { LText("Currency rate history") },
        text = {
            Column(Modifier.width(DialogContentWidth).formKeyboardNavigation(onClose), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (history.isEmpty()) {
                    LText("No saved currency rates")
                } else {
                    LazyColumn(
                        modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(history, key = { it.id }) { rate ->
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                AdaptiveRow(
                                    Modifier.fillMaxWidth(),
                                    minLeadingWidth = 240.dp,
                                    leading = {
                                        Column {
                                            Text("${rate.currency}/${rate.baseCurrency} = ${rate.rate.regionNumber()}")
                                            Text(
                                                "${DateValidation.formatForDisplay(rate.effectiveDate)} · ${localization.text(rateSourceName(rate.source))}",
                                                style = MaterialTheme.typography.bodySmall,
                                            )
                                        }
                                    },
                                    trailing = {
                                        WhenEditable {
                                            Row {
                                                TextButton(onClick = { onUpdate(rate) }, enabled = !loading) { LText("Update") }
                                                DestructiveTextButton({ onDelete(rate.id) }, "Delete", enabled = !loading)
                                            }
                                        }
                                    },
                                )
                                HorizontalDivider()
                            }
                        }
                    }
                }
                FormErrors(error)
            }
        },
        confirmButton = { TextButton(onClick = onClose) { LText("Close") } },
    )
}

@Composable
internal fun CurrencyRateDialog(
    baseCurrency: String,
    existingRate: CurrencyRate? = null,
    existingRates: List<CurrencyRate> = emptyList(),
    error: String?,
    submitting: Boolean,
    onSave: (String, String, String, String, String) -> Unit,
    onCancel: () -> Unit,
) {
    var currency by rememberSaveable(existingRate?.id) { mutableStateOf(existingRate?.currency.orEmpty()) }
    var rate by rememberSaveable(existingRate?.id) { mutableStateOf(existingRate?.rate.orEmpty()) }
    var date by rememberSaveable(existingRate?.id) { mutableStateOf(existingRate?.effectiveDate.orEmpty()) }
    var source by rememberSaveable(existingRate?.id) { mutableStateOf(existingRate?.source?.takeUnless { it == MANUAL_RATE_SOURCE }.orEmpty()) }
    val currencyError = if (currency.isBlank()) "Currency is required"
    else CurrencyValidation.validateSupportedCurrency(currency)?.takeIf { currency != baseCurrency }
    val dateError = if (date.isBlank()) "Date is required" else DateValidation.validateGuiNotFuture(date)
    val rateError = if (rate.isBlank()) "Rate is required" else RateValidation.validatePositiveRate(rate)
    val sourceError = when {
        source.isBlank() -> null
        source.trim().length > 64 -> "Manual source label must be 64 characters or fewer"
        !Regex("[A-Za-z0-9_. -]+").matches(source.trim()) -> "Manual source label contains unsupported characters"
        else -> null
    }
    val replacesExisting = existingRates.any {
        it.id != existingRate?.id &&
            it.baseCurrency.equals(baseCurrency, ignoreCase = true) &&
            it.currency.equals(currency.trim(), ignoreCase = true) &&
            it.effectiveDate == (DateValidation.formatGuiDateToYmd(date) ?: date.trim())
    }
    val valid = currencyError == null && !currency.equals(baseCurrency, ignoreCase = true) && dateError == null && rateError == null && sourceError == null
    val initialFocus = rememberInitialFocusRequester()
    fun submit() { onSave(baseCurrency, currency, RateValidation.normalizeRateText(rate), DateValidation.formatGuiDateToYmd(date).orEmpty(), source.ifBlank { MANUAL_RATE_SOURCE }) }
    FormDialog(
        onDismissRequest = onCancel,
        properties = formProperties(currency, rate, date, source),
        title = { LText(if (existingRate == null) "Add currency rate" else "Update currency rate") },
        text = {
            Column(
                Modifier.width(DialogContentWidth)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (valid && !submitting) submit() }),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LedgerTextField(currency, { currency = it.uppercase().take(3) }, label = { LText("Currency") }, modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus), singleLine = true)
                LedgerTextField(rate, { rate = it }, label = { LText("Rate to $baseCurrency") }, keyboardOptions = AmountKeyboard, modifier = Modifier.fillMaxWidth(), singleLine = true)
                LedgerDateField(
                    value = date,
                    onValueChange = { date = it },
                    label = "Effective date",
                    modifier = Modifier.fillMaxWidth(),
                    externalError = dateError,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                LedgerTextField(
                    source,
                    { source = it },
                    label = { LText("Source (optional)") },
                    supportingText = { LText("Where the rate is from, in Latin letters. For example: bank") },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true,
                )
                if (replacesExisting) {
                    LText("A rate for this date already exists. Saving will replace it.", color = MaterialTheme.colorScheme.error)
                }
                FormProblem(listOfNotNull(currencyError, rateError, dateError, sourceError).firstOrNull())
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(
                onClick = ::submit,
                enabled = valid && !submitting,
            ) { LText(if (existingRate == null) "Save" else "Update") }
        },
        dismissButton = { TextButton(onClick = onCancel) { LText("Cancel") } },
    )
}

@Composable
private fun WalletsSection(
    wallets: List<WalletSettingsItem>,
    loading: Boolean,
    onAddWallet: () -> Unit,
    onDeleteWallet: (WalletSettingsItem) -> Unit,
    onEditWallet: (WalletSettingsItem) -> Unit,
) {
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            SplitRow {
                LText("Wallets", style = MaterialTheme.typography.titleMedium)
                WhenEditable {
                    Button(onClick = onAddWallet) { LText("Add wallet") }
                }
            }
            if (loading) {
                CircularProgressIndicator()
            } else if (wallets.isEmpty()) {
                LText("No wallets found in the selected database")
            } else {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    wallets.forEach { wallet -> WalletRow(wallet, onDeleteWallet, onEditWallet) }
                }
            }
        }
    }
}

@Composable
internal fun WalletRow(
    wallet: WalletSettingsItem,
    onDeleteWallet: (WalletSettingsItem) -> Unit,
    onEditWallet: (WalletSettingsItem) -> Unit,
) {
    val localization = LocalAppLocalization.current
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = Ledgera.colors.row),
    ) {
        // The buttons bring room of their own under their words.
        val bottom = if (LocalViewOnly.current) LedgeraSpacing.lg else LedgeraSpacing.xs
        Column(
            Modifier.padding(start = LedgeraSpacing.lg, top = LedgeraSpacing.lg, end = LedgeraSpacing.lg, bottom = bottom),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            AdaptiveRow(
                Modifier.fillMaxWidth(),
                minLeadingWidth = 200.dp,
                leading = {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        WalletBadge(wallet)
                        Text(wallet.name.systemDisplayName(), fontWeight = FontWeight.Medium)
                    }
                },
                trailing = {
                    Column(horizontalAlignment = Alignment.End) {
                        val own = wallet.ownBalance
                        if (own != null) Text("${own.regionAmount()} ${own.currency}")
                        if (wallet.missingRates.isNotEmpty()) {
                            LText(
                                "No rate: ${wallet.missingRates.joinToString(", ")}",
                                color = MaterialTheme.colorScheme.error,
                            )
                        } else if (!wallet.balanceAvailable) {
                            LText("Balance unavailable", color = MaterialTheme.colorScheme.error)
                        } else {
                            Text(
                                "${wallet.balance.regionAmount()} ${wallet.balance.currency}",
                                color = if (own == null) Color.Unspecified else Ledgera.colors.muted,
                                style = if (own == null) LocalTextStyle.current else MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                },
            )
            LText("Initial ${wallet.initialBalance.regionAmount()} ${wallet.initialBalance.currency}")
            LText(
                listOfNotNull(
                    if (wallet.system) localization.text("System") else null,
                    if (wallet.allowNegative) localization.text("Allow negative") else localization.text("No negative"),
                    localization.text(if (wallet.active) "Active" else "Inactive"),
                ).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
            WhenEditable {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TextButton(onClick = { onEditWallet(wallet) }) {
                        LText("Edit")
                    }
                    if (wallet.active && !wallet.system) {
                        DestructiveTextButton({ onDeleteWallet(wallet) }, "Delete")
                    }
                }
            }
        }
    }
}

@Composable
private fun AuditSection(
    running: Boolean,
    summary: AuditSummary?,
    hasFindings: Boolean,
    onRunAudit: () -> Unit,
    onViewReport: () -> Unit,
) {
    LedgeraCard(Modifier.fillMaxWidth().heightIn(min = 144.dp)) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            SplitRow {
                LText("Audit", style = MaterialTheme.typography.titleMedium)
                Button(onClick = onRunAudit, enabled = !running) {
                    LText(if (running) "Running..." else "Run audit")
                }
            }
            if (running) {
                CircularProgressIndicator()
            }
            summary?.let {
                LText(
                    "Errors ${it.errors} · Warnings ${it.warnings} · Passed ${it.ok} · Total ${it.total}",
                    color = Ledgera.colors.muted,
                )
            } ?: LText(
                "Check the open ledger for mistakes. Nothing in it is changed.",
                color = Ledgera.colors.muted,
            )
            if (hasFindings) {
                TextButton(onClick = onViewReport) {
                    LText("View report")
                }
            }
        }
    }
}

@Composable
private fun AuditReportDialog(findings: List<AuditFinding>, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { LText("Audit report") },
        text = {
            LazyColumn(
                modifier = Modifier
                    .width(DialogContentWidth)
                    .heightIn(max = 520.dp)
                    .formKeyboardNavigation(onClose),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                auditGroup("Errors", findings, "error")?.let { group ->
                    item { AuditFindingGroup(group.title, group.findings) }
                }
                auditGroup("Warnings", findings, "warning")?.let { group ->
                    item { AuditFindingGroup(group.title, group.findings) }
                }
                auditGroup("Passed", findings, "ok")?.let { group ->
                    item { AuditFindingGroup(group.title, group.findings) }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onClose) { LText("Close") }
        },
    )
}

@Composable
private fun AuditFindingGroup(title: String, findings: List<AuditFinding>) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LText(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Medium)
        findings.forEach { finding ->
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(finding.check, fontWeight = FontWeight.Medium)
                Text(finding.message)
                if (finding.entity.isNotBlank()) {
                    Text(
                        finding.entity,
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                }
            }
        }
        HorizontalDivider()
    }
}

private data class AuditFindingGroupData(
    val title: String,
    val findings: List<AuditFinding>,
)

private fun auditGroup(
    title: String,
    findings: List<AuditFinding>,
    severity: String,
): AuditFindingGroupData? {
    val group = findings.filter { it.severity.equals(severity, ignoreCase = true) }
    return if (group.isEmpty()) null else AuditFindingGroupData(title, group)
}

@Composable
private fun DeleteWalletConfirmDialog(
    wallet: WalletSettingsItem,
    engineError: String?,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
) {
    ConfirmDeleteDialog(
        title = "Delete wallet",
        message = "Delete wallet? Empty wallets without history are removed permanently. Wallets with zero balance and history are deactivated.",
        onConfirm = onConfirm,
        onDismiss = onCancel,
        submitting = submitting,
        error = engineError,
    ) {
        Text(wallet.name.systemDisplayName(), style = MaterialTheme.typography.titleSmall)
    }
}

@Composable
private fun CreateWalletDialog(
    baseCurrency: String,
    supportedCurrencies: List<String>,
    engineError: String?,
    submitting: Boolean,
    onSubmit: (CreateWalletRequest) -> Unit,
    onCancel: () -> Unit,
    colorPalette: List<String>,
    iconCatalog: List<String>,
) {
    var name by rememberSaveable { mutableStateOf("") }
    var initialBalance by rememberSaveable { mutableStateOf("0") }
    var allowNegative by rememberSaveable { mutableStateOf(false) }
    var currency by rememberSaveable(baseCurrency, supportedCurrencies) {
        mutableStateOf(baseCurrency.ifBlank { supportedCurrencies.firstOrNull() ?: "KZT" })
    }
    var color by rememberSaveable { mutableStateOf(colorPalette.firstOrNull() ?: "#2acbb9") }
    var iconKey by rememberSaveable { mutableStateOf(iconCatalog.firstOrNull() ?: "wallet") }
    val validationError = SettingsValidation.validateWalletFields(
        name = name,
        currency = currency,
        initialBalance = initialBalance,
        baseCurrency = baseCurrency,
    )
    val initialFocus = rememberInitialFocusRequester()
    val request = CreateWalletRequest(
        name = name,
        currency = currency,
        initialBalance = initialBalance.ifBlank { "0" },
        allowNegative = allowNegative,
        color = color,
        iconKey = iconKey,
    )
    fun submit() = onSubmit(request)

    FormDialog(
        onDismissRequest = onCancel,
        properties = formProperties(request),
        title = { LText("Add wallet") },
        text = {
            Column(
                modifier = Modifier.width(DialogContentWidth).formMaxHeight(420.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (validationError == null && !submitting) submit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                LedgerTextField(
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                    value = name,
                    onValueChange = { name = it },
                    label = { LText("Name") },
                    singleLine = true,
                )
                LedgerTextField(
                    modifier = Modifier.fillMaxWidth(),
                    value = currency,
                    onValueChange = { currency = it.uppercase().filter(Char::isLetter).take(3) },
                    label = { LText("Currency") },
                    singleLine = true,
                    supportingText = { LText("Supported: ${supportedCurrencies.joinToString()}") },
                )
                LedgerTextField(
                    modifier = Modifier.fillMaxWidth(),
                    value = initialBalance,
                    onValueChange = { initialBalance = it },
                    label = { LText("Initial balance") },
                    keyboardOptions = AmountKeyboard,
                    singleLine = true,
                )
                AllowNegativeRow(allowNegative) { allowNegative = it }
                WalletAppearanceControls(
                    previewName = name.ifBlank { LocalAppLocalization.current.text("New wallet") },
                    color = color,
                    iconKey = iconKey,
                    colorPalette = colorPalette,
                    iconCatalog = iconCatalog,
                    onColorSelected = { color = it },
                    onIconSelected = { iconKey = it },
                )
                Spacer(Modifier.height(2.dp))
                if (validationError != null) FormProblem(validationError) else FormErrors(engineError)
            }
        },
        confirmButton = {
            Button(
                onClick = ::submit,
                enabled = validationError == null && !submitting,
            ) {
                LText(if (submitting) "Creating..." else "Create")
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { LText("Cancel") }
        },
    )
}

@Composable
private fun AllowNegativeRow(checked: Boolean, onChange: (Boolean) -> Unit) {
    CheckRow("Allow negative balance", checked, onChange = onChange)
}

private data class WalletProfileDraft(val name: String, val color: String, val iconKey: String, val allowNegative: Boolean)

private val WalletProfileDraftSaver = listSaver<WalletProfileDraft, Any>(
    save = { listOf(it.name, it.color, it.iconKey, it.allowNegative) },
    restore = { WalletProfileDraft(it[0] as String, it[1] as String, it[2] as String, it[3] as Boolean) },
)

private val walletProfileFields = arrayOf(
    FormField<WalletProfileDraft>({ it.name }, { into, from -> into.copy(name = from.name) }),
    FormField({ it.color }, { into, from -> into.copy(color = from.color) }),
    FormField({ it.iconKey }, { into, from -> into.copy(iconKey = from.iconKey) }),
    FormField({ it.allowNegative }, { into, from -> into.copy(allowNegative = from.allowNegative) }),
)

/** [wallet] is the wallet as it is now: what another device changes in it comes into the open form. */
@Composable
internal fun WalletProfileDialog(
    wallet: WalletSettingsItem,
    colorPalette: List<String>,
    iconCatalog: List<String>,
    engineError: String?,
    submitting: Boolean,
    onSave: (UpdateWalletProfileRequest) -> Unit,
    onCancel: () -> Unit,
) {
    val form = rememberOpenForm(
        wallet.id,
        WalletProfileDraft(wallet.name, wallet.color, wallet.iconKey, wallet.allowNegative),
        WalletProfileDraftSaver,
        *walletProfileFields,
    )
    val (name, color, iconKey, allowNegative) = form.draft
    val nameError = SettingsValidation.validateWalletName(name)
    val selectedColor = color.takeIf { it in colorPalette } ?: colorPalette.firstOrNull().orEmpty()
    val selectedIcon = iconKey.takeIf { it in iconCatalog } ?: "wallet"
    val initialFocus = rememberInitialFocusRequester()
    fun submit() { onSave(UpdateWalletProfileRequest(wallet.id, name.trim(), selectedColor, selectedIcon, allowNegative)) }
    FormDialog(
        onDismissRequest = { if (!submitting) onCancel() },
        properties = openFormProperties(form.touched),
        title = { LText("Edit wallet") },
        text = {
            Column(
                Modifier.width(DialogContentWidth).formMaxHeight(520.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, { if (nameError == null && !submitting) submit() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                if (form.changedElsewhere) ChangedElsewhereNotice(form::takeChangedVersion)
                WalletBadge(name.ifBlank { wallet.name }, selectedColor, selectedIcon, 48.dp)
                LedgerTextField(
                    value = name,
                    onValueChange = { form.draft = form.draft.copy(name = it) },
                    label = { LText("Name") },
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                    singleLine = true,
                    isError = nameError != null && !isMissingInput(nameError),
                )
                AllowNegativeRow(allowNegative) { form.draft = form.draft.copy(allowNegative = it) }
                WalletAppearanceControls(
                    previewName = name.ifBlank { wallet.name },
                    color = selectedColor,
                    iconKey = selectedIcon,
                    colorPalette = colorPalette,
                    iconCatalog = iconCatalog,
                    onColorSelected = { form.draft = form.draft.copy(color = it) },
                    onIconSelected = { form.draft = form.draft.copy(iconKey = it) },
                    showPreview = false,
                )
                FormProblem(nameError)
                FormErrors(engineError)
            }
        },
        confirmButton = {
            Button(
                onClick = ::submit,
                enabled = nameError == null && selectedColor.isNotBlank() && !submitting,
            ) { LText(if (submitting) "Saving..." else "Save") }
        },
        dismissButton = { TextButton(onClick = onCancel, enabled = !submitting) { LText("Cancel") } },
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WalletAppearanceControls(
    previewName: String,
    color: String,
    iconKey: String,
    colorPalette: List<String>,
    iconCatalog: List<String>,
    onColorSelected: (String) -> Unit,
    onIconSelected: (String) -> Unit,
    showPreview: Boolean = true,
) {
    val localization = LocalAppLocalization.current
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
        if (showPreview) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                WalletBadge(previewName, color, iconKey, 40.dp)
                Text(previewName, style = MaterialTheme.typography.bodyMedium)
            }
        }
        LText("Color", style = MaterialTheme.typography.labelLarge)
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        ) {
            colorPalette.forEachIndexed { index, paletteColor ->
                val chosen = paletteColor.equals(color, ignoreCase = true)
                val description = localization.text("Color ${index + 1} of ${colorPalette.size}")
                Box(
                    Modifier
                        .size(if (LocalPhoneLayout.current) 40.dp else 32.dp)
                        .background(paletteColor.toComposeTagColor() ?: MaterialTheme.colorScheme.primary, CircleShape)
                        .border(
                            width = if (chosen) 3.dp else 1.dp,
                            color = if (chosen) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outline,
                            shape = CircleShape,
                        )
                        .clip(CircleShape)
                        .selectable(chosen, role = Role.RadioButton) { onColorSelected(paletteColor) }
                        .semantics { contentDescription = description },
                )
            }
        }
        LText("Icon", style = MaterialTheme.typography.labelLarge)
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        ) {
            iconCatalog.ifEmpty { WalletIconKeys }.forEach { key ->
                val description = localization.text(walletIconLabel(key))
                Box(
                    Modifier
                        .size(40.dp)
                        .background(
                            if (key == iconKey) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                            CircleShape,
                        )
                        .then(if (key == iconKey) Modifier.border(3.dp, MaterialTheme.colorScheme.onSurface, CircleShape) else Modifier)
                        .clip(CircleShape)
                        .selectable(key == iconKey, role = Role.RadioButton) { onIconSelected(key) }
                        .semantics { contentDescription = description },
                    contentAlignment = Alignment.Center,
                ) {
                    // Said by the button around it.
                    Box(Modifier.clearAndSetSemantics {}) { WalletBadge(previewName, color, key, 32.dp) }
                }
            }
        }
    }
}

private fun walletIconLabel(key: String): String = when (key) {
    "wallet" -> "Wallet"
    "cash" -> "Cash"
    "card" -> "Card"
    "bank" -> "Bank"
    "savings" -> "Savings"
    "investment" -> "Investments"
    else -> key
}

private val DialogContentWidth = LedgeraDialogWidth.form

private fun currentSettingsDate(): String = currentLedgerDate().let {
    "%04d-%02d-%02d".format(it.year, it.month, it.day)
}
