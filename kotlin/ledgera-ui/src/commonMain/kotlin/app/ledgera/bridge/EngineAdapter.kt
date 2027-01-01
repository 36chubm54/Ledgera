package app.ledgera.bridge

import app.ledgera.model.AutomaticBackup
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.ReportPdfPalette
import app.ledgera.model.CreateDebtRequest
import app.ledgera.model.CreateBudgetRequest
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.CreateTransferRequest
import app.ledgera.model.CreateTransferResult
import app.ledgera.model.CurrencyTransferRequest
import app.ledgera.model.CurrencyTransferQuote
import app.ledgera.model.CurrencyTransferResult
import app.ledgera.model.CreateWalletRequest
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.UpdateWalletProfileRequest
import app.ledgera.model.FullBackupResult
import app.ledgera.model.AuditFinding
import app.ledgera.model.AddMandatoryToRecordsRequest
import app.ledgera.model.DebtItem
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.EngineStatus
import app.ledgera.model.CreateMandatoryTemplateRequest
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationDeleteResult
import app.ledgera.model.OperationExportResult
import app.ledgera.model.OperationImportResult
import app.ledgera.model.OperationRecord
import app.ledgera.model.OperationSuggestions
import app.ledgera.model.TagColor
import app.ledgera.model.ConfirmPaymentRequest
import app.ledgera.model.PaymentPreview
import app.ledgera.model.PendingPaymentList
import app.ledgera.model.SkipPaymentRequest
import app.ledgera.model.MandatoryExportResult
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.RegisterDebtPaymentRequest
import app.ledgera.model.UpdateDebtRequest
import app.ledgera.model.ReportFilters
import app.ledgera.model.ReportResult
import app.ledgera.model.ReportExportResult
import app.ledgera.model.AnalyticsFilters
import app.ledgera.model.AnalyticsSnapshot
import app.ledgera.model.TransferDetails
import app.ledgera.model.UpdateMandatoryTemplateRequest
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.model.UpdateTransferRequest
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.model.UpdateTransferResult
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
import app.ledgera.model.WalletDeleteResult
import app.ledgera.model.WalletSettingsItem
import app.ledgera.model.CurrencyRate
import app.ledgera.model.CurrencyRefreshRequest
import app.ledgera.model.CurrencyRefreshResult
import app.ledgera.model.CurrencyRefreshStatus
import app.ledgera.model.CurrencyRateSnapshot
import app.ledgera.model.CurrencyProviderStatus
import app.ledgera.model.CurrencyProviderDefinition
import app.ledgera.model.CurrencyProviderDefinitionRequest
import app.ledgera.model.CurrencyProviderSetting
import app.ledgera.model.CurrencyProviderSettingRequest
import app.ledgera.model.CurrencyProviderTestRequest
import app.ledgera.model.CurrencyProviderTestResult
import app.ledgera.model.CreateDistributionItemRequest
import app.ledgera.model.CreateDistributionSubitemRequest
import app.ledgera.model.DistributionFrozenRow
import app.ledgera.model.DistributionItem
import app.ledgera.model.DistributionMonthlyResult
import app.ledgera.model.DistributionSubitem
import app.ledgera.model.DistributionValidationError
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardGoal
import app.ledgera.model.GoalAmount
import app.ledgera.model.GoalMoney
import app.ledgera.model.GoalRequest
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.MandatoryTemplateQuote
import app.ledgera.model.MandatoryTemplateQuoteRequest
import app.ledgera.model.OperationsSnapshot
import app.ledgera.model.SettingsSnapshot
import app.ledgera.model.EXCHANGE_RATE_PROVIDER_ID
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.model.CloudAccess
import app.ledgera.model.CloudAccount
import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.CloudPairing
import app.ledgera.model.CloudSignIn
import app.ledgera.model.CloudStatus
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SavedLedger
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncAskLook
import app.ledgera.model.SyncAskProgress
import app.ledgera.model.SyncAskStarted
import app.ledgera.model.SyncAskWant
import app.ledgera.model.SyncAsked
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncLoading
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncPairing
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncPeerResult
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentLedgerDate
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * Which state of the ledger a screen shows. The [day] belongs to it: overdue debts, budgets
 * and waiting payments change at midnight without anything being written.
 */
data class LedgerVersion(val revision: Long, val day: String)

/** A row that can be named by a key. */
enum class KeyedRow { Record, Debt, MandatoryTemplate, Budget }

