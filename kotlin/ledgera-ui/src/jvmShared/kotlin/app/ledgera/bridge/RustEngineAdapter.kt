package app.ledgera.bridge

import app.ledgera.engine.AddMandatoryToRecordsRequest as NativeAddMandatoryToRecordsRequest
import app.ledgera.engine.CreateMandatoryTemplateRequest as NativeCreateMandatoryTemplateRequest
import app.ledgera.engine.CreateRecordRequest as NativeCreateRecordRequest
import app.ledgera.engine.CreateDebtRequest as NativeCreateDebtRequest
import app.ledgera.engine.CreateBudgetRequest as NativeCreateBudgetRequest
import app.ledgera.engine.CreateDistributionItemRequest as NativeCreateDistributionItemRequest
import app.ledgera.engine.CreateDistributionSubitemRequest as NativeCreateDistributionSubitemRequest
import app.ledgera.engine.CreateTransferRequest as NativeCreateTransferRequest
import app.ledgera.engine.CurrencyTransferRequest as NativeCurrencyTransferRequest
import app.ledgera.engine.CreateWalletRequest as NativeCreateWalletRequest
import app.ledgera.engine.CreateWalletProfileRequest as NativeCreateWalletProfileRequest
import app.ledgera.engine.WalletProfileRequest as NativeWalletProfileRequest
import app.ledgera.engine.LedgeraEngine
import app.ledgera.engine.SyncFailure
import app.ledgera.engine.SyncStartRequest as NativeSyncStartRequest
import app.ledgera.engine.SyncPeerResultDto
import app.ledgera.engine.SyncJoinResultDto
import app.ledgera.engine.SyncStatusDto
import app.ledgera.engine.RelayStatusDto
import app.ledgera.engine.SyncTableCountDto
import app.ledgera.engine.DashboardAssetSnapshotUpdate as NativeDashboardAssetSnapshotUpdate
import app.ledgera.engine.FullBackupResultDto
import app.ledgera.engine.MandatoryConfirmStateDto
import app.ledgera.engine.MandatoryExportResultDto
import app.ledgera.engine.MandatoryImportResultDto
import app.ledgera.engine.OperationExportResultDto
import app.ledgera.engine.OperationImportResultDto
import app.ledgera.engine.RecordFilterDto
import app.ledgera.engine.KeyedRowDto
import app.ledgera.engine.ReportFiltersDto as NativeReportFiltersDto
import app.ledgera.engine.AnalyticsFiltersDto as NativeAnalyticsFiltersDto
import app.ledgera.engine.ReportExportResultDto
import app.ledgera.engine.ReportPdfThemeDto
import app.ledgera.engine.RegisterDebtPaymentRequest as NativeRegisterDebtPaymentRequest
import app.ledgera.engine.UpdateDebtRequest as NativeUpdateDebtRequest
import app.ledgera.engine.UpdateMandatoryTemplateRequest as NativeUpdateMandatoryTemplateRequest
import app.ledgera.engine.UpdateRecordRequest as NativeUpdateRecordRequest
import app.ledgera.engine.UpdateTransferRequest as NativeUpdateTransferRequest
import app.ledgera.engine.TagColorAssignment as NativeTagColorAssignment
import app.ledgera.model.AutomaticBackup
import app.ledgera.model.AddMandatoryToRecordsRequest
import app.ledgera.model.AuditFinding
import app.ledgera.engine.OtherLedgerDto
import app.ledgera.engine.SavedLedgerDto
import app.ledgera.engine.ledgerNewRecoveryKey
import app.ledgera.model.CloudAccess
import app.ledgera.model.CloudAccount
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SavedLedger
import app.ledgera.model.RecoveryKeyState
import app.ledgera.model.CloudDevice
import app.ledgera.model.CloudPairing
import app.ledgera.model.CloudSignIn
import app.ledgera.model.CloudStatus
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncException
import app.ledgera.engine.SyncAskProgressDto
import app.ledgera.engine.SyncAskWant as NativeSyncAskWant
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
import app.ledgera.model.SyncReach
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.model.SyncTableCount
import app.ledgera.model.CreateDebtRequest
import app.ledgera.model.CreateBudgetRequest
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.CreateDistributionItemRequest
import app.ledgera.model.CreateDistributionSubitemRequest
import app.ledgera.model.DistributionColumn
import app.ledgera.model.DistributionFrozenRow
import app.ledgera.model.DistributionItem
import app.ledgera.model.DistributionMonthlyResult
import app.ledgera.model.DistributionSubitem
import app.ledgera.model.DistributionValidationError
import app.ledgera.model.CreateMandatoryTemplateRequest
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.CreateTransferRequest
import app.ledgera.model.CreateTransferResult
import app.ledgera.model.CurrencyTransferRequest
import app.ledgera.model.CurrencyTransferResult
import app.ledgera.model.CurrencyTransferQuote
import app.ledgera.model.CreateWalletRequest
import app.ledgera.model.UpdateWalletProfileRequest
import app.ledgera.model.FullBackupResult
import app.ledgera.model.DebtItem
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.EngineStatus
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationDeleteResult
import app.ledgera.model.OperationExportResult
import app.ledgera.model.OperationImportResult
import app.ledgera.model.OperationRecord
import app.ledgera.model.OperationSuggestions
import app.ledgera.model.TagColor
import app.ledgera.model.ConfirmPaymentRequest
import app.ledgera.model.PaymentPreview
import app.ledgera.model.PaymentState
import app.ledgera.model.PendingPayment
import app.ledgera.model.PendingPaymentList
import app.ledgera.model.SimilarRecord
import app.ledgera.model.SkipPaymentRequest
import app.ledgera.model.MandatoryExportResult
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.RegisterDebtPaymentRequest
import app.ledgera.model.UpdateDebtRequest
import app.ledgera.model.TransferDetails
import app.ledgera.model.UpdateMandatoryTemplateRequest
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.model.UpdateTransferRequest
import app.ledgera.model.UpdateTransferResult
import app.ledgera.model.WalletDeleteResult
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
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
import app.ledgera.model.ReportCategoryRow
import app.ledgera.model.ReportDebtRow
import app.ledgera.model.ReportMonthlyRow
import app.ledgera.model.ReportOperationRow
import app.ledgera.model.ReportResult
import app.ledgera.model.ReportExportResult
import app.ledgera.model.ReportPdfPalette
import app.ledgera.model.ReportSummary
import app.ledgera.model.ReportTagRow
import app.ledgera.model.ReportTransferRow
import app.ledgera.model.AnalyticsFilters
import app.ledgera.model.AnalyticsSnapshot
import app.ledgera.model.AnalyticsSummary
import app.ledgera.model.AnalyticsCapitalPoint
import app.ledgera.model.AnalyticsBreakdownRow
import app.ledgera.model.AnalyticsMonthlyRow
import app.ledgera.model.AnalyticsDailyRow
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardAssetSnapshotUpdate
import app.ledgera.model.DashboardAssetBreakdown
import app.ledgera.model.DashboardCapitalPoint
import app.ledgera.model.DashboardGoal
import app.ledgera.model.GoalAmount
import app.ledgera.model.GoalMoney
import app.ledgera.model.GoalRequest
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.ReportFilters
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.model.OperationFilterCategories
import app.ledgera.model.OperationTotals
import app.ledgera.model.OperationsSnapshot
import app.ledgera.model.Money
import app.ledgera.model.MandatoryTemplateQuote
import app.ledgera.model.MandatoryTemplateQuoteRequest
import app.ledgera.model.SettingsSnapshot
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext

/** [viewOnly]: a ledger of the archive, which the engine lets nothing change. */
class RustEngineAdapter(dbPath: String, viewOnly: Boolean = false) : EngineAdapter {
    init {
        NativeLibraryLoader.ensureAvailable()
    }

    private val engine = if (viewOnly) LedgeraEngine.openForViewing(dbPath) else LedgeraEngine(dbPath)

    init {
        if (!viewOnly) engine.normalizeTagColors()
    }

    private val mutableRevision = MutableStateFlow(engine.ledgerRevision())
    override val ledgerRevision: StateFlow<Long> = mutableRevision.asStateFlow()

    override fun currentRowKey(row: KeyedRow, key: String, since: Long): String? =
        engine.currentRowKey(
            when (row) {
                KeyedRow.Record -> KeyedRowDto.RECORD
                KeyedRow.Debt -> KeyedRowDto.DEBT
                KeyedRow.MandatoryTemplate -> KeyedRowDto.MANDATORY_TEMPLATE
                KeyedRow.Budget -> KeyedRowDto.BUDGET
            },
            key,
            since,
        )

    /**
     * Every engine call goes through here. After it, also after a failed or cancelled one, the
     * revision is read again: a new write cannot forget to report its change. Changes sync makes
     * in the background are noticed by the status poll, which is such a call too.
     */
    private suspend fun <T> onEngine(call: suspend CoroutineScope.() -> T): T = withContext(Dispatchers.IO) {
        try {
            call()
        } catch (error: SyncFailure.Failed) {
            throw SyncException(error.code.toModel(), error.detail)
        } finally {
            val now = engine.ledgerRevision()
            mutableRevision.update { maxOf(it, now) }
        }
    }

    override suspend fun status(): EngineStatus = onEngine {
        engine.engineStatus().let { EngineStatus(it.ok, it.dbPath, it.message) }
    }

    override suspend fun close() = withContext(Dispatchers.IO) {
        engine.releaseFile()
        engine.close()
    }

