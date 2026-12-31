package app.ledgera.settings

import app.ledgera.ui.SaveTarget
import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.bridge.SettingsEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.lock.BackupSecretException
import app.ledgera.model.AutomaticBackup
import app.ledgera.model.AuditFinding
import app.ledgera.model.AuditSummary
import app.ledgera.model.CreateWalletRequest
import app.ledgera.model.CurrencyProviderDefinition
import app.ledgera.model.CurrencyProviderDefinitionRequest
import app.ledgera.model.CurrencyProviderSetting
import app.ledgera.model.CurrencyProviderSettingRequest
import app.ledgera.model.CurrencyProviderStatus
import app.ledgera.model.CurrencyProviderTestRequest
import app.ledgera.model.CurrencyProviderTestResult
import app.ledgera.model.CurrencyRate
import app.ledgera.model.CurrencyRefreshRequest
import app.ledgera.model.CurrencyRefreshResult
import app.ledgera.model.CurrencyRefreshStatus
import app.ledgera.model.EXCHANGE_RATE_PROVIDER_ID
import app.ledgera.model.FullBackupResult
import app.ledgera.model.UpdateWalletProfileRequest
import app.ledgera.model.WalletSettingsItem
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentLedgerDate
import app.ledgera.validation.currentUtcTimestamp
import kotlin.random.Random
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** The engine's verdict on one version of the custom provider form; empty [problems] = can be saved. */
data class ProviderDefinitionCheck(
    val request: CurrencyProviderDefinitionRequest,
    val problems: List<String>,
)

data class SettingsUiState(
    val loading: Boolean = false,
    val wallets: List<WalletSettingsItem> = emptyList(),
    val walletColorPalette: List<String> = emptyList(),
    val walletIconCatalog: List<String> = listOf("wallet", "cash", "card", "bank", "savings", "investment"),
    val baseCurrency: String = "KZT",
    val supportedCurrencies: List<String> = listOf("KZT"),
    val currencyRates: List<CurrencyRate> = emptyList(),
    val currencyRefreshStatus: CurrencyRefreshStatus? = null,
    val currencyProviderStatuses: List<CurrencyProviderStatus> = emptyList(),
    val currencyProviderDefinitions: List<CurrencyProviderDefinition> = emptyList(),
    val currencyProviderSettings: List<CurrencyProviderSetting> = emptyList(),
    val currencyProviderCredentialStatuses: Map<String, String> = emptyMap(),
    val exchangeRateCredentialStatus: String = "Missing",
    val currencyProviderUpdating: Boolean = false,
    val auditRunning: Boolean = false,
    val auditFindings: List<AuditFinding> = emptyList(),
    /** Of entries that the data of a sync group replaced, the newest first. */
    val automaticBackups: List<AutomaticBackup> = emptyList(),
    val auditSummary: AuditSummary? = null,
    val error: String? = null,
    val notice: String? = null,
    val backupPreview: FullBackupResult? = null,
    val backupPath: String? = null,
    /** A protected backup was chosen: its password is being asked for. */
    val protectedBackup: String? = null,
    val backupSecretError: String? = null,
    val providerDefinitionCheck: ProviderDefinitionCheck? = null,
)