/** Says when the ledger's data changed, whoever changed it (ADR 0010). */
interface LedgerSource {
    /** Grows with every change made here or received from another device. */
    val ledgerRevision: StateFlow<Long> get() = UNCHANGING_LEDGER

    /**
     * The key that a row listed at the revision [since] has now: local ids are renumbered. Null
     * when the row is gone or can no longer be told. Answers from memory, at once.
     */
    fun currentRowKey(row: KeyedRow, key: String, since: Long): String? = key

    companion object {
        private val UNCHANGING_LEDGER = MutableStateFlow(0L)
    }
}

fun LedgerSource.currentVersion(): LedgerVersion =
    LedgerVersion(ledgerRevision.value, DateValidation.formatYmd(currentLedgerDate()))

interface RuntimeEngine {
    suspend fun status(): EngineStatus

    /** Lets go of the ledger file. No call may follow. */
    suspend fun close() = Unit
}

interface ReportsEngine : LedgerSource {
    suspend fun generateReport(filters: ReportFilters): ReportResult = error("Reports generation is unavailable")
    suspend fun reportWallets(): List<WalletOption> = emptyList()
    suspend fun reportCategories(): List<String> = emptyList()
    suspend fun reportTags(): List<String> = emptyList()
    suspend fun reportTagColors(): Map<String, String> = emptyMap()
    suspend fun exportReportCsv(filters: ReportFilters, path: String): ReportExportResult = error("Reports export is unavailable")
    suspend fun exportReportXlsx(filters: ReportFilters, path: String): ReportExportResult = error("Reports export is unavailable")
    suspend fun exportReportPdf(filters: ReportFilters, path: String, palette: ReportPdfPalette? = null): ReportExportResult =
        error("Reports export is unavailable")
}

interface AnalyticsEngine : LedgerSource {
    suspend fun generateAnalyticsSnapshot(filters: AnalyticsFilters): AnalyticsSnapshot =
        error("Analytics generation is unavailable")
    suspend fun listAnalyticsCategories(periodStart: String, periodEnd: String): List<String> = emptyList()
    suspend fun listAnalyticsTags(periodStart: String, periodEnd: String): List<String> = emptyList()
    suspend fun listAnalyticsMonths(): List<String> = emptyList()
    suspend fun listAnalyticsYears(): List<String> = emptyList()
}

interface DashboardEngine : LedgerSource {
    suspend fun dashboardSnapshot(): DashboardSnapshot = error("Dashboard is unavailable")
    suspend fun dashboardAssets(activeOnly: Boolean = true): List<DashboardAsset> = emptyList()
    suspend fun createDashboardAsset(name: String, category: String, currency: String, value: String, snapshotDate: String, note: String): DashboardAsset = error("Dashboard is unavailable")
    suspend fun updateDashboardAsset(assetId: Long, name: String, category: String, currency: String, value: String, snapshotDate: String, note: String): DashboardAsset = error("Dashboard is unavailable")
    suspend fun addDashboardAssetSnapshot(assetId: Long, value: String, snapshotDate: String, note: String): DashboardAsset = error("Dashboard is unavailable")
    suspend fun addDashboardAssetSnapshots(updates: List<DashboardAssetSnapshotUpdate>, snapshotDate: String): List<DashboardAsset> = error("Dashboard is unavailable")
    suspend fun activateDashboardAsset(assetId: Long): DashboardAsset = error("Dashboard is unavailable")
    /** The asset counts only in the months before that of [day] (YYYY-MM-DD). */
    suspend fun deactivateDashboardAsset(assetId: Long, day: String): DashboardAsset = error("Dashboard is unavailable")
    /** The asset leaves the lists and totals; its snapshots stay in the months before that of [day]. */
    suspend fun deleteDashboardAsset(assetId: Long, day: String) = Unit
    /** Removes the asset with its snapshots, from the past months too. */
    suspend fun eraseDashboardAsset(assetId: Long) = Unit
    suspend fun dashboardGoals(): List<DashboardGoal> = emptyList()
    suspend fun createDashboardGoal(request: GoalRequest): DashboardGoal = error("Dashboard is unavailable")
    suspend fun updateDashboardGoal(goalId: Long, request: GoalRequest): DashboardGoal = error("Dashboard is unavailable")
    /** What a goal in [currency] would count now, before it is saved. */
    suspend fun dashboardGoalAmount(currency: String, money: GoalMoney?): GoalAmount = error("Dashboard is unavailable")
    suspend fun setDashboardGoalCompleted(goalId: Long, completed: Boolean) = Unit
    suspend fun deleteDashboardGoal(goalId: Long) = Unit
}