    override suspend fun generateReport(filters: ReportFilters): ReportResult = onEngine {
        engine.generateReport(
            NativeReportFiltersDto(
                walletId = filters.walletId,
                periodStart = filters.periodStart,
                periodEnd = filters.periodEnd,
                category = filters.category,
                tag = filters.tag,
                tagMode = filters.tagMode,
                totalsMode = filters.totalsMode,
                groupByCategory = filters.groupByCategory,
                language = filters.language,
                region = filters.region,
            )
        ).let { dto ->
            ReportResult(
                title = dto.title,
                baseCurrency = dto.baseCurrency,
                displayCurrency = dto.displayCurrency,
                missingRates = dto.missingRates,
                filters = dto.filters.let { value ->
                    ReportFilters(
                        value.walletId,
                        value.periodStart,
                        value.periodEnd,
                        value.category,
                        value.tag,
                        value.tagMode,
                        value.totalsMode,
                        value.groupByCategory,
                        value.language,
                        value.region,
                    )
                },
                summary = dto.summary.let { value ->
                    ReportSummary(
                        netWorthFixed = value.netWorthFixed.toMoney(),
                        netWorthCurrent = value.netWorthCurrent.toMoney(),
                        initialBalance = value.initialBalance.toMoney(),
                        recordsTotalFixed = value.recordsTotalFixed.toMoney(),
                        recordsTotalCurrent = value.recordsTotalCurrent.toMoney(),
                        finalBalanceFixed = value.finalBalanceFixed.toMoney(),
                        finalBalanceCurrent = value.finalBalanceCurrent.toMoney(),
                        fxDifference = value.fxDifference.toMoney(),
                        recordsCount = value.recordsCount,
                        balanceLabel = value.balanceLabel,
                        activeTag = value.activeTag,
                        transfersCount = value.transfersCount,
                        transferNetFixed = value.transferNetFixed.toMoney(),
                        transferNetCurrent = value.transferNetCurrent.toMoney(),
                    )
                },
                operations = dto.operations.map { value -> ReportOperationRow(value.date, value.typeLabel, value.kind, value.category, value.tagsText, value.amountBase.toMoney(), value.amountCurrent.toMoney(), value.note, value.incomplete) },
                monthly = dto.monthly.map { value -> ReportMonthlyRow(value.month, value.income.toMoney(), value.expenses.toMoney(), value.incomeCurrent.toMoney(), value.expensesCurrent.toMoney(), value.incomeIncomplete, value.expensesIncomplete) },
                categories = dto.categories.map { value -> ReportCategoryRow(value.category, value.operationsCount, value.totalBase.toMoney(), value.totalCurrent.toMoney(), value.incomplete) },
                tags = dto.tags.map { value -> ReportTagRow(value.tag, value.operationsCount, value.totalBase.toMoney(), value.totalCurrent.toMoney(), value.incomplete) },
                debts = dto.debts.map { value -> ReportDebtRow(value.contactName, value.kind, value.status, value.createdAt, value.closedAt, value.currency, value.totalAmount.toMoney(), value.remainingAmount.toMoney(), value.settledAmount.toMoney(), value.progressPercent) },
                transfers = dto.transfers.map { value ->
                    ReportTransferRow(
                        transferId = value.transferId,
                        date = value.date,
                        fromWalletId = value.fromWalletId,
                        fromWalletName = value.fromWalletName,
                        toWalletId = value.toWalletId,
                        toWalletName = value.toWalletName,
                        sourceAmount = value.sourceAmount.toMoney(),
                        sourceCurrency = value.sourceCurrency,
                        targetAmount = value.targetAmount.toMoney(),
                        targetCurrency = value.targetCurrency,
                        historicalRate = value.historicalRate,
                        sourceAmountBase = value.sourceAmountBase.toMoney(),
                        targetAmountBase = value.targetAmountBase.toMoney(),
                        sourceAmountCurrent = value.sourceAmountCurrent.toMoney(),
                        targetAmountCurrent = value.targetAmountCurrent.toMoney(),
                        commissionAmount = value.commissionAmount.toMoney(),
                        commissionCurrency = value.commissionCurrency,
                        commissionAmountBase = value.commissionAmountBase.toMoney(),
                        commissionAmountCurrent = value.commissionAmountCurrent.toMoney(),
                        tagsText = value.tagsText,
                        note = value.note,
                        integrityStatus = value.integrityStatus,
                        integrityMessage = value.integrityMessage,
                        sourceIncomplete = value.sourceIncomplete,
                    )
                },
            )
        }
    }

    override suspend fun generateAnalyticsSnapshot(filters: AnalyticsFilters): AnalyticsSnapshot = onEngine {
        engine.generateAnalyticsSnapshot(
            NativeAnalyticsFiltersDto(
                filters.periodStart,
                filters.periodEnd,
                filters.walletId,
                filters.category,
                filters.tag,
                filters.tagMode,
                filters.totalsMode,
                filters.groupByCategory,
                filters.breakdownMode,
                filters.piePeriod,
                filters.dailyMonth,
                filters.monthlyYear,
            ),
        ).let { dto ->
            AnalyticsSnapshot(
                summary = dto.summary.let { value ->
                    AnalyticsSummary(
                        netWorthBase = value.netWorthBase.toMoney(),
                        savingsRate = value.savingsRate,
                        burnRate = value.burnRate.toMoney(),
                        averageMonthlyIncome = value.averageMonthlyIncome.toMoney(),
                        averageMonthlyExpenses = value.averageMonthlyExpenses.toMoney(),
                        yearIncome = value.yearIncome.toMoney(),
                        yearExpense = value.yearExpense.toMoney(),
                    )
                },
                capital = dto.capital.map { AnalyticsCapitalPoint(it.month, it.balanceBase.toMoney()) },
                categories = dto.categories.map { it.toAnalyticsBreakdownRow() },
                groupedCategories = dto.groupedCategories.map { it.toAnalyticsBreakdownRow() },
                tags = dto.tags.map { it.toAnalyticsBreakdownRow() },
                infographicCategories = dto.infographicCategories.map { it.toAnalyticsBreakdownRow() },
                monthly = dto.monthly.map { it.toAnalyticsMonthlyRow() },
                daily = dto.daily.map { it.toAnalyticsDailyRow() },
                infographicMonthly = dto.infographicMonthly.map { it.toAnalyticsMonthlyRow() },
                infographicDaily = dto.infographicDaily.map { it.toAnalyticsDailyRow() },
                suggestedCategories = dto.suggestedCategories,
                suggestedTags = dto.suggestedTags,
                infographicMonths = dto.infographicMonths,
                infographicYears = dto.infographicYears,
                missingRates = dto.missingRates,
                capitalMissingRates = dto.capitalMissingRates,
            )
        }
    }

    private fun app.ledgera.engine.MoneyDto.toMoney(): Money = Money(minor = minor, currency = currency)

    private fun app.ledgera.engine.AnalyticsMonthlyRowDto.toAnalyticsMonthlyRow(): AnalyticsMonthlyRow =
        AnalyticsMonthlyRow(
            month,
            incomeBase.toMoney(),
            expensesBase.toMoney(),
            cashflowBase.toMoney(),
            savingsRate,
            incomeFilter = incomeFilter?.toOperationFilter(),
            expensesFilter = expensesFilter?.toOperationFilter(),
            cashflowFilter = cashflowFilter?.toOperationFilter(),
        )

    private fun app.ledgera.engine.AnalyticsDailyRowDto.toAnalyticsDailyRow(): AnalyticsDailyRow =
        AnalyticsDailyRow(
            day,
            incomeBase.toMoney(),
            expensesBase.toMoney(),
            incomeFilter = incomeFilter?.toOperationFilter(),
            expensesFilter = expensesFilter?.toOperationFilter(),
        )

    private fun app.ledgera.engine.AnalyticsBreakdownRowDto.toAnalyticsBreakdownRow(): AnalyticsBreakdownRow =
        AnalyticsBreakdownRow(
            label = label,
            amountBase = amountBase.toMoney(),
            recordCount = recordCount,
            color = color,
            isOther = isOther,
            incomplete = incomplete,
            details = details.map {
                app.ledgera.model.AnalyticsBreakdownDetail(
                    it.label,
                    it.amountBase.toMoney(),
                    it.recordCount,
                    it.filter?.toOperationFilter(),
                )
            },
            filter = filter?.toOperationFilter(),
        )

    override suspend fun listAnalyticsCategories(periodStart: String, periodEnd: String): List<String> = onEngine {
        engine.listAnalyticsCategories(periodStart, periodEnd)
    }

    override suspend fun listAnalyticsTags(periodStart: String, periodEnd: String): List<String> = onEngine {
        engine.listAnalyticsTags(periodStart, periodEnd)
    }

    override suspend fun listAnalyticsMonths(): List<String> = onEngine {
        engine.listAnalyticsMonths()
    }

    override suspend fun listAnalyticsYears(): List<String> = onEngine {
        engine.listAnalyticsYears()
    }

    override suspend fun dashboardSnapshot(): DashboardSnapshot = onEngine {
        engine.dashboardSnapshot().toDashboardSnapshot()
    }
    override suspend fun dashboardAssets(activeOnly: Boolean): List<DashboardAsset> = onEngine {
        engine.dashboardAssets(activeOnly).map(::toDashboardAsset)
    }
    override suspend fun createDashboardAsset(name: String, category: String, currency: String, value: String, snapshotDate: String, note: String): DashboardAsset = onEngine {
        engine.dashboardCreateAsset(name, category, currency, value, snapshotDate, note).let(::toDashboardAsset)
    }
    override suspend fun updateDashboardAsset(assetId: Long, name: String, category: String, currency: String, value: String, snapshotDate: String, note: String): DashboardAsset = onEngine {
        engine.dashboardUpdateAsset(assetId, name, category, currency, value, snapshotDate, note).let(::toDashboardAsset)
    }
    override suspend fun addDashboardAssetSnapshot(assetId: Long, value: String, snapshotDate: String, note: String): DashboardAsset = onEngine {
        engine.dashboardAddAssetSnapshot(assetId, value, snapshotDate, note).let(::toDashboardAsset)
    }
    override suspend fun addDashboardAssetSnapshots(updates: List<DashboardAssetSnapshotUpdate>, snapshotDate: String): List<DashboardAsset> = onEngine {
        engine.dashboardAddAssetSnapshots(
            updates.map { update -> NativeDashboardAssetSnapshotUpdate(update.assetId, update.value, update.note) },
            snapshotDate,
        ).map(::toDashboardAsset)
    }
    override suspend fun activateDashboardAsset(assetId: Long): DashboardAsset = onEngine {
        engine.dashboardActivateAsset(assetId).let(::toDashboardAsset)
    }
    override suspend fun deactivateDashboardAsset(assetId: Long, day: String): DashboardAsset = onEngine {
        engine.dashboardDeactivateAsset(assetId, day).let(::toDashboardAsset)
    }
    override suspend fun deleteDashboardAsset(assetId: Long, day: String) = onEngine { engine.dashboardDeleteAsset(assetId, day) }
    override suspend fun eraseDashboardAsset(assetId: Long) = onEngine { engine.dashboardEraseAsset(assetId) }
    override suspend fun dashboardGoals(): List<DashboardGoal> = onEngine { engine.dashboardGoals().map(::toDashboardGoal) }
    override suspend fun createDashboardGoal(request: GoalRequest): DashboardGoal = onEngine {
        engine.dashboardCreateGoal(request.toNative()).let(::toDashboardGoal)
    }
    override suspend fun updateDashboardGoal(goalId: Long, request: GoalRequest): DashboardGoal = onEngine {
        engine.dashboardUpdateGoal(goalId, request.toNative()).let(::toDashboardGoal)
    }
    override suspend fun dashboardGoalAmount(currency: String, money: GoalMoney?): GoalAmount = onEngine {
        engine.dashboardGoalAmount(currency, money?.toNative()).let { GoalAmount(it.amount.toMoney(), it.missingRates) }
    }
    override suspend fun setDashboardGoalCompleted(goalId: Long, completed: Boolean) = onEngine { engine.dashboardSetGoalCompleted(goalId, completed) }
    override suspend fun deleteDashboardGoal(goalId: Long) = onEngine { engine.dashboardDeleteGoal(goalId) }