class SettingsViewModel(
    private val engine: SettingsEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
) : LedgerScreen {
    private val mutableState = MutableStateFlow(SettingsUiState(loading = true))
    private val refreshLoads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = refreshLoads
    private val providerChecks = LatestLoad(scope)
    /** Kept out of the state: it is typed once and used for the restore after the preview. */
    private var backupSecret: String? = null
    val state: StateFlow<SettingsUiState> = mutableState.asStateFlow()
    private val currencyRefreshCoordinator = CurrencyRefreshCoordinator(
        engine = engine,
        scope = scope,
        requestFactory = ::buildCurrencyRefreshRequest,
        onSuccess = { result -> handleCurrencyRefreshSuccess(result) },
        onFailure = ::handleCurrencyRefreshFailure,
    )

    override fun refresh() = refresh(preserveNotice = null)

    /**
     * The ledger changed: open dialogs, drafts and the message on screen stay as they are.
     */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        load(quiet = true, reportFailure = reportFailure)
        return true
    }

    /**
     * Reloads the screen. [preserveError] keeps a provider diagnostic (for example an
     * HTTP 401 from a test or refresh) visible instead of clearing it with the reload.
     */
    private fun refresh(preserveNotice: String?, preserveError: String? = null) {
        mutableState.value = mutableState.value.copy(loading = true, error = preserveError, notice = preserveNotice)
        load()
    }

    private fun load(quiet: Boolean = false, reportFailure: Boolean = true) {
        refreshLoads.launch(quiet = quiet, reportFailure = reportFailure, onFailure = { error ->
            if (quiet) showLoadError(error) else showError(error)
        }) { isCurrent ->
            val snapshot = engine.settingsSnapshot()
            if (!isCurrent()) return@launch
            val current = mutableState.value
            mutableState.value = current.copy(
                loading = refreshLoads.loadingAfter(current.loading),
                error = refreshLoads.errorAfter(current.error),
                currencyProviderUpdating = quiet && current.currencyProviderUpdating,
                wallets = snapshot.wallets,
                walletColorPalette = snapshot.walletColorPalette,
                walletIconCatalog = snapshot.walletIconCatalog.ifEmpty {
                    listOf("wallet", "cash", "card", "bank", "savings", "investment")
                },
                baseCurrency = snapshot.baseCurrency,
                supportedCurrencies = snapshot.supportedCurrencies.ifEmpty { listOf(snapshot.baseCurrency) },
                currencyRates = snapshot.currencyRates,
                currencyRefreshStatus = snapshot.currencyRefreshStatus,
                currencyProviderStatuses = snapshot.currencyProviderStatuses,
                currencyProviderDefinitions = snapshot.currencyProviderDefinitions,
                currencyProviderSettings = snapshot.currencyProviderSettings,
                currencyProviderCredentialStatuses = snapshot.credentialStatuses,
                exchangeRateCredentialStatus = snapshot.credentialStatuses[EXCHANGE_RATE_PROVIDER_ID] ?: "Missing",
            )
        }
    }

    /** Asks the engine what is wrong with the custom provider form as it is now typed. */
    fun checkCurrencyProvider(request: CurrencyProviderDefinitionRequest) {
        providerChecks.launch(
            onFailure = { error ->
                mutableState.value = mutableState.value.copy(
                    providerDefinitionCheck = ProviderDefinitionCheck(
                        request,
                        listOf(error.message ?: error::class.simpleName ?: "Unknown error"),
                    ),
                )
            },
        ) { isCurrent ->
            val problems = engine.checkCurrencyProviderDefinition(request)
            if (!isCurrent()) return@launch
            mutableState.value = mutableState.value.copy(
                providerDefinitionCheck = ProviderDefinitionCheck(request, problems),
            )
        }
    }

    fun clearFeedback() {
        mutableState.value = mutableState.value.copy(error = null, notice = null)
    }

    /** The entry of an open window is no longer in the ledger: the window has closed. */
    fun reportEntryGone() {
        mutableState.value = mutableState.value.copy(error = null, notice = ENTRY_GONE_NOTICE)
    }

    fun clearNotice() {
        mutableState.value = mutableState.value.copy(notice = null)
    }

    fun startCurrencyRefresh(autoUpdate: Boolean, intervalMinutes: Int) {
        currencyRefreshCoordinator.start(autoUpdate, intervalMinutes)
    }

    fun stopCurrencyRefresh() {
        currencyRefreshCoordinator.stop()
    }

    fun refreshCurrencyRates() {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            try {
                currencyRefreshCoordinator.refreshNow()
            } catch (error: CancellationException) {
                throw error
            } catch (_: Throwable) {
                // Already shown through the coordinator's failure callback.
            }
        }
    }

    fun setBaseCurrency(currency: String) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.setBaseCurrency(currency) }
                .onSuccess { refresh() }
                .onFailure(::showError)
        }
    }

    fun saveCurrencyRate(baseCurrency: String, currency: String, rate: String, effectiveDate: String, source: String) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.upsertCurrencyRate(baseCurrency, currency, rate, effectiveDate, source) }
                .onSuccess { refresh("Currency rate saved") }
                .onFailure(::showError)
        }
    }

    fun deleteCurrencyRate(rateId: Long) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.deleteCurrencyRate(rateId) }
                .onSuccess { refresh("Currency rate deleted") }
                .onFailure(::showError)
        }
    }

    fun saveCurrencyProvider(request: CurrencyProviderDefinitionRequest) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.upsertCurrencyProviderDefinition(request) }
                .onSuccess { refresh("Provider saved; test connection to activate it") }
                .onFailure(::showError)
        }
    }

    fun deleteCurrencyProvider(providerId: String) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.deleteCurrencyProviderDefinition(providerId) }
                .onSuccess { refresh("Provider deleted") }
                .onFailure(::showError)
        }
    }

    fun setCurrencyProviderMode(request: CurrencyProviderSettingRequest) {
        mutableState.value = mutableState.value.copy(currencyProviderUpdating = true, error = null, notice = null)
        launchSafely {
            runCatching {
                engine.upsertCurrencyProviderSetting(request)
                engine.currencyProviderSettings() to engine.currencyProviderStatuses()
            }
                .onSuccess { (settings, statuses) ->
                    mutableState.value = mutableState.value.copy(
                        currencyProviderUpdating = false,
                        currencyProviderSettings = settings,
                        currencyProviderStatuses = statuses,
                        error = null,
                        notice = "Provider mode updated",
                    )
                }
                .onFailure(::showError)
        }
    }

    fun testCurrencyProvider(request: CurrencyProviderTestRequest) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                // A secure-storage failure must end in an error, not a screen stuck loading.
                val resolvedRequest = if (request.apiKey.isBlank()) {
                    request.copy(apiKey = engine.resolveCurrencyProviderCredential(request.providerId))
                } else {
                    request
                }
                engine.testCurrencyProvider(resolvedRequest)
            }
                .onSuccess { result ->
                    refresh(
                        preserveNotice = if (result.activated) "Provider test succeeded" else "Provider test failed",
                        preserveError = ratesFailure(result.diagnostic),
                    )
                }
                .onFailure(::showError)
        }
    }

    fun saveCurrencyProviderCredential(providerId: String, secret: String) {
        if (secret.isBlank()) {
            showError(IllegalArgumentException("API key is required"))
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.setCurrencyProviderCredential(providerId, secret.trim()) }
                .onSuccess { refresh("Credential saved") }
                .onFailure(::showError)
        }
    }

    /** [secret]: the password or the recovery key of a protected backup, once it was asked for. */
    fun previewBackup(path: String?, secret: String? = null) {
        val normalized = path?.trim().orEmpty()
        if (normalized.isEmpty()) return showError(IllegalArgumentException("Backup file is required"))
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { engine.previewFullBackup(normalized, secret) }
                .onSuccess { result ->
                    backupSecret = secret
                    mutableState.value = mutableState.value.copy(
                        loading = false,
                        backupPreview = result,
                        backupPath = normalized,
                        protectedBackup = null,
                        backupSecretError = null,
                    )
                }.onFailure { error ->
                    if (error is BackupSecretException) {
                        mutableState.value = mutableState.value.copy(
                            loading = false,
                            protectedBackup = normalized,
                            backupSecretError = if (error.wrong) error.message else null,
                        )
                    } else {
                        cancelBackupPreview()
                        showError(error)
                    }
                }
        }
    }

    fun cancelBackupPreview() {
        backupSecret = null
        mutableState.value = mutableState.value.copy(
            backupPreview = null,
            backupPath = null,
            protectedBackup = null,
            backupSecretError = null,
            error = null,
        )
    }

    fun restoreBackup() {
        val path = mutableState.value.backupPath ?: return showError(IllegalArgumentException("Backup file is required"))
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = engine.importFullBackup(path, backupSecret)
                val baseCurrency = engine.baseCurrency()
                val wallets = engine.listWalletsForSettings()
                result to (baseCurrency to wallets)
            }.onSuccess { (result, data) ->
                backupSecret = null
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    wallets = data.second,
                    baseCurrency = data.first,
                    backupPreview = null,
                    backupPath = null,
                        notice = "Backup restored: ${result.recordRows} operations, ${result.assetRows} assets, ${result.goalRows} goals, ${result.distributionRows} Distribution entries",
                )
            }.onFailure(::showError)
        }
    }

    /** With a [password] the copy is protected, otherwise anyone can read it. */
    fun exportBackup(path: String?, password: String? = null) {
        val normalized = path?.trim().orEmpty()
        if (normalized.isEmpty()) return showError(IllegalArgumentException("Backup file is required"))
        exportBackup(SaveTarget(normalized), password)
    }

    fun exportBackup(target: SaveTarget, password: String?) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { target.write { path -> engine.exportFullBackup(path, password) } }
                .onSuccess { result ->
                    mutableState.value = mutableState.value.copy(
                        loading = false,
                        notice = "Backup exported: ${result.recordRows} operations, ${result.assetRows} assets, ${result.goalRows} goals, ${result.distributionRows} Distribution entries",
                    )
                }.onFailure(::showError)
        }
    }

    /** The page with the copies is open: one may have been made since it was last. */
    fun readAutomaticBackups() {
        launchSafely {
            val copies = runCatching { engine.automaticBackups() }.getOrDefault(emptyList())
            mutableState.value = mutableState.value.copy(automaticBackups = copies)
        }
    }

    fun saveAutomaticBackup(copy: AutomaticBackup, target: SaveTarget) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching { target.write { path -> engine.saveAutomaticBackup(copy.path, path) } }
                .onSuccess {
                    mutableState.value = mutableState.value.copy(loading = false, notice = "The copy was saved to ${target.shownAs}")
                }.onFailure(::showError)
        }
    }

    fun createWallet(request: CreateWalletRequest) {
        val validationError = SettingsValidation.validateWalletFields(
            name = request.name,
            currency = request.currency,
            initialBalance = request.initialBalance,
            baseCurrency = mutableState.value.baseCurrency,
        )
        if (validationError != null) {
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                engine.createWallet(request.copy(initialBalance = request.initialBalance.ifBlank { "0" }))
                refresh("Wallet created")
            }.onFailure(::showError)
        }
    }

    fun updateWalletProfile(request: UpdateWalletProfileRequest) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                engine.updateWalletProfile(request)
                refresh("Wallet profile saved")
            }.onFailure(::showError)
        }
    }

    fun deleteWallet(walletId: Long) {
        if (walletId <= 0) {
            mutableState.value = mutableState.value.copy(error = "Wallet is required", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = engine.deleteWallet(walletId)
                refresh(walletDeleteNotice(result.action))
            }.onFailure(::showError)
        }
    }

    fun runAudit() {
        mutableState.value = mutableState.value.copy(auditRunning = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val findings = engine.runAudit()
                val summary = findings.toAuditSummary()
                mutableState.value = mutableState.value.copy(
                    auditRunning = false,
                    auditFindings = findings,
                    auditSummary = summary,
                    error = null,
                    notice = "Audit completed: ${summary.errors} errors, ${summary.warnings} warnings",
                )
            }.onFailure(::showError)
        }
    }

    /** A save, a provider test or an audit running next to a quiet reload goes on. */
    private fun showLoadError(error: Throwable) {
        mutableState.value = mutableState.value.copy(
            loading = refreshLoads.loadingAfter(mutableState.value.loading),
            error = error.message ?: error::class.simpleName ?: "Unknown error",
        )
    }

    private fun showError(error: Throwable) {
        mutableState.value = mutableState.value.copy(
            loading = false,
            currencyProviderUpdating = false,
            auditRunning = false,
            error = error.message ?: error::class.simpleName ?: "Unknown error",
            notice = null,
        )
    }

    private suspend fun buildCurrencyRefreshRequest(): CurrencyRefreshRequest {
        val date = DateValidation.formatYmd(currentLedgerDate())
        val providers = runCatching { engine.currencyProviderStatuses() }.getOrDefault(emptyList())
        val settings = runCatching { engine.currencyProviderSettings() }.getOrDefault(emptyList())
        val builtinProviderIds = setOf("nbk", "exchange_rate", "cbr", "static", "cache")
        val explicitBuiltinChoice = settings.any { it.providerId in builtinProviderIds }
        val primary = settings.firstOrNull { it.primaryEnabled || it.mode == "primary" }?.providerId
            ?: if (explicitBuiltinChoice) "" else providers.firstOrNull { it.selected && it.name !in OFFLINE_PROVIDERS }?.name ?: "nbk"
        val fallback = settings.firstOrNull {
            it.providerId != primary && (it.fallbackEnabled || it.mode == "fallback")
        }?.providerId
            ?: if (explicitBuiltinChoice) "" else providers.firstOrNull {
                it.name == "exchange_rate" && it.name != primary
            }?.name.orEmpty()
        return CurrencyRefreshRequest(
            refreshId = "desktop-${date}-${Random.nextLong().toString(16)}",
            backend = "rust",
            baseCurrency = engine.baseCurrency(),
            primaryProvider = primary,
            fallbackProvider = fallback,
            effectiveDate = date,
            fetchedAt = currentUtcTimestamp(),
            apiKey = refreshCredential(primary),
            fallbackApiKey = refreshCredential(fallback),
        )
    }

    private suspend fun refreshCredential(providerId: String): String =
        if (providerId == "exchange_rate" || providerId.startsWith("custom:")) {
            runCatching { engine.resolveCurrencyProviderCredential(providerId) }.getOrDefault("")
        } else {
            ""
        }

    private suspend fun handleCurrencyRefreshSuccess(result: CurrencyRefreshResult) {
        refresh(
            preserveNotice = "Currency refresh completed: ${result.ratesCount} rates".takeIf { result.status != "error" },
            preserveError = ratesFailure(result.diagnostic),
        )
    }

    private suspend fun handleCurrencyRefreshFailure(error: Throwable) {
        showError(error)
    }

    private fun launchSafely(block: suspend () -> Unit) {
        try {
            scope.launch { block() }
        } catch (error: Throwable) {
            showError(error)
        }
    }

    private fun walletDeleteNotice(action: String): String =
        when (action) {
            "hard_deleted" -> "Wallet deleted"
            "soft_deleted" -> "Wallet deactivated"
            else -> "Wallet updated"
        }
}

private fun List<AuditFinding>.toAuditSummary(): AuditSummary {
    val errors = count { it.severity.equals("error", ignoreCase = true) }
    val warnings = count { it.severity.equals("warning", ignoreCase = true) }
    val ok = count { it.severity.equals("ok", ignoreCase = true) }
    return AuditSummary(errors = errors, warnings = warnings, ok = ok, total = size)
}

/** Why the providers gave no rates: the reason, then their own answers for "Details". Null when they did. */
internal fun ratesFailure(diagnostic: String): String? {
    if (diagnostic.isBlank()) return null
    // The first answer is that of the chosen provider: a spare one without a key is not why it failed.
    val needsKey = MISSING_KEY_ANSWERS.any { it in diagnostic.substringBefore("; ") }
    val reason =
        if (needsKey) "The rates could not be loaded: the provider needs an API key" else "The rates could not be loaded"
    return "$reason\n$diagnostic"
}

/** They ask nobody for rates. After one refresh without a network they would stay chosen for good. */
private val OFFLINE_PROVIDERS = setOf("static", "cache")

/** What the engine says of a provider without its key. */
private val MISSING_KEY_ANSWERS = listOf("ExchangeRate API key is required", "Provider credentials are missing")