/** Warns before operations are deleted. */
interface DeletionEngine : LedgerSource {
    /** The wallets that may not go below zero and will, once these operations are deleted. */
    suspend fun overdraftsAfterDelete(recordIds: List<Long>, transferIds: List<Long>): List<WalletOverdraft> = emptyList()
}

/** Nothing when the balance cannot be told (a currency without a rate): the warning never stands in the way of deleting. */
suspend fun DeletionEngine.overdraftWarnings(recordIds: List<Long>, transferIds: List<Long> = emptyList()): List<WalletOverdraft> =
    try {
        overdraftsAfterDelete(recordIds, transferIds)
    } catch (error: CancellationException) {
        throw error
    } catch (_: Exception) {
        emptyList()
    }

interface OperationsEngine : DeletionEngine {
    suspend fun baseCurrency(): String
    suspend fun listRecords(filter: OperationFilter): List<OperationRecord>
    suspend fun getRecord(recordId: Long): OperationRecord?
    suspend fun createRecord(request: CreateOperationRequest): OperationRecord
    suspend fun createRecordWithTagColors(request: CreateOperationRequest): OperationRecord
    suspend fun updateRecord(recordId: Long, request: UpdateOperationRequest): OperationRecord
    suspend fun updateRecordWithTagColors(recordId: Long, request: UpdateOperationRequest): OperationRecord
    suspend fun deleteRecord(recordId: Long): Boolean
    suspend fun createTransfer(request: CreateTransferRequest): CreateTransferResult
    suspend fun createCurrencyTransfer(request: CurrencyTransferRequest): CurrencyTransferResult = error("Currency transfers are unavailable")
    suspend fun quoteCurrencyTransfer(request: CurrencyTransferRequest): CurrencyTransferQuote = error("Currency transfer quotes are unavailable")
    suspend fun getTransfer(transferId: Long): TransferDetails?
    suspend fun updateTransfer(transferId: Long, request: UpdateTransferRequest): UpdateTransferResult
    suspend fun deleteTransfer(transferId: Long): Boolean
    suspend fun deleteAllOperations(): OperationDeleteResult
    suspend fun deleteOperationsSelection(recordIds: List<Long>, transferIds: List<Long>): OperationDeleteResult
    suspend fun previewImportRecordsCsv(path: String): OperationImportResult
    suspend fun importRecordsCsv(path: String): OperationImportResult
    suspend fun exportRecordsCsv(path: String): OperationExportResult
    suspend fun previewImportRecordsXlsx(path: String): OperationImportResult
    suspend fun importRecordsXlsx(path: String): OperationImportResult
    suspend fun exportRecordsXlsx(path: String): OperationExportResult
    suspend fun listTags(): List<String>
    suspend fun listCategories(recordType: String): List<String>
    suspend fun listRecordNotes(recordType: String? = null): List<String>
    suspend fun operationSuggestions(): OperationSuggestions
    suspend fun listTagColors(): List<TagColor>
    suspend fun tagColorPalette(): List<String>
    suspend fun listWallets(): List<WalletOption>
    suspend fun walletCurrentBalances(): List<WalletOption> = emptyList()
    suspend fun walletBalanceSeries(days: Int): List<WalletBalanceSeries> = emptyList()

    /**
     * Everything the Operations screen shows. The Rust adapter reads it in one engine
     * call; this default composes the single calls, for adapters that only have those.
     * Wallets carry current-rate balances, or say which rates are missing, when the engine
     * has them, and only then come with sparkline series. Suggestions, tag colors and the palette are null when
     * they cannot be read; any other failure fails the snapshot.
     */
    suspend fun operationsSnapshot(filter: OperationFilter, sparklineDays: Int): OperationsSnapshot {
        val currentWallets = walletCurrentBalances()
        val wallets = currentWallets.ifEmpty { listWallets() }
        val walletSeries = if (currentWallets.isEmpty()) {
            emptyList()
        } else {
            runCatching { walletBalanceSeries(sparklineDays) }.getOrDefault(emptyList())
        }
        return OperationsSnapshot(
            baseCurrency = baseCurrency(),
            records = listRecords(filter),
            wallets = wallets,
            walletSeries = walletSeries,
            suggestions = runCatching { operationSuggestions() }.getOrNull(),
            tagColors = runCatching { listTagColors() }.getOrNull(),
            tagPalette = runCatching { tagColorPalette() }.getOrNull(),
        )
    }
}