    override suspend fun startSync(request: SyncStartRequest): SyncStatus = onEngine {
        engine.syncStart(NativeSyncStartRequest(request.deviceName, request.port, request.discovery, request.groupKey, request.autoSync, request.installId)).toModel()
    }
    override suspend fun stopSync() = onEngine { engine.syncStop() }
    override suspend fun wakeSync() = onEngine { engine.syncWake() }

    override suspend fun requestCloudCode(server: String, email: String) = onEngine {
        engine.relayRequestCode(server, email)
    }
    override suspend fun cloudSignIn(server: String, email: String, code: String): CloudSignIn = onEngine {
        engine.relaySignIn(server, email, code).let { CloudSignIn(it.accountId, it.email, it.deviceId, it.deviceToken) }
    }
    override suspend fun beginGoogleSignIn(server: String): String = onEngine {
        engine.relayGoogleBegin(server)
    }
    override suspend fun finishGoogleSignIn(signedInText: String, failedText: String): CloudSignIn = onEngine {
        engine.relayGoogleFinish(signedInText, failedText).let { CloudSignIn(it.accountId, it.email, it.deviceId, it.deviceToken) }
    }
    override suspend fun cancelGoogleSignIn() = onEngine { engine.relayGoogleCancel() }
    override suspend fun startCloud(access: CloudAccess, resume: Boolean): CloudStatus = onEngine {
        engine.relayStart(access.server, access.token, resume).toModel()
    }
    override suspend fun cloudUnused() = onEngine { engine.relayUnused() }
    override suspend fun eraseCloudLedger() = onEngine { engine.relayEraseLedger() }
    override suspend fun stopCloud() = onEngine { engine.relayStop() }
    override suspend fun wakeCloud() = onEngine { engine.relayWake() }
    override suspend fun cloudStatus(): CloudStatus? = onEngine { engine.relayStatus()?.toModel() }
    override suspend fun cloudAccount(access: CloudAccess): CloudAccount = onEngine {
        engine.relayAccount(access.server, access.token).let { account ->
            CloudAccount(
                accountId = account.accountId,
                email = account.email,
                devices = account.devices.map { CloudDevice(it.id, it.name, it.createdAtS, it.lastSeenS, it.current) },
                maxDevices = account.maxDevices,
                usedBytes = account.usedBytes,
                quotaBytes = account.quotaBytes,
                hasKeyBackup = account.hasKeyBackup,
            )
        }
    }
    override suspend fun cloudSignOut(access: CloudAccess) = onEngine { engine.relaySignOut(access.server, access.token) }
    override suspend fun cloudSignOutDevice(access: CloudAccess, deviceId: String) =
        onEngine { engine.relaySignOutDevice(access.server, access.token, deviceId) }
    override suspend fun deleteCloudAccount(access: CloudAccess) =
        onEngine { engine.relayDeleteAccount(access.server, access.token) }
    override suspend fun cloudSyncNow(): Pair<Long, Long> = onEngine {
        engine.relaySyncNow().let { it.sent to it.received }
    }
    override suspend fun openCloudPairing(): CloudPairing = onEngine {
        engine.relayOpenPairing().let { CloudPairing(it.code, it.expiresInS) }
    }
    override suspend fun closeCloudPairing() = onEngine { engine.relayClosePairing() }
    override suspend fun joinCloudGroup(code: String, replace: Boolean): SyncJoinResult = onEngine {
        engine.relayJoin(code, replace).toModel()
    }
    override suspend fun newRecoveryKey(): String = onEngine { ledgerNewRecoveryKey() }
    override suspend fun saveRecoveryKey(access: CloudAccess, recoveryKey: String, ledgers: List<SavedLedger>): Long =
        onEngine { engine.relaySaveRecoveryKey(access.server, access.token, recoveryKey, ledgers.map { it.toNative() }) }
    override suspend fun savedLedgers(access: CloudAccess, recoveryKey: String): List<SavedLedger> = onEngine {
        engine.relaySavedLedgers(access.server, access.token, recoveryKey)
            .map { SavedLedger(it.ledger, it.groupKey, it.baseCurrency, it.name) }
    }
    override suspend fun recoveryKeyIds(access: CloudAccess): Map<String, String> =
        onEngine { engine.relayRecoveryKeyIds(access.server, access.token).associate { it.ledger to it.keyId } }
    override suspend fun deleteRecoveryKey(access: CloudAccess) =
        onEngine { engine.relayDeleteRecoveryKey(access.server, access.token) }
    override suspend fun recoveryKeyState(): RecoveryKeyState = onEngine {
        RecoveryKeyState.fromEngine(engine.relayRecoveryState())
    }
    override suspend fun restoreCloudGroup(saved: SavedLedger, replace: Boolean): SyncJoinResult = onEngine {
        engine.relayRestore(saved.toNative(), replace).toModel()
    }
    override suspend fun setAutoSync(enabled: Boolean) = onEngine { engine.syncSetAuto(enabled) }
    override suspend fun syncStatus(): SyncStatus? = onEngine { engine.syncStatus()?.toModel() }
    override suspend fun openSyncPairing(): SyncPairing = onEngine {
        engine.syncOpenPairing().let { SyncPairing(it.code, it.expiresInS, it.groupKey, it.fingerprint) }
    }
    override suspend fun closeSyncPairing() = onEngine { engine.syncClosePairing() }
    override suspend fun joinSyncGroup(address: String, code: String): SyncJoinResult = onEngine {
        engine.syncJoin(address, code).toModel()
    }
    override suspend fun joinSyncGroupReplacing(address: String, code: String): SyncJoinResult = onEngine {
        engine.syncJoinReplacing(address, code).toModel()
    }
    override suspend fun ledgerHasEntries(): Boolean = onEngine {
        engine.syncLedgerHasEntries()
    }
    override suspend fun syncNow(): List<SyncPeerResult> = onEngine {
        engine.syncNow().map { it.toModel() }
    }
    override suspend fun syncWithPeer(deviceId: String): SyncPeerResult = onEngine {
        engine.syncWithPeer(deviceId).toModel()
    }
    override suspend fun restoreSyncConflict(id: Long) = onEngine { engine.syncRestoreConflict(id) }
    override suspend fun dismissSyncConflict(id: Long) = onEngine { engine.syncDismissConflict(id) }
    override suspend fun syncConflictCount(): Long = onEngine { engine.syncConflictCount() }
    override suspend fun dismissAllSyncConflicts(): Long = onEngine { engine.syncDismissAllConflicts() }
    override suspend fun restoreAllSyncConflicts(): Pair<Long, Long> = onEngine {
        engine.syncRestoreAllConflicts().let { it.restored to it.failed }
    }
    override suspend fun nearbySyncDevices(): List<SyncNearbyDevice> = onEngine {
        engine.syncNearbyDevices().map { SyncNearbyDevice(it.deviceId, it.name, it.address, it.sameGroup, it.pairingOpen, it.asks) }
    }
    override suspend fun lookAroundForSync() = onEngine { engine.syncLookAround() }
    override suspend fun lookBeforeAsking(address: String): SyncAskLook = onEngine {
        engine.syncAskLook(address).let {
            SyncAskLook(it.deviceId, it.name, it.want?.toModel(), it.canMerge, it.keyOnly, it.leaves)
        }
    }
    override suspend fun askToPair(want: SyncAskWant): SyncAskStarted = onEngine {
        val native = when (want) {
            SyncAskWant.TAKE -> NativeSyncAskWant.TAKE
            SyncAskWant.GIVE -> NativeSyncAskWant.GIVE
            SyncAskWant.MERGE -> NativeSyncAskWant.MERGE
        }
        engine.syncAskStart(native).let { SyncAskStarted(it.number, it.expiresInS) }
    }
    override suspend fun askProgress(): SyncAskProgress = onEngine {
        when (val progress = engine.syncAskProgress()) {
            is SyncAskProgressDto.Waiting -> SyncAskProgress.Waiting(progress.secondsLeft)
            SyncAskProgressDto.Allowed -> SyncAskProgress.Allowed
            SyncAskProgressDto.Declined -> SyncAskProgress.Declined
            SyncAskProgressDto.Expired -> SyncAskProgress.Expired
        }
    }
    override suspend fun finishAsking(): SyncJoinResult = onEngine { engine.syncAskFinish().toModel() }
    override suspend fun cancelAsking() = onEngine { engine.syncAskCancel() }
    override suspend fun askedToPair(): SyncAsked? = onEngine {
        engine.syncAsked()?.let {
            SyncAsked(it.id, it.name, it.number, it.want.toModel(), it.expiresInS, it.replaces, it.keyOnly, it.leaves)
        }
    }
    override suspend fun answerAsked(id: String, allow: Boolean): String? = onEngine { engine.syncAnswerAsked(id, allow) }
    override suspend fun takeGivenGroup(): SyncJoinResult? = onEngine { engine.syncTakeGiven()?.toModel() }
    // Not onEngine: that reads the ledger afterwards, and the load may hold it.
    override suspend fun syncLoading(): SyncLoading? = withContext(Dispatchers.IO) {
        engine.syncLoading()?.let { SyncLoading(it.percent?.toInt()) }
    }
    override suspend fun cancelSyncLoad() = withContext(Dispatchers.IO) { engine.syncCancelLoad() }
    override suspend fun syncGroupKey(): String? = withContext(Dispatchers.IO) { engine.syncGroupKey() }
    override suspend fun syncPeers(): List<SyncPeer> = onEngine {
        engine.syncPeers().map {
            SyncPeer(
                deviceId = it.deviceId,
                name = it.name,
                address = it.address,
                lastSyncAt = it.lastSyncAt,
                online = it.online,
                reach = SyncReach.parse(it.reach),
                pending = it.pending,
                lastExchangeAt = it.lastExchangeAt,
                lastReceived = it.lastReceived,
                lastSent = it.lastSent,
                lastReceivedByTable = it.lastReceivedByTable.toModel(),
                lastSentByTable = it.lastSentByTable.toModel(),
            )
        }
    }
    override suspend fun startSyncGroup(): String = onEngine { engine.syncStartGroup() }
    override suspend fun leaveSyncGroup() = onEngine { engine.syncLeaveGroup() }
    override suspend fun followRevokes(groupKey: String, deviceIds: List<String>): String? =
        onEngine { engine.syncFollowRevokes(groupKey, deviceIds) }
    override suspend fun knowOtherLedgers(others: List<ProfileGroup>) =
        onEngine { engine.syncKnowOthers(others.map { it.toNative() }) }
    override suspend fun revokeSyncDevice(deviceId: String): String? =
        onEngine { engine.syncRevokeDevice(deviceId) }
    override suspend fun syncConflicts(): List<SyncConflict> = onEngine {
        engine.syncConflicts().map {
            SyncConflict(
                tableName = it.tableName,
                uuid = it.uuid,
                lostHlc = it.lostHlc,
                wonHlc = it.wonHlc,
                recordedAt = it.recordedAt,
                id = it.id,
                wonBy = it.wonBy,
                wonByName = it.wonByName,
                lostLabel = it.lostLabel,
                wonLabel = it.wonLabel,
            )
        }
    }