interface SettingsEngine : LedgerSource {
    suspend fun baseCurrency(): String
    suspend fun setBaseCurrency(currency: String): String = error("Currency settings are unavailable")
    suspend fun supportedCurrencies(): List<String> = emptyList()
    suspend fun currencyRates(): List<CurrencyRate> = emptyList()
    suspend fun upsertCurrencyRate(baseCurrency: String, currency: String, rate: String, effectiveDate: String, source: String): CurrencyRate = error("Currency settings are unavailable")
    suspend fun deleteCurrencyRate(rateId: Long): Boolean = false
    suspend fun refreshCurrencyRates(request: CurrencyRefreshRequest): CurrencyRefreshResult = error("Currency refresh is unavailable")
    suspend fun currencyRefreshStatus(): CurrencyRefreshStatus = error("Currency refresh status is unavailable")
    suspend fun currencyRateSnapshots(): List<CurrencyRateSnapshot> = emptyList()
    suspend fun currencyProviderStatuses(): List<CurrencyProviderStatus> = emptyList()
    suspend fun currencyProviderDefinitions(): List<CurrencyProviderDefinition> = emptyList()
    suspend fun currencyProviderSettings(): List<CurrencyProviderSetting> = emptyList()
    suspend fun currencyProviderCredentialStatus(providerId: String): String = "Missing"
    suspend fun resolveCurrencyProviderCredential(providerId: String): String = ""
    suspend fun setCurrencyProviderCredential(providerId: String, secret: String): String = error("Credential storage is unavailable")
    suspend fun upsertCurrencyProviderSetting(request: CurrencyProviderSettingRequest): CurrencyProviderSetting = error("Currency provider settings are unavailable")
    suspend fun upsertCurrencyProviderDefinition(request: CurrencyProviderDefinitionRequest): CurrencyProviderDefinition = error("Currency provider settings are unavailable")
    suspend fun deleteCurrencyProviderDefinition(providerId: String): Boolean = false
    /** Every problem saving [request] would hit; empty means it can be saved. */
    suspend fun checkCurrencyProviderDefinition(request: CurrencyProviderDefinitionRequest): List<String> = emptyList()
    suspend fun testCurrencyProvider(request: CurrencyProviderTestRequest): CurrencyProviderTestResult = error("Currency provider test is unavailable")
    suspend fun listWalletsForSettings(): List<WalletSettingsItem>
    suspend fun createWallet(request: CreateWalletRequest): WalletSettingsItem
    suspend fun updateWalletProfile(request: UpdateWalletProfileRequest): WalletSettingsItem = error("Wallet profile editing is unavailable")
    suspend fun walletColorPalette(): List<String> = emptyList()
    suspend fun walletIconCatalog(): List<String> = listOf("wallet", "cash", "card", "bank", "savings", "investment")
    suspend fun setSystemWalletInitialBalance(initialBalance: String): WalletSettingsItem = error("Initial balance setup is unavailable")
    suspend fun setSystemWalletDetails(name: String, initialBalance: String): WalletSettingsItem = error("Initial system wallet setup is unavailable")
    /** True on the first launch of a ledger the engine just created (no base currency chosen yet). */
    suspend fun initialSetupPending(): Boolean = false
    /** Base currency plus the system wallet's name and starting balance, in one engine transaction. */
    suspend fun completeInitialSetup(input: app.ledgera.settings.InitialSetupInput): WalletSettingsItem = error("Initial setup is unavailable")
    suspend fun deleteWallet(walletId: Long): WalletDeleteResult
    suspend fun runAudit(): List<AuditFinding>
    /** [secret]: the password or the recovery key of a protected backup, asked for by BackupSecretException. */
    suspend fun previewFullBackup(path: String, secret: String? = null): FullBackupResult = error("Full backup preview is unavailable")
    suspend fun importFullBackup(path: String, secret: String? = null): FullBackupResult = error("Full backup restore is unavailable")
    /** The copies of entries that the data of a sync group replaced, the newest first. */
    suspend fun automaticBackups(): List<AutomaticBackup> = emptyList()
    suspend fun saveAutomaticBackup(path: String, target: String): Unit = error("Full backup export is unavailable")
    /** With a [password] the copy is protected; one of an encrypted ledger opens with its recovery key too. */
    suspend fun exportFullBackup(path: String, password: String? = null): FullBackupResult = error("Full backup export is unavailable")