    override suspend fun reportWallets(): List<WalletOption> = listWallets()
    override suspend fun reportCategories(): List<String> =
        (listCategories("income") + listCategories("expense")).distinct().sorted()
    override suspend fun reportTags(): List<String> = listTags()
    override suspend fun reportTagColors(): Map<String, String> =
        listTagColors().associate { it.name.lowercase() to it.color }

    override suspend fun exportReportCsv(filters: ReportFilters, path: String): ReportExportResult =
        onEngine { engine.exportReportCsv(filters.toNative(), path).toModel() }
    override suspend fun exportReportXlsx(filters: ReportFilters, path: String): ReportExportResult =
        onEngine { engine.exportReportXlsx(filters.toNative(), path).toModel() }
    override suspend fun exportReportPdf(filters: ReportFilters, path: String, palette: ReportPdfPalette?): ReportExportResult =
        onEngine { engine.exportReportPdf(filters.toNative(), path, palette?.toNative()).toModel() }

    override suspend fun baseCurrency(): String = onEngine {
        engine.baseCurrency()
    }
    override suspend fun currencyProviderCredentialStatus(providerId: String): String = onEngine {
        providerCredentials.status(providerId)
    }
    override suspend fun resolveCurrencyProviderCredential(providerId: String): String = onEngine {
        providerCredentials.resolve(providerId)
    }
    override suspend fun setCurrencyProviderCredential(providerId: String, secret: String): String = onEngine {
        providerCredentials.save(providerId, secret)
        providerCredentials.status(providerId)
    }
    override suspend fun setBaseCurrency(currency: String): String = onEngine { engine.setBaseCurrency(currency) }
    override suspend fun supportedCurrencies(): List<String> = onEngine { engine.supportedCurrencies() }
    override suspend fun currencyRates(): List<CurrencyRate> = onEngine {
        engine.currencyRates().map { it.toModel() }
    }
    override suspend fun upsertCurrencyRate(baseCurrency: String, currency: String, rate: String, effectiveDate: String, source: String): CurrencyRate = onEngine {
        engine.upsertCurrencyRate(app.ledgera.engine.CurrencyRateRequest(baseCurrency, currency, rate, effectiveDate, source)).toModel()
    }
    override suspend fun deleteCurrencyRate(rateId: Long): Boolean = onEngine { engine.deleteCurrencyRate(rateId) }

    override suspend fun refreshCurrencyRates(request: CurrencyRefreshRequest): CurrencyRefreshResult = onEngine {
        engine.refreshCurrencyRates(
            app.ledgera.engine.CurrencyRefreshRequest(
                refreshId = request.refreshId,
                backend = request.backend,
                baseCurrency = request.baseCurrency,
                primaryProvider = request.primaryProvider,
                fallbackProvider = request.fallbackProvider,
                effectiveDate = request.effectiveDate,
                fetchedAt = request.fetchedAt,
                providerPayload = request.providerPayload,
                payloadFormat = request.payloadFormat,
                apiKey = request.apiKey,
                fallbackApiKey = request.fallbackApiKey,
                credentialRef = request.credentialRef,
                timeoutSeconds = request.timeoutSeconds,
                dryRun = request.dryRun,
            )
        ).let {
            CurrencyRefreshResult(it.refreshId, it.status, it.selectedProvider, it.ratesCount, it.effectiveDate, it.fetchedAt, it.fallbackChain, it.diagnostic, it.stale)
        }
    }

    override suspend fun currencyRefreshStatus(): CurrencyRefreshStatus = onEngine {
        engine.currencyRefreshStatus().toCurrencyRefreshStatus()
    }

    override suspend fun currencyRateSnapshots(): List<CurrencyRateSnapshot> = onEngine {
        engine.currencyRateSnapshots().map {
            CurrencyRateSnapshot(it.id, it.refreshId, it.provider, it.baseCurrency, it.currency, it.rate, it.effectiveDate, it.fetchedAt, it.status, it.diagnostic)
        }
    }

    override suspend fun currencyProviderStatuses(): List<CurrencyProviderStatus> = onEngine {
        engine.currencyProviderStatuses().map { it.toCurrencyProviderStatus() }
    }

    override suspend fun currencyProviderDefinitions(): List<CurrencyProviderDefinition> = onEngine {
        engine.currencyProviderDefinitions().map {
            it.toModel()
        }
    }

    override suspend fun currencyProviderSettings(): List<CurrencyProviderSetting> = onEngine {
        engine.currencyProviderSettings().map {
            it.toModel()
        }
    }

    override suspend fun upsertCurrencyProviderSetting(request: CurrencyProviderSettingRequest): CurrencyProviderSetting = onEngine {
        engine.upsertCurrencyProviderSetting(
            app.ledgera.engine.CurrencyProviderSettingRequest(
                providerId = request.providerId,
                mode = request.mode,
                primaryEnabled = request.primaryEnabled,
                fallbackEnabled = request.fallbackEnabled,
                credentialStatus = request.credentialStatus,
            )
        ).let {
            it.toModel()
        }
    }

    override suspend fun upsertCurrencyProviderDefinition(request: CurrencyProviderDefinitionRequest): CurrencyProviderDefinition = onEngine {
        engine.upsertCurrencyProviderDefinition(request.toNative()).toModel()
    }

    override suspend fun checkCurrencyProviderDefinition(request: CurrencyProviderDefinitionRequest): List<String> =
        onEngine {
            engine.checkCurrencyProviderDefinition(request.toNative())
        }

    private fun CurrencyProviderDefinitionRequest.toNative() = app.ledgera.engine.CurrencyProviderDefinitionRequest(
        providerId = providerId,
        displayName = displayName,
        endpoint = endpoint,
        httpMethod = httpMethod,
        responseFormat = responseFormat,
        currencyPath = currencyPath,
        ratePath = ratePath,
        effectiveDatePath = effectiveDatePath,
        aliasesJson = aliasesJson,
        responseBaseCurrency = responseBaseCurrency,
        rateSemantics = rateSemantics,
        authMode = authMode,
        credentialRef = credentialRef,
        requestBody = requestBody,
        timeoutSeconds = timeoutSeconds,
        retryCount = retryCount,
        redirectLimit = redirectLimit,
    )

    override suspend fun deleteCurrencyProviderDefinition(providerId: String): Boolean = onEngine {
        engine.deleteCurrencyProviderDefinition(providerId)
    }

    override suspend fun testCurrencyProvider(request: CurrencyProviderTestRequest): CurrencyProviderTestResult = onEngine {
        engine.testCurrencyProvider(
            app.ledgera.engine.CurrencyProviderTestRequest(
                providerId = request.providerId,
                baseCurrency = request.baseCurrency,
                effectiveDate = request.effectiveDate,
                testedAt = request.testedAt,
                providerPayload = request.providerPayload,
                apiKey = request.apiKey,
            )
        ).let { CurrencyProviderTestResult(it.providerId, it.status, it.ratesCount, it.effectiveDate, it.diagnostic, it.activated) }
    }

    override suspend fun listRecords(filter: OperationFilter): List<OperationRecord> =
        onEngine {
            engine.listRecords(filter.toRecordFilterDto()).map(::toOperationRecord)
        }

    override suspend fun getRecord(recordId: Long): OperationRecord? = onEngine {
        engine.getRecord(recordId)?.let(::toOperationRecord)
    }

    override suspend fun createRecord(request: CreateOperationRequest): OperationRecord =
        onEngine {
            engine.createRecord(
                request.toNative(),
            ).let(::toOperationRecord)
        }

    override suspend fun createRecordWithTagColors(request: CreateOperationRequest): OperationRecord =
        onEngine {
            engine.createRecordWithTagColors(
                request.toNative(),
                request.tagColors.toNativeTagColors(),
            ).let(::toOperationRecord)
        }

    override suspend fun updateRecord(recordId: Long, request: UpdateOperationRequest): OperationRecord =
        onEngine {
            engine.updateRecord(
                recordId,
                request.toNative(),
            ).let(::toOperationRecord)
        }

    override suspend fun updateRecordWithTagColors(
        recordId: Long,
        request: UpdateOperationRequest,
    ): OperationRecord = onEngine {
        engine.updateRecordWithTagColors(
            recordId,
            request.toNative(),
            request.tagColors.toNativeTagColors(),
        ).let(::toOperationRecord)
    }

    override suspend fun deleteRecord(recordId: Long): Boolean = onEngine {
        engine.deleteRecord(recordId)
    }

    override suspend fun createTransfer(request: CreateTransferRequest): CreateTransferResult =
        onEngine {
            engine.createTransfer(
                NativeCreateTransferRequest(
                    fromWalletId = request.fromWalletId,
                    toWalletId = request.toWalletId,
                    date = request.date,
                    amount = request.amount,
                    currency = request.currency,
                    note = request.note,
                    commissionAmount = request.commissionAmount,
                    commissionCurrency = request.commissionCurrency,
                )
            ).let { CreateTransferResult(transferId = it.transferId) }
        }

    override suspend fun createCurrencyTransfer(request: CurrencyTransferRequest): CurrencyTransferResult = onEngine {
        engine.createCurrencyTransfer(
            request.toNative()
        ).let {
            CurrencyTransferResult(it.id, it.fromWalletId, it.toWalletId, it.date, it.sourceAmount.toMoney(), it.sourceCurrency, it.targetAmount.toMoney(), it.targetCurrency, it.conversionRate, it.note)
        }
    }

    override suspend fun quoteCurrencyTransfer(request: CurrencyTransferRequest): CurrencyTransferQuote = onEngine {
        engine.quoteCurrencyTransfer(
            request.toNative()
        ).let { CurrencyTransferQuote(it.sourceAmount.toMoney(), it.sourceCurrency, it.targetAmount.toMoney(), it.targetCurrency, it.conversionRate, it.sourceRate, it.targetRate) }
    }

    override suspend fun getTransfer(transferId: Long): TransferDetails? = onEngine {
        engine.getTransfer(transferId)?.let(::toTransferDetails)
    }

    override suspend fun updateTransfer(
        transferId: Long,
        request: UpdateTransferRequest,
    ): UpdateTransferResult = onEngine {
        engine.updateTransfer(
            transferId,
            NativeUpdateTransferRequest(
                fromWalletId = request.fromWalletId,
                toWalletId = request.toWalletId,
                date = request.date,
                amount = request.amount,
                currency = request.currency,
                note = request.note,
            )
        ).let { UpdateTransferResult(transferId = it.transferId) }
    }

    override suspend fun deleteTransfer(transferId: Long): Boolean = onEngine {
        engine.deleteTransfer(transferId)
    }

    override suspend fun deleteAllOperations(): OperationDeleteResult = onEngine {
        engine.deleteAllOperations().toModel()
    }

    override suspend fun overdraftsAfterDelete(
        recordIds: List<Long>,
        transferIds: List<Long>,
    ): List<WalletOverdraft> = onEngine {
        engine.overdraftsAfterDelete(recordIds, transferIds)
            .map { WalletOverdraft(it.walletName, it.balanceAfter.toMoney()) }
    }

    override suspend fun deleteOperationsSelection(
        recordIds: List<Long>,
        transferIds: List<Long>,
    ): OperationDeleteResult = onEngine {
        engine.deleteOperationsSelection(recordIds, transferIds).toModel()
    }

    override suspend fun previewImportRecordsCsv(path: String): OperationImportResult =
        onEngine {
            engine.previewImportRecordsCsv(path).toModel()
        }

    override suspend fun importRecordsCsv(path: String): OperationImportResult =
        onEngine {
            engine.importRecordsCsv(path).toModel()
        }

    override suspend fun exportRecordsCsv(path: String): OperationExportResult =
        onEngine {
            engine.exportRecordsCsv(path).toModel()
        }

    override suspend fun previewImportRecordsXlsx(path: String): OperationImportResult =
        onEngine {
            engine.previewImportRecordsXlsx(path).toModel()
        }

    override suspend fun importRecordsXlsx(path: String): OperationImportResult =
        onEngine {
            engine.importRecordsXlsx(path).toModel()
        }

    override suspend fun exportRecordsXlsx(path: String): OperationExportResult =
        onEngine {
            engine.exportRecordsXlsx(path).toModel()
        }

    override suspend fun listTags(): List<String> = onEngine {
        engine.listTags()
    }

    override suspend fun listCategories(recordType: String): List<String> = onEngine {
        engine.listCategories(recordType)
    }

    override suspend fun listRecordNotes(recordType: String?): List<String> = onEngine {
        engine.listRecordNotes(recordType)
    }

    override suspend fun operationSuggestions(): OperationSuggestions = onEngine {
        engine.operationSuggestions().toOperationSuggestions()
    }

    override suspend fun listTagColors(): List<TagColor> = onEngine {
        engine.listTagColors().map { it.toTagColor() }
    }

    override suspend fun tagColorPalette(): List<String> = onEngine {
        engine.tagColorPalette()
    }

    override suspend fun listWallets(): List<WalletOption> = onEngine {
        engine.listWallets().filter { it.isActive }.map { it.toWalletOption() }
    }

    override suspend fun walletCurrentBalances(): List<WalletOption> = onEngine {
        currentWalletOptions(engine.listWallets(), engine.walletCurrentBalances())
    }

    override suspend fun walletBalanceSeries(days: Int): List<WalletBalanceSeries> = onEngine {
        engine.walletBalanceSeries(days.toLong()).map { it.toWalletBalanceSeries() }
    }

    override suspend fun operationsSnapshot(filter: OperationFilter, sparklineDays: Int): OperationsSnapshot =
        onEngine {
            val snapshot = engine.operationsSnapshot(filter.toRecordFilterDto(), sparklineDays.toLong())
            val currentWallets = currentWalletOptions(snapshot.wallets, snapshot.walletBalances)
            OperationsSnapshot(
                baseCurrency = snapshot.baseCurrency,
                records = snapshot.records.map(::toOperationRecord),
                totals = snapshot.totals.let {
                    OperationTotals(it.count, it.incomeBase.toMoney(), it.expenseBase.toMoney(), it.netBase.toMoney())
                },
                filterCategories = snapshot.filterCategories?.let { OperationFilterCategories(it.income, it.expense) },
                filterTemplateName = snapshot.filterTemplateName,
                // Same fallback as the composed default: without current-rate balances
                // the screen still lists wallets, but without sparklines.
                wallets = currentWallets.ifEmpty { listWallets() },
                inactiveWallets = snapshot.wallets.filterNot { it.isActive }.map { it.toWalletOption() },
                walletSeries = if (currentWallets.isEmpty()) {
                    emptyList()
                } else {
                    snapshot.walletSeries.map { it.toWalletBalanceSeries() }
                },
                suggestions = snapshot.suggestions?.toOperationSuggestions(),
                tagColors = snapshot.tagColors?.map { it.toTagColor() },
                tagPalette = snapshot.tagPalette,
            )
        }

    override suspend fun settingsSnapshot(): SettingsSnapshot = onEngine {
        val snapshot = engine.settingsSnapshot()
        val definitions = snapshot.currencyProviderDefinitions.map { it.toModel() }
        SettingsSnapshot(
            baseCurrency = snapshot.baseCurrency,
            wallets = settingsWalletItems(snapshot.wallets, snapshot.walletBalances),
            walletColorPalette = snapshot.walletColorPalette,
            walletIconCatalog = snapshot.walletIconCatalog,
            supportedCurrencies = snapshot.supportedCurrencies,
            currencyRates = snapshot.currencyRates.map { it.toModel() },
            currencyRefreshStatus = snapshot.currencyRefreshStatus?.toCurrencyRefreshStatus(),
            currencyProviderStatuses = snapshot.currencyProviderStatuses.map { it.toCurrencyProviderStatus() },
            currencyProviderDefinitions = definitions,
            currencyProviderSettings = snapshot.currencyProviderSettings.map { it.toModel() },
            credentialStatuses = credentialStatuses(definitions),
        )
    }

    override suspend fun listWalletsForSettings(): List<WalletSettingsItem> = onEngine {
        // The wallet list stays usable when balances cannot be computed, but a missing balance is reported as unavailable, never as the initial balance.
        val balances = runCatching { engine.walletCurrentBalances() }.getOrNull()
        settingsWalletItems(engine.listWallets(), balances)
    }

    override suspend fun createWallet(request: CreateWalletRequest): WalletSettingsItem =
        onEngine {
            val created = engine.createWalletWithProfile(
                NativeCreateWalletProfileRequest(
                    name = request.name,
                    currency = request.currency,
                    initialBalance = request.initialBalance,
                    allowNegative = request.allowNegative,
                    color = request.color,
                    icon = request.iconKey,
                )
            )
            created.toSettingsItemWithoutBalance()
        }

    override suspend fun updateWalletProfile(request: UpdateWalletProfileRequest): WalletSettingsItem =
        onEngine {
            val updated = engine.updateWalletProfile(
                NativeWalletProfileRequest(
                    walletId = request.walletId,
                    name = request.name,
                    color = request.color,
                    icon = request.iconKey,
                    allowNegative = request.allowNegative,
                )
            )
            updated.toSettingsItemWithoutBalance()
        }

    override suspend fun walletColorPalette(): List<String> = onEngine {
        engine.walletColorPalette()
    }

    override suspend fun walletIconCatalog(): List<String> = onEngine {
        engine.walletIconCatalog()
    }

    override suspend fun setSystemWalletInitialBalance(initialBalance: String): WalletSettingsItem =
        onEngine {
            engine.setSystemWalletInitialBalance(initialBalance).toSettingsItemWithoutBalance()
        }

    override suspend fun initialSetupPending(): Boolean = onEngine { engine.initialSetupPending() }

    override suspend fun completeInitialSetup(input: app.ledgera.settings.InitialSetupInput): WalletSettingsItem =
        onEngine {
            engine.completeInitialSetup(input.baseCurrency, input.walletName, input.initialBalance)
                .toSettingsItemWithoutBalance()
        }

    override suspend fun setSystemWalletDetails(name: String, initialBalance: String): WalletSettingsItem =
        onEngine {
            engine.setSystemWalletDetails(name, initialBalance).toSettingsItemWithoutBalance()
        }

    override suspend fun deleteWallet(walletId: Long): WalletDeleteResult = onEngine {
        val result = engine.deleteWallet(walletId)
        WalletDeleteResult(
            walletId = result.walletId,
            action = result.action,
        )
    }

    override suspend fun listBudgets(): List<BudgetItem> = onEngine {
        engine.listBudgets().map(::toBudgetItem)
    }

    override suspend fun budgetScopeSuggestions(scopeType: String): List<String> = onEngine {
        if (scopeType == "tag") engine.listTags()
        else (engine.listCategories("expense") + engine.listCategories("mandatory_expense")).distinct().sorted()
    }

    override suspend fun listBudgetResults(today: String?): List<BudgetResultItem> = onEngine {
        engine.listBudgetResults(today).map { result ->
            BudgetResultItem(
                budget = toBudgetItem(result.budget),
                spentBase = result.spentBase.toMoney(),
                spentFilter = result.spentFilter?.toOperationFilter(),
                remainingBase = result.remainingBase.toMoney(),
                usagePct = result.usagePct,
                timePct = result.timePct,
                status = result.status,
                paceStatus = result.paceStatus,
                forecastRemainingBase = result.forecastRemainingBase?.toMoney(),
                forecastDeltaBase = result.forecastDeltaBase?.toMoney(),
                forecastDaysLeft = result.forecastDaysLeft,
                forecastStatusKey = result.forecastStatusKey,
                forecastStatusParams = result.forecastStatusParams,
            )
        }
    }

    override suspend fun createBudget(request: CreateBudgetRequest): BudgetItem = onEngine {
        engine.createBudget(
            NativeCreateBudgetRequest(
                category = request.category,
                scopeType = request.scopeType,
                scopeValue = request.scopeValue,
                startDate = request.startDate,
                endDate = request.endDate,
                limitBase = request.limitBase,
                includeMandatory = request.includeMandatory,
            )
        ).let(::toBudgetItem)
    }

    override suspend fun updateBudgetLimit(budgetId: Long, limitBase: String): BudgetItem = onEngine {
        engine.updateBudgetLimit(budgetId, limitBase).let(::toBudgetItem)
    }