    /**
     * Everything the Settings screen reads. The Rust adapter reads the engine part in one
     * call; this default composes the single calls. Base currency, wallets, currencies and
     * rates must load; the other parts fall back to empty when they cannot be read.
     */
    suspend fun settingsSnapshot(): SettingsSnapshot {
        val baseCurrency = baseCurrency()
        val wallets = listWalletsForSettings()
        val walletColorPalette = runCatching { walletColorPalette() }.getOrDefault(emptyList())
        val walletIconCatalog = runCatching { walletIconCatalog() }.getOrDefault(emptyList())
        val currencies = supportedCurrencies()
        val rates = currencyRates()
        val refreshStatus = runCatching { currencyRefreshStatus() }.getOrNull()
        val providerStatuses = runCatching { currencyProviderStatuses() }.getOrDefault(emptyList())
        val providerDefinitions = runCatching { currencyProviderDefinitions() }.getOrDefault(emptyList())
        val providerSettings = runCatching { currencyProviderSettings() }.getOrDefault(emptyList())
        return SettingsSnapshot(
            baseCurrency = baseCurrency,
            wallets = wallets,
            walletColorPalette = walletColorPalette,
            walletIconCatalog = walletIconCatalog,
            supportedCurrencies = currencies,
            currencyRates = rates,
            currencyRefreshStatus = refreshStatus,
            currencyProviderStatuses = providerStatuses,
            currencyProviderDefinitions = providerDefinitions,
            currencyProviderSettings = providerSettings,
            credentialStatuses = credentialStatuses(providerDefinitions),
        )
    }
}

/** Credential status of every provider that needs one, plus the built-in exchange_rate. */
internal suspend fun SettingsEngine.credentialStatuses(
    definitions: List<CurrencyProviderDefinition>,
): Map<String, String> {
    val exchangeRate = runCatching {
        currencyProviderCredentialStatus(EXCHANGE_RATE_PROVIDER_ID)
    }.getOrDefault("Missing")
    return definitions
        .filter { it.authMode != "none" }
        .associate { definition ->
            definition.providerId to runCatching {
                currencyProviderCredentialStatus(definition.providerId)
            }.getOrDefault("Missing")
        } + (EXCHANGE_RATE_PROVIDER_ID to exchangeRate)
}

interface BudgetEngine : LedgerSource {
    suspend fun budgetScopeSuggestions(scopeType: String): List<String> = emptyList()
    suspend fun listBudgets(): List<BudgetItem> = emptyList()
    suspend fun listBudgetResults(today: String? = null): List<BudgetResultItem> = emptyList()
    suspend fun createBudget(request: CreateBudgetRequest): BudgetItem = error("Budgets are unavailable")
    suspend fun updateBudgetLimit(budgetId: Long, limitBase: String): BudgetItem = error("Budgets are unavailable")
    suspend fun deleteBudget(budgetId: Long): Boolean = false
}

interface DebtsEngine : DeletionEngine {
    suspend fun baseCurrency(): String
    suspend fun listWallets(): List<WalletOption>
    suspend fun listDebts(): List<DebtItem>
    suspend fun listDebtPayments(debtId: Long): List<DebtPaymentItem>
    suspend fun createDebt(request: CreateDebtRequest): DebtItem
    suspend fun updateDebt(request: UpdateDebtRequest): DebtItem
    suspend fun registerDebtPayment(request: RegisterDebtPaymentRequest): DebtPaymentItem
    suspend fun registerDebtWriteOff(request: RegisterDebtPaymentRequest): DebtPaymentItem
    suspend fun closeDebt(request: RegisterDebtPaymentRequest): DebtItem
    suspend fun deleteDebt(debtId: Long): Boolean
    suspend fun deleteDebtPayment(paymentId: Long, deleteLinkedRecord: Boolean): DebtItem
}

/** Auto-payments that wait for the user's decision; nothing is booked without it. */
interface PendingPaymentsEngine : LedgerSource {
    suspend fun baseCurrency(): String
    suspend fun listWallets(): List<WalletOption>
    suspend fun pendingPayments(today: String): PendingPaymentList = PendingPaymentList()
    suspend fun previewPayments(payments: List<ConfirmPaymentRequest>): List<PaymentPreview> =
        error("Auto-payments are unavailable")
    /** Books what can be booked and returns how many payments that was. */
    suspend fun confirmPayments(payments: List<ConfirmPaymentRequest>): Int = error("Auto-payments are unavailable")
    suspend fun skipPayments(payments: List<SkipPaymentRequest>): Unit = error("Auto-payments are unavailable")
    suspend fun markPaymentsReminded(date: String) = Unit
}