    override suspend fun deleteBudget(budgetId: Long): Boolean = onEngine {
        engine.deleteBudget(budgetId)
    }

    override suspend fun distributionItems(activeOnly: Boolean): List<DistributionItem> = onEngine {
        engine.distributionItems(activeOnly).map(::toDistributionItem)
    }

    override suspend fun distributionSubitems(itemId: Long, activeOnly: Boolean): List<DistributionSubitem> = onEngine {
        engine.distributionSubitems(itemId, activeOnly).map(::toDistributionSubitem)
    }

    override suspend fun createDistributionItem(request: CreateDistributionItemRequest): DistributionItem = onEngine {
        engine.distributionCreateItem(NativeCreateDistributionItemRequest(request.name, request.groupName, request.sortOrder, request.pct)).let(::toDistributionItem)
    }

    override suspend fun createDistributionSubitem(request: CreateDistributionSubitemRequest): DistributionSubitem = onEngine {
        engine.distributionCreateSubitem(NativeCreateDistributionSubitemRequest(request.itemId, request.name, request.sortOrder, request.pct)).let(::toDistributionSubitem)
    }

    override suspend fun updateDistributionItemPct(itemId: Long, pct: Double): DistributionItem = onEngine {
        engine.distributionUpdateItemPct(itemId, pct).let(::toDistributionItem)
    }

    override suspend fun updateDistributionSubitemPct(subitemId: Long, pct: Double): DistributionSubitem = onEngine {
        engine.distributionUpdateSubitemPct(subitemId, pct).let(::toDistributionSubitem)
    }
    override suspend fun updateDistributionItem(itemId: Long, name: String, pct: Double): DistributionItem = onEngine {
        engine.distributionUpdateItem(itemId, name, pct).let(::toDistributionItem)
    }
    override suspend fun updateDistributionSubitem(subitemId: Long, name: String, pct: Double): DistributionSubitem = onEngine {
        engine.distributionUpdateSubitem(subitemId, name, pct).let(::toDistributionSubitem)
    }

    override suspend fun renameDistributionItem(itemId: Long, name: String): DistributionItem = onEngine {
        engine.distributionUpdateItemName(itemId, name).let(::toDistributionItem)
    }

    override suspend fun renameDistributionSubitem(subitemId: Long, name: String): DistributionSubitem = onEngine {
        engine.distributionUpdateSubitemName(subitemId, name).let(::toDistributionSubitem)
    }

    override suspend fun updateDistributionItemOrder(itemId: Long, order: Long) = onEngine { engine.distributionUpdateItemOrder(itemId, order) }
    override suspend fun updateDistributionSubitemOrder(subitemId: Long, order: Long) = onEngine { engine.distributionUpdateSubitemOrder(subitemId, order) }
    override suspend fun deleteDistributionItem(itemId: Long): Boolean = onEngine { engine.distributionDeleteItem(itemId); true }
    override suspend fun deleteDistributionSubitem(subitemId: Long): Boolean = onEngine { engine.distributionDeleteSubitem(subitemId); true }
    override suspend fun validateDistribution(): List<DistributionValidationError> = onEngine {
        engine.distributionValidate().map { DistributionValidationError(it.level, it.message) }
    }
    override suspend fun distributionHistory(startMonth: String, endMonth: String): List<DistributionMonthlyResult> = onEngine {
        engine.distributionHistory(startMonth, endMonth).map(::toDistributionMonthly)
    }
    override suspend fun distributionAvailableMonths(): List<String> = onEngine { engine.distributionAvailableMonths() }
    override suspend fun freezeClosedDistributionMonths(cutoffMonth: String): List<String> = onEngine { engine.distributionFreezeClosedMonths(cutoffMonth) }
    override suspend fun isDistributionMonthFixed(month: String): Boolean = onEngine { engine.distributionIsMonthFixed(month) }
    override suspend fun isDistributionMonthAutoFixed(month: String): Boolean = onEngine { engine.distributionIsMonthAutoFixed(month) }
    override suspend fun freezeDistributionMonth(month: String, autoFixed: Boolean): DistributionFrozenRow = onEngine { engine.distributionFreezeMonth(month, autoFixed).let(::toDistributionFrozenRow) }
    override suspend fun unfreezeDistributionMonth(month: String) = onEngine { engine.distributionUnfreezeMonth(month) }
    override suspend fun frozenDistributionRows(startMonth: String?, endMonth: String?): List<DistributionFrozenRow> = onEngine {
        engine.distributionFrozenRows(startMonth, endMonth).map(::toDistributionFrozenRow)
    }

    override suspend fun listDebts(): List<DebtItem> = onEngine {
        engine.listDebts().map(::toDebtItem)
    }

    override suspend fun listDebtPayments(debtId: Long): List<DebtPaymentItem> = onEngine {
        engine.listDebtPayments(debtId).map(::toDebtPaymentItem)
    }

    override suspend fun createDebt(request: CreateDebtRequest): DebtItem = onEngine {
        engine.createDebt(
            NativeCreateDebtRequest(
                kind = request.kind,
                contactName = request.contactName,
                walletId = request.walletId,
                amount = request.amount,
                currency = request.currency,
                createdAt = request.createdAt,
                note = request.note,
            )
        ).let(::toDebtItem)
    }

    override suspend fun updateDebt(request: UpdateDebtRequest): DebtItem = onEngine {
        engine.updateDebt(
            NativeUpdateDebtRequest(
                debtId = request.debtId,
                contactName = request.contactName,
                amount = request.amount,
                createdAt = request.createdAt,
            )
        ).let(::toDebtItem)
    }

    override suspend fun registerDebtPayment(request: RegisterDebtPaymentRequest): DebtPaymentItem =
        onEngine {
            engine.registerDebtPayment(request.toNative()).let(::toDebtPaymentItem)
        }

    override suspend fun registerDebtWriteOff(request: RegisterDebtPaymentRequest): DebtPaymentItem =
        onEngine {
            engine.registerDebtWriteOff(request.toNative()).let(::toDebtPaymentItem)
        }

    override suspend fun closeDebt(request: RegisterDebtPaymentRequest): DebtItem = onEngine {
        engine.closeDebt(request.toNative()).let(::toDebtItem)
    }

    override suspend fun deleteDebt(debtId: Long): Boolean = onEngine {
        engine.deleteDebt(debtId)
    }

    override suspend fun deleteDebtPayment(paymentId: Long, deleteLinkedRecord: Boolean): DebtItem =
        onEngine {
            engine.deleteDebtPayment(paymentId, deleteLinkedRecord).let(::toDebtItem)
        }

    override suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem> = onEngine {
        engine.listMandatoryTemplates().map(::toMandatoryTemplateItem)
    }

    override suspend fun getMandatoryTemplate(templateId: Long): MandatoryTemplateItem? = onEngine {
        engine.getMandatoryTemplate(templateId)?.let(::toMandatoryTemplateItem)
    }

    override suspend fun createMandatoryTemplate(
        request: CreateMandatoryTemplateRequest,
    ): MandatoryTemplateItem = onEngine {
        engine.createMandatoryTemplate(
            NativeCreateMandatoryTemplateRequest(
                walletId = request.walletId,
                amountOriginal = request.amountOriginal,
                currency = request.currency,
                category = request.category,
                note = request.note,
                period = request.period,
                date = request.date,
            )
        ).let(::toMandatoryTemplateItem)
    }

    override suspend fun quoteMandatoryTemplate(request: MandatoryTemplateQuoteRequest): MandatoryTemplateQuote =
        onEngine {
            engine.quoteMandatoryTemplate(
                app.ledgera.engine.MandatoryTemplateQuoteRequest(
                    amountOriginal = request.amountOriginal,
                    currency = request.currency,
                    date = request.date,
                    rate = request.rate,
                )
            ).let { MandatoryTemplateQuote(rateAtOperation = it.rateAtOperation, amountBase = it.amountBase.toMoney()) }
        }

    override suspend fun updateMandatoryTemplate(
        templateId: Long,
        request: UpdateMandatoryTemplateRequest,
    ): MandatoryTemplateItem = onEngine {
        engine.updateMandatoryTemplate(
            templateId,
            NativeUpdateMandatoryTemplateRequest(
                walletId = request.walletId,
                amountOriginal = request.amountOriginal,
                amountBase = request.amountBase,
                period = request.period,
                date = request.date,
            )
        ).let(::toMandatoryTemplateItem)
    }

    override suspend fun deleteMandatoryTemplate(templateId: Long): Boolean = onEngine {
        engine.deleteMandatoryTemplate(templateId)
    }

    override suspend fun deleteAllMandatoryTemplates(): Long = onEngine {
        engine.deleteAllMandatoryTemplates()
    }

    override suspend fun addMandatoryToRecords(
        request: AddMandatoryToRecordsRequest,
    ): OperationRecord = onEngine {
        engine.addMandatoryToRecords(
            NativeAddMandatoryToRecordsRequest(
                templateId = request.templateId,
                date = request.date,
                walletId = request.walletId,
            )
        ).let(::toOperationRecord)
    }

    override suspend fun pendingPayments(today: String): PendingPaymentList = onEngine {
        val list = engine.pendingMandatoryPayments(today)
        PendingPaymentList(
            payments = list.payments.map { payment ->
                PendingPayment(
                    templateId = payment.templateId,
                    plannedDate = payment.plannedDate,
                    walletId = payment.walletId,
                    amountOriginal = payment.amountOriginal.toMoney(),
                    amountBase = payment.amountBase.toMoney(),
                    category = payment.category,
                    note = payment.note,
                    period = payment.period,
                    similarRecord = payment.similarRecord?.let { SimilarRecord(it.id, it.date, it.category) },
                )
            },
            remindedOn = list.remindedOn,
        )
    }

    override suspend fun previewPayments(payments: List<ConfirmPaymentRequest>): List<PaymentPreview> =
        onEngine {
            engine.previewMandatoryPayments(payments.map(::toNativeConfirmRequest)).map { row ->
                PaymentPreview(
                    state = row.state.toPaymentState(),
                    amountBase = row.amountBase.toMoney(),
                    balanceAfter = row.balanceAfter?.toMoney(),
                )
            }
        }

    override suspend fun confirmPayments(payments: List<ConfirmPaymentRequest>): Int = onEngine {
        engine.confirmMandatoryPayments(payments.map(::toNativeConfirmRequest)).createdRecords.size
    }

    override suspend fun skipPayments(payments: List<SkipPaymentRequest>): Unit = onEngine {
        engine.skipMandatoryPayments(
            payments.map { app.ledgera.engine.SkipMandatoryPaymentRequest(it.templateId, it.plannedDate) },
        )
        Unit
    }

    override suspend fun markPaymentsReminded(date: String): Unit = onEngine {
        engine.markMandatoryReminded(date)
    }

    private fun toNativeConfirmRequest(request: ConfirmPaymentRequest) =
        app.ledgera.engine.ConfirmMandatoryPaymentRequest(
            templateId = request.templateId,
            plannedDate = request.plannedDate,
            date = request.date,
            walletId = request.walletId,
            amountOriginal = request.amountOriginal,
        )

    private fun MandatoryConfirmStateDto.toPaymentState(): PaymentState = when (this) {
        MandatoryConfirmStateDto.READY -> PaymentState.Ready
        MandatoryConfirmStateDto.INSUFFICIENT_FUNDS -> PaymentState.InsufficientFunds
        MandatoryConfirmStateDto.WALLET_UNAVAILABLE -> PaymentState.WalletUnavailable
        MandatoryConfirmStateDto.INVALID_DATE -> PaymentState.InvalidDate
        MandatoryConfirmStateDto.INVALID_AMOUNT -> PaymentState.InvalidAmount
        MandatoryConfirmStateDto.NO_RATE -> PaymentState.NoRate
        MandatoryConfirmStateDto.ALREADY_DECIDED -> PaymentState.AlreadyDecided
    }

    override suspend fun previewImportMandatoryCsv(path: String): MandatoryImportResult =
        onEngine {
            engine.previewImportMandatoryCsv(path).toModel()
        }

    override suspend fun importMandatoryCsv(path: String): MandatoryImportResult =
        onEngine {
            engine.importMandatoryCsv(path).toModel()
        }

    override suspend fun exportMandatoryCsv(path: String): MandatoryExportResult =
        onEngine {
            engine.exportMandatoryCsv(path).toModel()
        }

    override suspend fun previewImportMandatoryXlsx(path: String): MandatoryImportResult =
        onEngine {
            engine.previewImportMandatoryXlsx(path).toModel()
        }

    override suspend fun importMandatoryXlsx(path: String): MandatoryImportResult =
        onEngine {
            engine.importMandatoryXlsx(path).toModel()
        }

    override suspend fun exportMandatoryXlsx(path: String): MandatoryExportResult =
        onEngine {
            engine.exportMandatoryXlsx(path).toModel()
        }

    override suspend fun runAudit(): List<AuditFinding> = onEngine {
        engine.auditRun().map {
            AuditFinding(
                check = it.check,
                severity = it.severity,
                message = it.message,
                entity = it.entity,
            )
        }
    }

    override suspend fun previewFullBackup(path: String, secret: String?): FullBackupResult = onEngine {
        withBackupErrors { engine.previewBackup(path, secret) }.toModel()
    }

    override suspend fun importFullBackup(path: String, secret: String?): FullBackupResult = onEngine {
        withBackupErrors { engine.importBackup(path, secret) }.toModel()
    }

    override suspend fun automaticBackups(): List<AutomaticBackup> = onEngine {
        withBackupErrors { engine.automaticBackups() }.map { AutomaticBackup(it.path, it.madeAt, it.`protected`) }
    }

    override suspend fun saveAutomaticBackup(path: String, target: String) = onEngine {
        withBackupErrors { engine.saveAutomaticBackup(path, target) }
    }

    override suspend fun exportFullBackup(path: String, password: String?): FullBackupResult = onEngine {
        withBackupErrors { engine.exportBackup(path, protect = password != null, password = password) }.toModel()
    }

    private fun CreateOperationRequest.toNative() = NativeCreateRecordRequest(
        recordType = type,
        date = date,
        walletId = walletId,
        amountOriginal = amountOriginal,
        currency = currency,
        rateAtOperation = rateAtOperation,
        amountBase = amountBase,
        category = category,
        note = note,
        tags = tags,
    )

    private fun UpdateOperationRequest.toNative() = NativeUpdateRecordRequest(
        recordType = type,
        date = date,
        walletId = walletId,
        amountOriginal = amountOriginal,
        currency = currency,
        rateAtOperation = rateAtOperation,
        amountBase = amountBase,
        category = category,
        note = note,
        tags = tags,
    )

    private fun Map<String, String>.toNativeTagColors(): List<NativeTagColorAssignment> =
        map { (name, color) -> NativeTagColorAssignment(name = name, color = color) }

    private fun CurrencyTransferRequest.toNative() = NativeCurrencyTransferRequest(
        fromWalletId = fromWalletId,
        toWalletId = toWalletId,
        date = date,
        amount = amount,
        amountCurrency = amountCurrency,
        note = note,
        commissionAmount = commissionAmount,
        commissionCurrency = commissionCurrency,
    )

    private fun app.ledgera.engine.CurrencyRateDto.toModel() =
        CurrencyRate(id, baseCurrency, currency, rate, effectiveDate, source, createdAt)

    private fun app.ledgera.engine.CurrencyProviderDefinitionDto.toModel() = CurrencyProviderDefinition(
        providerId, displayName, endpoint, httpMethod, responseFormat, currencyPath, ratePath,
        effectiveDatePath, aliasesJson, responseBaseCurrency, rateSemantics, authMode, credentialRef,
        requestBody, timeoutSeconds, retryCount, redirectLimit, schemaVersion, active, testedAt,
        createdAt, updatedAt,
    )

    private fun app.ledgera.engine.CurrencyProviderSettingDto.toModel() = CurrencyProviderSetting(
        providerId, mode, primaryEnabled, fallbackEnabled, credentialStatus, lastStatus, lastDiagnostic, lastCheckedAt,
    )

    private fun app.ledgera.engine.OperationDeleteResultDto.toModel() = OperationDeleteResult(
        deletedRecords = deletedRecords,
        deletedTransfers = deletedTransfers,
        deletedDebtLinkedRecords = deletedDebtLinkedRecords,
        skippedRecords = skippedRecords,
    )

    /**
     * Wallet mutations return the stored wallet, not its computed balance, so the item says so with
     * `balanceAvailable = false`. Callers refresh the list to show the real balance.
     */
    private fun app.ledgera.engine.WalletDto.toSettingsItemWithoutBalance() = WalletSettingsItem(
        id = id,
        name = name,
        currency = currency,
        initialBalance = initialBalance.toMoney(),
        balance = initialBalance.toMoney(),
        system = system,
        allowNegative = allowNegative,
        active = isActive,
        color = color,
        iconKey = icon,
        balanceAvailable = false,
    )

    private fun OperationFilter.toRecordFilterDto(): RecordFilterDto = RecordFilterDto(
        startDate = startDate,
        endDate = endDate,
        walletId = walletId,
        recordType = recordType,
        category = category,
        tag = tag,
        tagAnyCase = tagAnyCase,
        withoutTransfers = withoutTransfers,
        withoutTransferCategory = withoutTransferCategory,
        withoutMandatory = withoutMandatory,
        templateDecisionId = templateDecisionId,
    )

    private fun RecordFilterDto.toOperationFilter(): OperationFilter = OperationFilter(
        startDate = startDate,
        endDate = endDate,
        walletId = walletId,
        recordType = recordType,
        category = category,
        tag = tag,
        tagAnyCase = tagAnyCase,
        withoutTransfers = withoutTransfers,
        withoutTransferCategory = withoutTransferCategory,
        withoutMandatory = withoutMandatory,
        templateDecisionId = templateDecisionId,
    )

    private fun app.ledgera.engine.OperationSuggestionsDto.toOperationSuggestions(): OperationSuggestions =
        OperationSuggestions(
            tags = tags,
            incomeCategories = incomeCategories,
            expenseCategories = expenseCategories,
            notes = notes,
            incomeNotes = incomeNotes,
            expenseNotes = expenseNotes,
        )

    private fun app.ledgera.engine.TagColorDto.toTagColor(): TagColor = TagColor(name = name, color = color)

    private fun app.ledgera.engine.WalletBalanceSeriesDto.toWalletBalanceSeries(): WalletBalanceSeries =
        WalletBalanceSeries(
            walletId = walletId,
            currency = currency,
            startDate = startDate,
            endDate = endDate,
            balances = balances,
            change = change?.toMoney(),
        )

    private fun app.ledgera.engine.CurrencyRefreshStatusDto.toCurrencyRefreshStatus(): CurrencyRefreshStatus =
        CurrencyRefreshStatus(refreshId, backend, requestedProvider, selectedProvider, status, effectiveDate, fetchedAt, fallbackChain, diagnostic)

    private fun app.ledgera.engine.CurrencyProviderStatusDto.toCurrencyProviderStatus(): CurrencyProviderStatus =
        CurrencyProviderStatus(name, configured, selected, lastStatus, diagnostic)

    private fun app.ledgera.engine.WalletDto.toWalletOption(): WalletOption =
        WalletOption(id = id, name = name, currency = currency, color = color, iconKey = icon)

    /** Current-rate balances as wallet options; a wallet keeps its own currency, the balance its rate's. */
    private fun currentWalletOptions(
        wallets: List<app.ledgera.engine.WalletDto>,
        balances: List<app.ledgera.engine.WalletBalanceDto>,
    ): List<WalletOption> {
        val currenciesById = wallets.associate { it.id to it.currency }
        return balances.map {
            WalletOption(
                id = it.walletId,
                name = it.name,
                currency = currenciesById[it.walletId] ?: it.currency,
                balance = it.balance.toMoney(),
                color = it.color,
                iconKey = it.icon,
                missingRates = it.missingRates,
                ownBalance = it.ownBalance?.toMoney(),
            )
        }
    }

    /**
     * The wallet list stays usable when balances cannot be computed ([balances] null), but a missing balance is reported as unavailable, never as
     * the initial balance.
     */
    private fun settingsWalletItems(
        wallets: List<app.ledgera.engine.WalletDto>,
        balances: List<app.ledgera.engine.WalletBalanceDto>?,
    ): List<WalletSettingsItem> {
        val balancesById = balances?.associateBy { it.walletId }
        return wallets.map { wallet ->
            val currentBalance = balancesById?.get(wallet.id)
            WalletSettingsItem(
                id = wallet.id,
                name = wallet.name,
                currency = wallet.currency,
                initialBalance = wallet.initialBalance.toMoney(),
                balance = (currentBalance?.balance ?: wallet.initialBalance).toMoney(),
                system = wallet.system,
                allowNegative = wallet.allowNegative,
                active = wallet.isActive,
                color = wallet.color,
                iconKey = wallet.icon,
                balanceAvailable = balancesById != null,
                missingRates = currentBalance?.missingRates.orEmpty(),
                ownBalance = currentBalance?.ownBalance?.toMoney(),
            )
        }
    }