interface MandatoryEngine : PendingPaymentsEngine {
    override suspend fun baseCurrency(): String
    suspend fun operationSuggestions(): OperationSuggestions = OperationSuggestions()
    override suspend fun listWallets(): List<WalletOption>
    suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem>
    suspend fun getMandatoryTemplate(templateId: Long): MandatoryTemplateItem?
    suspend fun createMandatoryTemplate(request: CreateMandatoryTemplateRequest): MandatoryTemplateItem
    suspend fun quoteMandatoryTemplate(request: MandatoryTemplateQuoteRequest): MandatoryTemplateQuote =
        error("Mandatory template quotes are unavailable")
    suspend fun updateMandatoryTemplate(templateId: Long, request: UpdateMandatoryTemplateRequest): MandatoryTemplateItem
    suspend fun deleteMandatoryTemplate(templateId: Long): Boolean
    suspend fun deleteAllMandatoryTemplates(): Long
    suspend fun addMandatoryToRecords(request: AddMandatoryToRecordsRequest): OperationRecord
    suspend fun previewImportMandatoryCsv(path: String): MandatoryImportResult
    suspend fun importMandatoryCsv(path: String): MandatoryImportResult
    suspend fun exportMandatoryCsv(path: String): MandatoryExportResult
    suspend fun previewImportMandatoryXlsx(path: String): MandatoryImportResult
    suspend fun importMandatoryXlsx(path: String): MandatoryImportResult
    suspend fun exportMandatoryXlsx(path: String): MandatoryExportResult
}

interface DistributionEngine : LedgerSource {
    suspend fun distributionItems(activeOnly: Boolean = true): List<DistributionItem> = emptyList()
    suspend fun distributionSubitems(itemId: Long, activeOnly: Boolean = true): List<DistributionSubitem> = emptyList()
    suspend fun createDistributionItem(request: CreateDistributionItemRequest): DistributionItem = error("Distribution is unavailable")
    suspend fun createDistributionSubitem(request: CreateDistributionSubitemRequest): DistributionSubitem = error("Distribution is unavailable")
    suspend fun updateDistributionItemPct(itemId: Long, pct: Double): DistributionItem = error("Distribution is unavailable")
    suspend fun updateDistributionSubitemPct(subitemId: Long, pct: Double): DistributionSubitem = error("Distribution is unavailable")
    suspend fun updateDistributionItem(itemId: Long, name: String, pct: Double): DistributionItem = error("Distribution is unavailable")
    suspend fun updateDistributionSubitem(subitemId: Long, name: String, pct: Double): DistributionSubitem = error("Distribution is unavailable")
    suspend fun renameDistributionItem(itemId: Long, name: String): DistributionItem = error("Distribution is unavailable")
    suspend fun renameDistributionSubitem(subitemId: Long, name: String): DistributionSubitem = error("Distribution is unavailable")
    suspend fun updateDistributionItemOrder(itemId: Long, order: Long) = Unit
    suspend fun updateDistributionSubitemOrder(subitemId: Long, order: Long) = Unit
    suspend fun deleteDistributionItem(itemId: Long): Boolean = false
    suspend fun deleteDistributionSubitem(subitemId: Long): Boolean = false
    suspend fun validateDistribution(): List<DistributionValidationError> = emptyList()
    suspend fun distributionHistory(startMonth: String, endMonth: String): List<DistributionMonthlyResult> = emptyList()
    suspend fun distributionAvailableMonths(): List<String> = emptyList()
    suspend fun freezeClosedDistributionMonths(cutoffMonth: String): List<String> = emptyList()
    suspend fun isDistributionMonthFixed(month: String): Boolean = false
    suspend fun isDistributionMonthAutoFixed(month: String): Boolean = false
    suspend fun freezeDistributionMonth(month: String, autoFixed: Boolean = false): DistributionFrozenRow = error("Distribution is unavailable")
    suspend fun unfreezeDistributionMonth(month: String) = Unit
    suspend fun frozenDistributionRows(startMonth: String? = null, endMonth: String? = null): List<DistributionFrozenRow> = emptyList()
}

/**
 * Peer-to-peer sync over the local network (Rust `ledgera_engine_sync::p2p`).
 * Pairing returns the group key; the caller stores it in secure storage and
 * passes it back to [startSync] on the next launch.
 */
interface LocalSyncEngine {
    suspend fun startSync(request: SyncStartRequest): SyncStatus = error("Sync is unavailable")
    suspend fun stopSync() = Unit
    suspend fun setAutoSync(enabled: Boolean) = Unit
    /** The app is in front of the person again: looks for the devices and exchanges now. Does not wait for it. */
    suspend fun wakeSync() = Unit
    suspend fun syncStatus(): SyncStatus? = null
    suspend fun openSyncPairing(): SyncPairing = error("Sync is unavailable")
    suspend fun closeSyncPairing() = Unit
    suspend fun joinSyncGroup(address: String, code: String): SyncJoinResult = error("Sync is unavailable")
    /** Joins the group, replacing this ledger's entries with the group's after saving a backup of them. */
    suspend fun joinSyncGroupReplacing(address: String, code: String): SyncJoinResult = error("Sync is unavailable")
    /** Whether the ledger holds entries a person made: joining a group then asks to merge or replace them. */
    suspend fun ledgerHasEntries(): Boolean = false
    suspend fun syncNow(): List<SyncPeerResult> = emptyList()
    suspend fun syncWithPeer(deviceId: String): SyncPeerResult = error("Sync is unavailable")
    suspend fun restoreSyncConflict(id: Long): Unit = error("Sync is unavailable")
    suspend fun dismissSyncConflict(id: Long) = Unit
    suspend fun nearbySyncDevices(): List<SyncNearbyDevice> = emptyList()
    /** This device says that it is here, and those declined earlier may ask again. */
    suspend fun lookAroundForSync() = Unit
    /** Pairing by one tap: which way the ledger would go. Nothing shows on the other device yet. */
    suspend fun lookBeforeAsking(address: String): SyncAskLook = error("Sync is unavailable")
    /** Puts the question on the screen of the device [lookBeforeAsking] was last called for. */
    suspend fun askToPair(want: SyncAskWant): SyncAskStarted = error("Sync is unavailable")
    suspend fun askProgress(): SyncAskProgress = error("Sync is unavailable")
    /** After [SyncAskProgress.Allowed]: enters the other device's group, or hands this one's over. */
    suspend fun finishAsking(): SyncJoinResult = error("Sync is unavailable")
    suspend fun cancelAsking() = Unit
    suspend fun askedToPair(): SyncAsked? = null
    /** The group key to store when the other device enters this one's group; else it comes with [takeGivenGroup]. */
    suspend fun answerAsked(id: String, allow: Boolean): String? = error("Sync is unavailable")
    /** Once: what came of the group another device handed over. */
    suspend fun takeGivenGroup(): SyncJoinResult? = null
    /** How far the first load of a whole ledger is, also while [finishAsking] or [joinSyncGroup] runs; null = none. */
    suspend fun syncLoading(): SyncLoading? = null
    /**
     * Stops the first load the person began here. The call that waits for it fails with
     * [SyncErrorCode.LOAD_CANCELLED], and one that entered a group for it has left that again.
     */
    suspend fun cancelSyncLoad() = Unit
    /** The key of the group this device is in: known before the first load ends. */
    suspend fun syncGroupKey(): String? = null
    suspend fun syncPeers(): List<SyncPeer> = emptyList()
    /**
     * Starts a group of this device's own though the cloud account has other devices; returns its key
     * for secure storage. Without this choice [openSyncPairing] fails with [SyncErrorCode.GROUP_EXISTS].
     */
    suspend fun startSyncGroup(): String = error("Sync is unavailable")
    /** Leaves the group, and the cloud with this ledger. The ledger stays; the caller deletes the stored key. */
    suspend fun leaveSyncGroup() = Unit
    /**
     * Before [startSync]: devices were revoked while another profile was open. Returns the new group key,
     * which they never see; null when there was no group.
     */
    suspend fun followRevokes(groupKey: String, deviceIds: List<String>): String? = error("Sync is unavailable")
    /** Before joining: with the group of one of these it fails with [SyncErrorCode.LEDGER_ELSEWHERE]. */
    suspend fun knowOtherLedgers(others: List<ProfileGroup>) = Unit
    /**
     * Revokes a device: it is signed out of the cloud, and this one moves to a new group key, returned
     * for secure storage (null when this device is in no group).
     */
    suspend fun revokeSyncDevice(deviceId: String): String? = error("Sync is unavailable")
    suspend fun syncConflicts(): List<SyncConflict> = emptyList()
    /** Replaced edits still listed; [syncConflicts] returns the newest 100 of them. */
    suspend fun syncConflictCount(): Long = 0
    /** "Keep all as is": every replaced edit leaves the list. Returns how many. */
    suspend fun dismissAllSyncConflicts(): Long = 0
    /** "Restore all mine": restored and failed counts (failed ones refer to entries deleted since). */
    suspend fun restoreAllSyncConflicts(): Pair<Long, Long> = error("Sync is unavailable")
}