    private fun toOperationRecord(record: app.ledgera.engine.RecordDto): OperationRecord =
        OperationRecord(
            id = record.id,
            type = record.recordType,
            date = record.date,
            walletId = record.walletId,
            transferId = record.transferId,
            relatedDebtId = record.relatedDebtId,
            amountOriginal = record.amountOriginal.toMoney(),
            currency = record.currency,
            rateAtOperation = record.rateAtOperation,
            amountBase = record.amountBase.toMoney(),
            category = record.category,
            note = record.note,
            tags = record.tags,
            key = record.key,
            debtKey = record.debtKey,
            templateKey = record.templateKey,
        )

    private fun toTransferDetails(transfer: app.ledgera.engine.TransferDto): TransferDetails =
        TransferDetails(
            id = transfer.id,
            fromWalletId = transfer.fromWalletId,
            toWalletId = transfer.toWalletId,
            date = transfer.date,
            amountOriginal = transfer.amountOriginal.toMoney(),
            currency = transfer.currency,
            rateAtOperation = transfer.rateAtOperation,
            amountBase = transfer.amountBase.toMoney(),
            note = transfer.note,
        )

    private fun toBudgetItem(budget: app.ledgera.engine.BudgetDto): BudgetItem =
        BudgetItem(
            id = budget.id,
            category = budget.category,
            scopeType = budget.scopeType,
            scopeValue = budget.scopeValue,
            startDate = budget.startDate,
            endDate = budget.endDate,
            limitBase = budget.limitBase.toMoney(),
            includeMandatory = budget.includeMandatory,
        )

    private fun toDebtItem(debt: app.ledgera.engine.DebtDto): DebtItem =
        DebtItem(
            id = debt.id,
            contactName = debt.contactName,
            kind = debt.kind,
            totalAmount = debt.totalAmount.toMoney(),
            remainingAmount = debt.remainingAmount.toMoney(),
            currency = debt.currency,
            interestRate = debt.interestRate,
            status = debt.status,
            createdAt = debt.createdAt,
            closedAt = debt.closedAt,
            overpaidAmount = debt.overpaidAmount?.toMoney(),
            key = debt.key,
        )

    private fun toDebtPaymentItem(payment: app.ledgera.engine.DebtPaymentDto): DebtPaymentItem =
        DebtPaymentItem(
            id = payment.id,
            debtId = payment.debtId,
            recordId = payment.recordId,
            operationType = payment.operationType,
            principalPaid = payment.principalPaid.toMoney(),
            isWriteOff = payment.isWriteOff,
            paymentDate = payment.paymentDate,
            recordKey = payment.recordKey,
        )

    private fun toMandatoryTemplateItem(template: app.ledgera.engine.MandatoryTemplateDto): MandatoryTemplateItem =
        MandatoryTemplateItem(
            id = template.id,
            walletId = template.walletId,
            amountOriginal = template.amountOriginal.toMoney(),
            currency = template.currency,
            rateAtOperation = template.rateAtOperation,
            amountBase = template.amountBase.toMoney(),
            category = template.category,
            note = template.note,
            period = template.period,
            date = template.date,
            autoPay = template.autoPay,
            key = template.key,
            paymentsFilter = template.paymentsFilter?.toOperationFilter(),
        )

    private fun RegisterDebtPaymentRequest.toNative(): NativeRegisterDebtPaymentRequest =
        NativeRegisterDebtPaymentRequest(
            debtId = debtId,
            walletId = walletId,
            amount = amount,
            paymentDate = paymentDate,
            note = note,
        )

    private fun OperationImportResultDto.toModel(): OperationImportResult =
        OperationImportResult(
            imported = imported,
            skipped = skipped,
            errors = errors,
            dryRun = dryRun,
            blockingErrors = blockingErrors,
        )

    private fun OperationExportResultDto.toModel(): OperationExportResult =
        OperationExportResult(exportedRows = exportedRows, path = path)

    private fun MandatoryImportResultDto.toModel(): MandatoryImportResult =
        MandatoryImportResult(
            imported = imported,
            skipped = skipped,
            errors = errors,
            dryRun = dryRun,
            blockingErrors = blockingErrors,
        )

    private fun MandatoryExportResultDto.toModel(): MandatoryExportResult =
        MandatoryExportResult(exportedRows = exportedRows, path = path)

    private fun FullBackupResultDto.toModel(): FullBackupResult =
        FullBackupResult(path = path, importedRows = importedRows, budgetRows = budgetRows, distributionRows = distributionRows, assetRows = assetRows, assetSnapshotRows = assetSnapshotRows, goalRows = goalRows, currencyRateRows = currencyRateRows, checksum = checksum, syncedDevices = syncedDevices, recordRows = recordRows)

    private fun toDistributionSubitem(value: app.ledgera.engine.DistributionSubitemDto) = DistributionSubitem(value.id, value.itemId, value.name, value.sortOrder, value.pct, value.pctMinor, value.isActive, value.amountBase.toMoney())
    private fun toDistributionItem(value: app.ledgera.engine.DistributionItemDto) = DistributionItem(value.id, value.name, value.groupName, value.sortOrder, value.pct, value.pctMinor, value.isActive, value.amountBase.toMoney(), value.subitems.map(::toDistributionSubitem))
    private fun toDistributionMonthly(value: app.ledgera.engine.DistributionMonthlyDto) = DistributionMonthlyResult(value.month, value.netIncomeBase.toMoney(), value.isNegative, value.items.map(::toDistributionItem))
    private fun toDistributionFrozenRow(value: app.ledgera.engine.DistributionFrozenRowDto) = DistributionFrozenRow(value.month, value.columns.map { DistributionColumn(it.key, it.label, it.value) }, value.isNegative, value.autoFixed)
    private fun toDashboardAsset(value: app.ledgera.engine.AssetDto) = DashboardAsset(value.id, value.name, value.category, value.currency, value.isActive, value.createdAt, value.note, value.currentValue.toMoney(), value.currentSnapshotDate)
    private fun toDashboardGoal(value: app.ledgera.engine.GoalDto) = DashboardGoal(value.id, value.title, value.targetAmount.toMoney(), value.currency, value.targetDate, value.isCompleted, value.createdAt, value.note, value.currentAmount.toMoney(), value.assetIds, value.money?.let { GoalMoney(it.walletIds, it.assetIds) })
    private fun app.ledgera.engine.DashboardDto.toDashboardSnapshot() = DashboardSnapshot(
        baseCurrency = baseCurrency,
        netWorth = netWorth.toMoney(),
        totalAssets = totalAssets.toMoney(),
        activeAssetCount = activeAssetCount,
        totalAssetCount = totalAssetCount,
        completedGoalCount = completedGoalCount,
        totalGoalCount = totalGoalCount,
        capital = capital.map { DashboardCapitalPoint(it.month, it.balanceBase.toMoney()) },
        assetBreakdown = assetBreakdown.map { DashboardAssetBreakdown(it.label, it.amountBase.toMoney(), it.assetCount, it.color) },
        assets = assets.map(::toDashboardAsset),
        goals = goals.map(::toDashboardGoal),
        wallets = currentWalletOptions(engine.listWallets(), wallets),
        missingRates = missingRates,
    )
}

private fun GoalRequest.toNative() = app.ledgera.engine.GoalRequestDto(
    title = title,
    targetAmount = targetAmount,
    currency = currency,
    targetDate = targetDate,
    note = note,
    money = money?.toNative(),
)

private fun GoalMoney.toNative() = app.ledgera.engine.GoalMoneyDto(walletIds, assetIds)

private fun ReportFilters.toNative() = NativeReportFiltersDto(
    walletId = walletId,
    periodStart = periodStart,
    periodEnd = periodEnd,
    category = category,
    tag = tag,
    tagMode = tagMode,
    totalsMode = totalsMode,
    groupByCategory = groupByCategory,
    language = language,
    region = region,
)

private fun ReportExportResultDto.toModel() = ReportExportResult(exportedRows, path)

private fun ReportPdfPalette.toNative() = ReportPdfThemeDto(
    primary = primary,
    onPrimary = onPrimary,
    primaryContainer = primaryContainer,
    onPrimaryContainer = onPrimaryContainer,
    surface = surface,
    surfaceVariant = surfaceVariant,
    onSurface = onSurface,
    onSurfaceVariant = onSurfaceVariant,
    outline = outline,
    outlineVariant = outlineVariant,
    income = income,
    expense = expense,
)

private fun List<SyncTableCountDto>.toModel() = map { SyncTableCount(it.tableName, it.count) }

private fun SyncPeerResultDto.toModel() = SyncPeerResult(
    deviceId = deviceId,
    name = name,
    received = received,
    error = error?.toModel(),
    sent = sent,
    receivedByTable = receivedByTable.toModel(),
    sentByTable = sentByTable.toModel(),
    waitsForPeer = waitsForPeer,
)

private fun NativeSyncAskWant.toModel(): SyncAskWant = when (this) {
    NativeSyncAskWant.TAKE -> SyncAskWant.TAKE
    NativeSyncAskWant.GIVE -> SyncAskWant.GIVE
    NativeSyncAskWant.MERGE -> SyncAskWant.MERGE
}

private fun SyncJoinResultDto.toModel() =
    SyncJoinResult(groupKey, peerDeviceId, peerName, received, peerFingerprint, backupPath, unfinished)

internal fun SavedLedger.toNative() = SavedLedgerDto(ledger, groupKey, baseCurrency, name)

internal fun ProfileGroup.toNative() = OtherLedgerDto(profileId, ledger.orEmpty(), groupKey)

private fun RelayStatusDto.toModel() = CloudStatus(
    running = running,
    server = server,
    email = email,
    online = online,
    signedOut = signedOut,
    erased = erased,
    needsPairing = needsPairing,
    syncing = syncing,
    lastSyncSeconds = lastSyncS,
    sent = sent,
    received = received,
    pairingOpen = pairingOpen,
    pairingExpiresInSeconds = pairingExpiresInS,
    lastError = lastError?.toModel(),
)

private fun SyncStatusDto.toModel() = SyncStatus(
    running = running,
    deviceId = deviceId,
    deviceName = deviceName,
    port = port,
    paired = paired,
    pairingOpen = pairingOpen,
    pairingExpiresInSeconds = pairingExpiresInS,
    discoveryActive = discoveryActive,
    lastError = lastError?.toModel(),
    fingerprint = fingerprint,
    autoSync = autoSync,
    syncing = syncing,
    syncingLeft = syncingLeft,
    lastSyncSeconds = lastSyncS,
    pendingChanges = pendingChanges,
    pendingClockAhead = pendingClockAhead,
    ledger = ledger,
    baseCurrency = baseCurrency,
)