/**
 * Cloud sync through the relay (Rust `ledgera_engine_sync::relay`). It runs next to local-network
 * sync and uses its group key, so [LocalSyncEngine.startSync] comes first. Sign-in returns the
 * device token; the caller keeps it in secure storage and passes it to [startCloud].
 */
interface CloudSyncEngine {
    suspend fun requestCloudCode(server: String, email: String): Unit = error("Cloud sync is unavailable")
    suspend fun cloudSignIn(server: String, email: String, code: String): CloudSignIn = error("Cloud sync is unavailable")
    /** Starts "Sign in with Google": the consent page to open in the system browser. */
    suspend fun beginGoogleSignIn(server: String): String = error("Cloud sync is unavailable")
    /**
     * Waits (up to five minutes) for the browser to come back from Google and signs this device in.
     * The texts are what the browser tab shows afterwards.
     */
    suspend fun finishGoogleSignIn(signedInText: String, failedText: String): CloudSignIn = error("Cloud sync is unavailable")
    suspend fun cancelGoogleSignIn() = Unit
    /** [resume]: the person has just turned it on, so a ledger erased from the cloud comes back. */
    suspend fun startCloud(access: CloudAccess, resume: Boolean = false): CloudStatus = error("Cloud sync is unavailable")
    suspend fun stopCloud() = Unit
    /** As [LocalSyncEngine.wakeSync]. */
    suspend fun wakeCloud() = Unit
    suspend fun cloudStatus(): CloudStatus? = null
    /** The open profile stops using the cloud: the account's other devices no longer matter for its group. */
    suspend fun cloudUnused() = Unit
    /** Erases the open ledger from the cloud for every device; the ledgers on them stay. */
    suspend fun eraseCloudLedger(): Unit = error("Cloud sync is unavailable")
    suspend fun cloudAccount(access: CloudAccess): CloudAccount = error("Cloud sync is unavailable")
    /** Signs this device out with every profile; the ledgers and local-network sync stay. */
    suspend fun cloudSignOut(access: CloudAccess) = Unit
    /** Signs another device of the account out while the open profile does not use the cloud. */
    suspend fun cloudSignOutDevice(access: CloudAccess, deviceId: String) = Unit
    suspend fun deleteCloudAccount(access: CloudAccess): Unit = error("Cloud sync is unavailable")
    /** Sends this device's changes, then takes what waits: (sent, received). */
    suspend fun cloudSyncNow(): Pair<Long, Long> = 0L to 0L
    suspend fun openCloudPairing(): CloudPairing = error("Cloud sync is unavailable")
    suspend fun closeCloudPairing() = Unit
    /** Joins the group of the account's device that shows [code]; [replace] swaps this ledger's entries for the group's. */
    suspend fun joinCloudGroup(code: String, replace: Boolean): SyncJoinResult = error("Cloud sync is unavailable")
    /** A new recovery key, kept nowhere yet. */
    suspend fun newRecoveryKey(): String = error("Cloud sync is unavailable")
    /**
     * Keeps the group keys of [ledgers] on the server under [recoveryKey], in place of earlier copies.
     * Returns how many other ledgers of the account stay under the key they had.
     */
    suspend fun saveRecoveryKey(access: CloudAccess, recoveryKey: String, ledgers: List<SavedLedger>): Long =
        error("Cloud sync is unavailable")
    /** The ledgers of the account [recoveryKey] opens. Throws when there are none. */
    suspend fun savedLedgers(access: CloudAccess, recoveryKey: String): List<SavedLedger> =
        error("Cloud sync is unavailable")
    /** Under which recovery key each ledger of the account is saved: its number and an id of the key. */
    suspend fun recoveryKeyIds(access: CloudAccess): Map<String, String> = emptyMap()
    suspend fun deleteRecoveryKey(access: CloudAccess) = Unit
    /** The copy of the open ledger. */
    suspend fun recoveryKeyState(): RecoveryKeyState = RecoveryKeyState.NONE
    /** Joins the group of one of [savedLedgers] instead of pairing. */
    suspend fun restoreCloudGroup(saved: SavedLedger, replace: Boolean): SyncJoinResult = error("Cloud sync is unavailable")
}

interface EngineAdapter : RuntimeEngine, ReportsEngine, AnalyticsEngine, DashboardEngine, OperationsEngine, SettingsEngine, DebtsEngine, MandatoryEngine, BudgetEngine, DistributionEngine, LocalSyncEngine, CloudSyncEngine {
    override suspend fun currencyRates(): List<CurrencyRate> = emptyList()
    override suspend fun operationSuggestions(): OperationSuggestions = OperationSuggestions()
}
