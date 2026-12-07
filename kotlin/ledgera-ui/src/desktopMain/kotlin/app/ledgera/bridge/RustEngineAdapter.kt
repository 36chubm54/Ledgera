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
import app.ledgera.engine.SyncStartRequest as NativeSyncStartRequest
import app.ledgera.engine.SyncStatusDto
import app.ledgera.engine.DashboardAssetSnapshotUpdate as NativeDashboardAssetSnapshotUpdate
import app.ledgera.engine.FullBackupResultDto
import app.ledgera.engine.MandatoryExportResultDto
import app.ledgera.engine.MandatoryImportResultDto
import app.ledgera.engine.OperationExportResultDto
import app.ledgera.engine.OperationImportResultDto
import app.ledgera.engine.RecordFilterDto
import app.ledgera.engine.ReportFiltersDto as NativeReportFiltersDto
import app.ledgera.engine.AnalyticsFiltersDto as NativeAnalyticsFiltersDto
import app.ledgera.engine.ReportExportResultDto
import app.ledgera.engine.RegisterDebtPaymentRequest as NativeRegisterDebtPaymentRequest
import app.ledgera.engine.UpdateMandatoryTemplateRequest as NativeUpdateMandatoryTemplateRequest
import app.ledgera.engine.UpdateRecordRequest as NativeUpdateRecordRequest
import app.ledgera.engine.UpdateTransferRequest as NativeUpdateTransferRequest
import app.ledgera.engine.TagColorAssignment as NativeTagColorAssignment
import app.ledgera.model.AddMandatoryToRecordsRequest
import app.ledgera.model.AuditFinding
import app.ledgera.model.SyncConflict
import app.ledgera.model.SyncJoinResult
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.model.SyncPairing
import app.ledgera.model.SyncPeer
import app.ledgera.model.SyncPeerResult
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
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
import app.ledgera.model.MandatoryAutoPayResult
import app.ledgera.model.MandatoryExportResult
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.RegisterDebtPaymentRequest
import app.ledgera.model.TransferDetails
import app.ledgera.model.UpdateMandatoryTemplateRequest
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.model.UpdateTransferRequest
import app.ledgera.model.UpdateTransferResult
import app.ledgera.model.WalletDeleteResult
import app.ledgera.model.WalletOption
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
import app.ledgera.model.ReportSummary
import app.ledgera.model.ReportTagRow
import app.ledgera.model.ReportTransferRow
import app.ledgera.model.AnalyticsFilters
import app.ledgera.runtime.DesktopCredentialStore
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
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.ReportFilters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class RustEngineAdapter(dbPath: String) : EngineAdapter {
    init {
        NativeLibraryLoader.ensureAvailable()
    }

    private val engine = LedgeraEngine(dbPath)

    init {
        engine.normalizeTagColors()
    }

    override suspend fun status(): EngineStatus = withContext(Dispatchers.IO) {
        engine.engineStatus().let { EngineStatus(it.ok, it.dbPath, it.message) }
    }

    override suspend fun generateReport(filters: ReportFilters): ReportResult = withContext(Dispatchers.IO) {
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
                        netWorthFixed = value.netWorthFixed,
                        netWorthCurrent = value.netWorthCurrent,
                        initialBalance = value.initialBalance,
                        recordsTotalFixed = value.recordsTotalFixed,
                        recordsTotalCurrent = value.recordsTotalCurrent,
                        finalBalanceFixed = value.finalBalanceFixed,
                        finalBalanceCurrent = value.finalBalanceCurrent,
                        fxDifference = value.fxDifference,
                        recordsCount = value.recordsCount,
                        balanceLabel = value.balanceLabel,
                        activeTag = value.activeTag,
                        transfersCount = value.transfersCount,
                        transferNetFixed = value.transferNetFixed,
                        transferNetCurrent = value.transferNetCurrent,
                    )
                },
                operations = dto.operations.map { value -> ReportOperationRow(value.date, value.typeLabel, value.kind, value.category, value.tagsText, value.amountBase, value.amountCurrent, value.note) },
                monthly = dto.monthly.map { value -> ReportMonthlyRow(value.month, value.income, value.expenses, value.incomeCurrent, value.expensesCurrent) },
                categories = dto.categories.map { value -> ReportCategoryRow(value.category, value.operationsCount, value.totalBase, value.totalCurrent) },
                tags = dto.tags.map { value -> ReportTagRow(value.tag, value.operationsCount, value.totalBase, value.totalCurrent) },
                debts = dto.debts.map { value -> ReportDebtRow(value.contactName, value.kind, value.status, value.createdAt, value.closedAt, value.currency, value.totalAmount, value.remainingAmount, value.settledAmount, value.progressPercent) },
                transfers = dto.transfers.map { value ->
                    ReportTransferRow(
                        transferId = value.transferId,
                        date = value.date,
                        fromWalletId = value.fromWalletId,
                        fromWalletName = value.fromWalletName,
                        toWalletId = value.toWalletId,
                        toWalletName = value.toWalletName,
                        sourceAmount = value.sourceAmount,
                        sourceCurrency = value.sourceCurrency,
                        targetAmount = value.targetAmount,
                        targetCurrency = value.targetCurrency,
                        historicalRate = value.historicalRate,
                        sourceAmountBase = value.sourceAmountBase,
                        targetAmountBase = value.targetAmountBase,
                        sourceAmountCurrent = value.sourceAmountCurrent,
                        targetAmountCurrent = value.targetAmountCurrent,
                        commissionAmount = value.commissionAmount,
                        commissionCurrency = value.commissionCurrency,
                        commissionAmountBase = value.commissionAmountBase,
                        commissionAmountCurrent = value.commissionAmountCurrent,
                        tagsText = value.tagsText,
                        note = value.note,
                        integrityStatus = value.integrityStatus,
                        integrityMessage = value.integrityMessage,
                    )
                },
            )
        }
    }

    override suspend fun generateAnalyticsSnapshot(filters: AnalyticsFilters): AnalyticsSnapshot = withContext(Dispatchers.IO) {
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
                        netWorthBase = value.netWorthBase,
                        savingsRate = value.savingsRate,
                        burnRate = value.burnRate,
                        averageMonthlyIncome = value.averageMonthlyIncome,
                        averageMonthlyExpenses = value.averageMonthlyExpenses,
                        yearIncome = value.yearIncome,
                        yearExpense = value.yearExpense,
                    )
                },
                capital = dto.capital.map { AnalyticsCapitalPoint(it.month, it.balanceBase) },
                categories = dto.categories.map { it.toAnalyticsBreakdownRow() },
                groupedCategories = dto.groupedCategories.map { it.toAnalyticsBreakdownRow() },
                tags = dto.tags.map { it.toAnalyticsBreakdownRow() },
                infographicCategories = dto.infographicCategories.map { it.toAnalyticsBreakdownRow() },
                monthly = dto.monthly.map { AnalyticsMonthlyRow(it.month, it.incomeBase, it.expensesBase, it.cashflowBase, it.savingsRate) },
                daily = dto.daily.map { AnalyticsDailyRow(it.day, it.incomeBase, it.expensesBase) },
                infographicMonthly = dto.infographicMonthly.map { AnalyticsMonthlyRow(it.month, it.incomeBase, it.expensesBase, it.cashflowBase, it.savingsRate) },
                infographicDaily = dto.infographicDaily.map { AnalyticsDailyRow(it.day, it.incomeBase, it.expensesBase) },
                suggestedCategories = dto.suggestedCategories,
                suggestedTags = dto.suggestedTags,
                infographicMonths = dto.infographicMonths,
                infographicYears = dto.infographicYears,
            )
        }
    }

    private fun app.ledgera.engine.AnalyticsBreakdownRowDto.toAnalyticsBreakdownRow(): AnalyticsBreakdownRow =
        AnalyticsBreakdownRow(
            label = label,
            amountBase = amountBase,
            recordCount = recordCount,
            color = color,
            isOther = isOther,
            details = details.map { app.ledgera.model.AnalyticsBreakdownDetail(it.label, it.amountBase, it.recordCount) },
        )

    override suspend fun listAnalyticsCategories(periodStart: String, periodEnd: String): List<String> = withContext(Dispatchers.IO) {
        engine.listAnalyticsCategories(periodStart, periodEnd)
    }

    override suspend fun listAnalyticsTags(periodStart: String, periodEnd: String): List<String> = withContext(Dispatchers.IO) {
        engine.listAnalyticsTags(periodStart, periodEnd)
    }

    override suspend fun listAnalyticsMonths(): List<String> = withContext(Dispatchers.IO) {
        engine.listAnalyticsMonths()
    }

    override suspend fun listAnalyticsYears(): List<String> = withContext(Dispatchers.IO) {
        engine.listAnalyticsYears()
    }

    override suspend fun dashboardSnapshot(): DashboardSnapshot = withContext(Dispatchers.IO) {
        engine.dashboardSnapshot().toDashboardSnapshot()
    }
    override suspend fun dashboardAssets(activeOnly: Boolean): List<DashboardAsset> = withContext(Dispatchers.IO) {
        engine.dashboardAssets(activeOnly).map(::toDashboardAsset)
    }
    override suspend fun createDashboardAsset(name: String, category: String, currency: String, value: String, snapshotDate: String, note: String): DashboardAsset = withContext(Dispatchers.IO) {
        engine.dashboardCreateAsset(name, category, currency, value, snapshotDate, note).let(::toDashboardAsset)
    }
    override suspend fun updateDashboardAsset(assetId: Long, name: String, category: String, currency: String, value: String, snapshotDate: String, note: String): DashboardAsset = withContext(Dispatchers.IO) {
        engine.dashboardUpdateAsset(assetId, name, category, currency, value, snapshotDate, note).let(::toDashboardAsset)
    }
    override suspend fun addDashboardAssetSnapshot(assetId: Long, value: String, snapshotDate: String, note: String): DashboardAsset = withContext(Dispatchers.IO) {
        engine.dashboardAddAssetSnapshot(assetId, value, snapshotDate, note).let(::toDashboardAsset)
    }
    override suspend fun addDashboardAssetSnapshots(updates: List<DashboardAssetSnapshotUpdate>, snapshotDate: String): List<DashboardAsset> = withContext(Dispatchers.IO) {
        engine.dashboardAddAssetSnapshots(
            updates.map { update -> NativeDashboardAssetSnapshotUpdate(update.assetId, update.value, update.note) },
            snapshotDate,
        ).map(::toDashboardAsset)
    }
    override suspend fun setDashboardAssetActive(assetId: Long, active: Boolean): DashboardAsset = withContext(Dispatchers.IO) {
        engine.dashboardSetAssetActive(assetId, active).let(::toDashboardAsset)
    }
    override suspend fun dashboardGoals(): List<DashboardGoal> = withContext(Dispatchers.IO) { engine.dashboardGoals().map(::toDashboardGoal) }
    override suspend fun createDashboardGoal(title: String, targetAmount: String, currency: String, targetDate: String?, note: String): DashboardGoal = withContext(Dispatchers.IO) {
        engine.dashboardCreateGoal(title, targetAmount, currency, targetDate, note).let(::toDashboardGoal)
    }
    override suspend fun setDashboardGoalCompleted(goalId: Long, completed: Boolean) = withContext(Dispatchers.IO) { engine.dashboardSetGoalCompleted(goalId, completed) }
    override suspend fun deleteDashboardGoal(goalId: Long) = withContext(Dispatchers.IO) { engine.dashboardDeleteGoal(goalId) }

    override suspend fun startSync(request: SyncStartRequest): SyncStatus = withContext(Dispatchers.IO) {
        engine.syncStart(NativeSyncStartRequest(request.deviceName, request.port, request.discovery, request.groupKey)).toModel()
    }
    override suspend fun stopSync() = withContext(Dispatchers.IO) { engine.syncStop() }
    override suspend fun syncStatus(): SyncStatus? = withContext(Dispatchers.IO) { engine.syncStatus()?.toModel() }
    override suspend fun openSyncPairing(): SyncPairing = withContext(Dispatchers.IO) {
        engine.syncOpenPairing().let { SyncPairing(it.code, it.expiresInS, it.groupKey) }
    }
    override suspend fun closeSyncPairing() = withContext(Dispatchers.IO) { engine.syncClosePairing() }
    override suspend fun joinSyncGroup(address: String, code: String): SyncJoinResult = withContext(Dispatchers.IO) {
        engine.syncJoin(address, code).let { SyncJoinResult(it.groupKey, it.peerDeviceId, it.peerName, it.received) }
    }
    override suspend fun syncNow(): List<SyncPeerResult> = withContext(Dispatchers.IO) {
        engine.syncNow().map { SyncPeerResult(it.deviceId, it.name, it.received, it.error) }
    }
    override suspend fun nearbySyncDevices(): List<SyncNearbyDevice> = withContext(Dispatchers.IO) {
        engine.syncNearbyDevices().map { SyncNearbyDevice(it.deviceId, it.name, it.address, it.sameGroup, it.pairingOpen) }
    }
    override suspend fun syncPeers(): List<SyncPeer> = withContext(Dispatchers.IO) {
        engine.syncPeers().map { SyncPeer(it.deviceId, it.name, it.address, it.lastSyncAt, it.online) }
    }
    override suspend fun forgetSyncPeer(deviceId: String) = withContext(Dispatchers.IO) { engine.syncForgetPeer(deviceId) }
    override suspend fun syncConflicts(): List<SyncConflict> = withContext(Dispatchers.IO) {
        engine.syncConflicts().map { SyncConflict(it.tableName, it.uuid, it.lostHlc, it.wonHlc, it.recordedAt) }
    }

    override suspend fun reportWallets(): List<WalletOption> = listWallets()
    override suspend fun reportCategories(): List<String> =
        (listCategories("income") + listCategories("expense")).distinct().sorted()
    override suspend fun reportTags(): List<String> = listTags()
    override suspend fun reportTagColors(): Map<String, String> =
        listTagColors().associate { it.name.lowercase() to it.color }

    override suspend fun exportReportCsv(filters: ReportFilters, path: String): ReportExportResult =
        withContext(Dispatchers.IO) { engine.exportReportCsv(filters.toNative(), path).toModel() }
    override suspend fun exportReportXlsx(filters: ReportFilters, path: String): ReportExportResult =
        withContext(Dispatchers.IO) { engine.exportReportXlsx(filters.toNative(), path).toModel() }
    override suspend fun exportReportPdf(filters: ReportFilters, path: String): ReportExportResult =
        withContext(Dispatchers.IO) { engine.exportReportPdf(filters.toNative(), path).toModel() }

    override suspend fun baseCurrency(): String = withContext(Dispatchers.IO) {
        engine.baseCurrency()
    }
    override suspend fun currencyProviderCredentialStatus(providerId: String): String = withContext(Dispatchers.IO) {
        DesktopCredentialStore.status(providerId)
    }
    override suspend fun resolveCurrencyProviderCredential(providerId: String): String = withContext(Dispatchers.IO) {
        DesktopCredentialStore.resolve(providerId)
    }
    override suspend fun setCurrencyProviderCredential(providerId: String, secret: String): String = withContext(Dispatchers.IO) {
        DesktopCredentialStore.save(providerId, secret)
        DesktopCredentialStore.status(providerId)
    }
    override suspend fun setBaseCurrency(currency: String): String = withContext(Dispatchers.IO) { engine.setBaseCurrency(currency) }
    override suspend fun supportedCurrencies(): List<String> = withContext(Dispatchers.IO) { engine.supportedCurrencies() }
    override suspend fun currencyRates(): List<CurrencyRate> = withContext(Dispatchers.IO) {
        engine.currencyRates().map { CurrencyRate(it.id, it.baseCurrency, it.currency, it.rate, it.effectiveDate, it.source, it.createdAt) }
    }
    override suspend fun upsertCurrencyRate(baseCurrency: String, currency: String, rate: String, effectiveDate: String, source: String): CurrencyRate = withContext(Dispatchers.IO) {
        engine.upsertCurrencyRate(app.ledgera.engine.CurrencyRateRequest(baseCurrency, currency, rate, effectiveDate, source)).let {
            CurrencyRate(it.id, it.baseCurrency, it.currency, it.rate, it.effectiveDate, it.source, it.createdAt)
        }
    }
    override suspend fun deleteCurrencyRate(rateId: Long): Boolean = withContext(Dispatchers.IO) { engine.deleteCurrencyRate(rateId) }

    override suspend fun refreshCurrencyRates(request: CurrencyRefreshRequest): CurrencyRefreshResult = withContext(Dispatchers.IO) {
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
                credentialRef = request.credentialRef,
                timeoutSeconds = request.timeoutSeconds,
                dryRun = request.dryRun,
            )
        ).let {
            CurrencyRefreshResult(it.refreshId, it.status, it.selectedProvider, it.ratesCount, it.effectiveDate, it.fetchedAt, it.fallbackChain, it.diagnostic, it.stale)
        }
    }

    override suspend fun currencyRefreshStatus(): CurrencyRefreshStatus = withContext(Dispatchers.IO) {
        engine.currencyRefreshStatus().let {
            CurrencyRefreshStatus(it.refreshId, it.backend, it.requestedProvider, it.selectedProvider, it.status, it.effectiveDate, it.fetchedAt, it.fallbackChain, it.diagnostic)
        }
    }

    override suspend fun currencyRateSnapshots(): List<CurrencyRateSnapshot> = withContext(Dispatchers.IO) {
        engine.currencyRateSnapshots().map {
            CurrencyRateSnapshot(it.id, it.refreshId, it.provider, it.baseCurrency, it.currency, it.rate, it.effectiveDate, it.fetchedAt, it.status, it.diagnostic)
        }
    }

    override suspend fun currencyProviderStatuses(): List<CurrencyProviderStatus> = withContext(Dispatchers.IO) {
        engine.currencyProviderStatuses().map {
            CurrencyProviderStatus(it.name, it.configured, it.selected, it.lastStatus, it.diagnostic)
        }
    }

    override suspend fun currencyProviderDefinitions(): List<CurrencyProviderDefinition> = withContext(Dispatchers.IO) {
        engine.currencyProviderDefinitions().map {
            CurrencyProviderDefinition(it.providerId, it.displayName, it.endpoint, it.httpMethod, it.responseFormat, it.currencyPath, it.ratePath, it.effectiveDatePath, it.aliasesJson, it.responseBaseCurrency, it.rateSemantics, it.authMode, it.credentialRef, it.requestBody, it.timeoutSeconds, it.retryCount, it.redirectLimit, it.schemaVersion, it.active, it.testedAt, it.createdAt, it.updatedAt)
        }
    }

    override suspend fun currencyProviderSettings(): List<CurrencyProviderSetting> = withContext(Dispatchers.IO) {
        engine.currencyProviderSettings().map {
            CurrencyProviderSetting(it.providerId, it.mode, it.primaryEnabled, it.fallbackEnabled, it.credentialStatus, it.lastStatus, it.lastDiagnostic, it.lastCheckedAt)
        }
    }

    override suspend fun upsertCurrencyProviderSetting(request: CurrencyProviderSettingRequest): CurrencyProviderSetting = withContext(Dispatchers.IO) {
        engine.upsertCurrencyProviderSetting(
            app.ledgera.engine.CurrencyProviderSettingRequest(
                providerId = request.providerId,
                mode = request.mode,
                primaryEnabled = request.primaryEnabled,
                fallbackEnabled = request.fallbackEnabled,
                credentialStatus = request.credentialStatus,
            )
        ).let {
            CurrencyProviderSetting(it.providerId, it.mode, it.primaryEnabled, it.fallbackEnabled, it.credentialStatus, it.lastStatus, it.lastDiagnostic, it.lastCheckedAt)
        }
    }

    override suspend fun upsertCurrencyProviderDefinition(request: CurrencyProviderDefinitionRequest): CurrencyProviderDefinition = withContext(Dispatchers.IO) {
        engine.upsertCurrencyProviderDefinition(
            app.ledgera.engine.CurrencyProviderDefinitionRequest(
                providerId = request.providerId,
                displayName = request.displayName,
                endpoint = request.endpoint,
                httpMethod = request.httpMethod,
                responseFormat = request.responseFormat,
                currencyPath = request.currencyPath,
                ratePath = request.ratePath,
                effectiveDatePath = request.effectiveDatePath,
                aliasesJson = request.aliasesJson,
                responseBaseCurrency = request.responseBaseCurrency,
                rateSemantics = request.rateSemantics,
                authMode = request.authMode,
                credentialRef = request.credentialRef,
                requestBody = request.requestBody,
                timeoutSeconds = request.timeoutSeconds,
                retryCount = request.retryCount,
                redirectLimit = request.redirectLimit,
            )
        ).let {
            CurrencyProviderDefinition(it.providerId, it.displayName, it.endpoint, it.httpMethod, it.responseFormat, it.currencyPath, it.ratePath, it.effectiveDatePath, it.aliasesJson, it.responseBaseCurrency, it.rateSemantics, it.authMode, it.credentialRef, it.requestBody, it.timeoutSeconds, it.retryCount, it.redirectLimit, it.schemaVersion, it.active, it.testedAt, it.createdAt, it.updatedAt)
        }
    }

    override suspend fun deleteCurrencyProviderDefinition(providerId: String): Boolean = withContext(Dispatchers.IO) {
        engine.deleteCurrencyProviderDefinition(providerId)
    }

    override suspend fun testCurrencyProvider(request: CurrencyProviderTestRequest): CurrencyProviderTestResult = withContext(Dispatchers.IO) {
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
        withContext(Dispatchers.IO) {
            engine.listRecords(
                RecordFilterDto(
                    startDate = filter.startDate,
                    endDate = filter.endDate,
                    walletId = filter.walletId,
                    recordType = filter.recordType,
                )
            ).map(::toOperationRecord)
        }

    override suspend fun getRecord(recordId: Long): OperationRecord? = withContext(Dispatchers.IO) {
        engine.getRecord(recordId)?.let(::toOperationRecord)
    }

    override suspend fun createRecord(request: CreateOperationRequest): OperationRecord =
        withContext(Dispatchers.IO) {
            engine.createRecord(
                NativeCreateRecordRequest(
                    recordType = request.type,
                    date = request.date,
                    walletId = request.walletId,
                    amountOriginal = request.amountOriginal,
                    currency = request.currency,
                    rateAtOperation = request.rateAtOperation,
                    amountBase = request.amountBase,
                    category = request.category,
                    note = request.note,
                    tags = request.tags,
                )
            ).let(::toOperationRecord)
        }

    override suspend fun createRecordWithTagColors(request: CreateOperationRequest): OperationRecord =
        withContext(Dispatchers.IO) {
            engine.createRecordWithTagColors(
                NativeCreateRecordRequest(
                    recordType = request.type,
                    date = request.date,
                    walletId = request.walletId,
                    amountOriginal = request.amountOriginal,
                    currency = request.currency,
                    rateAtOperation = request.rateAtOperation,
                    amountBase = request.amountBase,
                    category = request.category,
                    note = request.note,
                    tags = request.tags,
                ),
                request.tagColors.map { (name, color) ->
                    NativeTagColorAssignment(name = name, color = color)
                },
            ).let(::toOperationRecord)
        }

    override suspend fun updateRecord(recordId: Long, request: UpdateOperationRequest): OperationRecord =
        withContext(Dispatchers.IO) {
            engine.updateRecord(
                recordId,
                NativeUpdateRecordRequest(
                    recordType = request.type,
                    date = request.date,
                    walletId = request.walletId,
                    amountOriginal = request.amountOriginal,
                    currency = request.currency,
                    rateAtOperation = request.rateAtOperation,
                    amountBase = request.amountBase,
                    category = request.category,
                    note = request.note,
                    tags = request.tags,
                )
            ).let(::toOperationRecord)
        }

    override suspend fun updateRecordWithTagColors(
        recordId: Long,
        request: UpdateOperationRequest,
    ): OperationRecord = withContext(Dispatchers.IO) {
        engine.updateRecordWithTagColors(
            recordId,
            NativeUpdateRecordRequest(
                recordType = request.type,
                date = request.date,
                walletId = request.walletId,
                amountOriginal = request.amountOriginal,
                currency = request.currency,
                rateAtOperation = request.rateAtOperation,
                amountBase = request.amountBase,
                category = request.category,
                note = request.note,
                tags = request.tags,
            ),
            request.tagColors.map { (name, color) ->
                NativeTagColorAssignment(name = name, color = color)
            },
        ).let(::toOperationRecord)
    }

    override suspend fun deleteRecord(recordId: Long): Boolean = withContext(Dispatchers.IO) {
        engine.deleteRecord(recordId)
    }

    override suspend fun createTransfer(request: CreateTransferRequest): CreateTransferResult =
        withContext(Dispatchers.IO) {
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

    override suspend fun createCurrencyTransfer(request: CurrencyTransferRequest): CurrencyTransferResult = withContext(Dispatchers.IO) {
        engine.createCurrencyTransfer(
            app.ledgera.engine.CurrencyTransferRequest(
                fromWalletId = request.fromWalletId,
                toWalletId = request.toWalletId,
                date = request.date,
                amount = request.amount,
                amountCurrency = request.amountCurrency,
                note = request.note,
                commissionAmount = request.commissionAmount,
                commissionCurrency = request.commissionCurrency,
            )
        ).let {
            CurrencyTransferResult(it.id, it.fromWalletId, it.toWalletId, it.date, it.sourceAmount, it.sourceCurrency, it.targetAmount, it.targetCurrency, it.conversionRate, it.note)
        }
    }

    override suspend fun quoteCurrencyTransfer(request: CurrencyTransferRequest): CurrencyTransferQuote = withContext(Dispatchers.IO) {
        engine.quoteCurrencyTransfer(
            app.ledgera.engine.CurrencyTransferRequest(
                fromWalletId = request.fromWalletId,
                toWalletId = request.toWalletId,
                date = request.date,
                amount = request.amount,
                amountCurrency = request.amountCurrency,
                note = request.note,
                commissionAmount = request.commissionAmount,
                commissionCurrency = request.commissionCurrency,
            )
        ).let { CurrencyTransferQuote(it.sourceAmount, it.sourceCurrency, it.targetAmount, it.targetCurrency, it.conversionRate, it.sourceRate, it.targetRate) }
    }

    override suspend fun getTransfer(transferId: Long): TransferDetails? = withContext(Dispatchers.IO) {
        engine.getTransfer(transferId)?.let(::toTransferDetails)
    }

    override suspend fun updateTransfer(
        transferId: Long,
        request: UpdateTransferRequest,
    ): UpdateTransferResult = withContext(Dispatchers.IO) {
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

    override suspend fun deleteTransfer(transferId: Long): Boolean = withContext(Dispatchers.IO) {
        engine.deleteTransfer(transferId)
    }

    override suspend fun deleteAllOperations(): OperationDeleteResult = withContext(Dispatchers.IO) {
        engine.deleteAllOperations().let {
            OperationDeleteResult(
                deletedRecords = it.deletedRecords,
                deletedTransfers = it.deletedTransfers,
                deletedDebtLinkedRecords = it.deletedDebtLinkedRecords,
                skippedRecords = it.skippedRecords,
            )
        }
    }

    override suspend fun deleteOperationsSelection(
        recordIds: List<Long>,
        transferIds: List<Long>,
    ): OperationDeleteResult = withContext(Dispatchers.IO) {
        engine.deleteOperationsSelection(recordIds, transferIds).let {
            OperationDeleteResult(
                deletedRecords = it.deletedRecords,
                deletedTransfers = it.deletedTransfers,
                deletedDebtLinkedRecords = it.deletedDebtLinkedRecords,
                skippedRecords = it.skippedRecords,
            )
        }
    }

    override suspend fun previewImportRecordsCsv(path: String): OperationImportResult =
        withContext(Dispatchers.IO) {
            engine.previewImportRecordsCsv(path).toModel()
        }

    override suspend fun importRecordsCsv(path: String): OperationImportResult =
        withContext(Dispatchers.IO) {
            engine.importRecordsCsv(path).toModel()
        }

    override suspend fun exportRecordsCsv(path: String): OperationExportResult =
        withContext(Dispatchers.IO) {
            engine.exportRecordsCsv(path).toModel()
        }

    override suspend fun previewImportRecordsXlsx(path: String): OperationImportResult =
        withContext(Dispatchers.IO) {
            engine.previewImportRecordsXlsx(path).toModel()
        }

    override suspend fun importRecordsXlsx(path: String): OperationImportResult =
        withContext(Dispatchers.IO) {
            engine.importRecordsXlsx(path).toModel()
        }

    override suspend fun exportRecordsXlsx(path: String): OperationExportResult =
        withContext(Dispatchers.IO) {
            engine.exportRecordsXlsx(path).toModel()
        }

    override suspend fun listTags(): List<String> = withContext(Dispatchers.IO) {
        engine.listTags()
    }

    override suspend fun listCategories(recordType: String): List<String> = withContext(Dispatchers.IO) {
        engine.listCategories(recordType)
    }

    override suspend fun listRecordNotes(recordType: String?): List<String> = withContext(Dispatchers.IO) {
        engine.listRecordNotes(recordType)
    }

    override suspend fun operationSuggestions(): OperationSuggestions = withContext(Dispatchers.IO) {
        engine.operationSuggestions().let {
            OperationSuggestions(
                tags = it.tags,
                incomeCategories = it.incomeCategories,
                expenseCategories = it.expenseCategories,
                notes = it.notes,
                incomeNotes = it.incomeNotes,
                expenseNotes = it.expenseNotes,
            )
        }
    }

    override suspend fun listTagColors(): List<TagColor> = withContext(Dispatchers.IO) {
        engine.listTagColors().map { TagColor(name = it.name, color = it.color) }
    }

    override suspend fun tagColorPalette(): List<String> = withContext(Dispatchers.IO) {
        engine.tagColorPalette()
    }

    override suspend fun listWallets(): List<WalletOption> = withContext(Dispatchers.IO) {
        engine.listWallets().filter { it.isActive }.map {
            WalletOption(id = it.id, name = it.name, currency = it.currency, color = it.color, iconKey = it.icon)
        }
    }

    override suspend fun walletBalances(): List<WalletOption> = withContext(Dispatchers.IO) {
        engine.walletBalances().map {
            WalletOption(
                id = it.walletId,
                name = it.name,
                currency = it.currency,
                balance = it.balance,
                color = it.color,
                iconKey = it.icon,
            )
        }
    }

    override suspend fun walletCurrentBalances(): List<WalletOption> = withContext(Dispatchers.IO) {
        val currenciesById = engine.listWallets().associate { it.id to it.currency }
        engine.walletCurrentBalances().map {
            WalletOption(
                id = it.walletId,
                name = it.name,
                currency = currenciesById[it.walletId] ?: it.currency,
                balance = it.balance,
                balanceCurrency = it.currency,
                color = it.color,
                iconKey = it.icon,
            )
        }
    }

    override suspend fun listWalletsForSettings(): List<WalletSettingsItem> = withContext(Dispatchers.IO) {
        val balancesById = runCatching { engine.walletCurrentBalances().associateBy { it.walletId } }
            .getOrDefault(emptyMap())
        engine.listWallets().map { wallet ->
            val currentBalance = balancesById[wallet.id]
            WalletSettingsItem(
                id = wallet.id,
                name = wallet.name,
                currency = wallet.currency,
                initialBalance = wallet.initialBalance,
                balance = currentBalance?.balance ?: wallet.initialBalance,
                system = wallet.system,
                allowNegative = wallet.allowNegative,
                active = wallet.isActive,
                balanceCurrency = currentBalance?.currency ?: wallet.currency,
                color = wallet.color,
                iconKey = wallet.icon,
            )
        }
    }

    override suspend fun createWallet(request: CreateWalletRequest): WalletSettingsItem =
        withContext(Dispatchers.IO) {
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
            WalletSettingsItem(
                id = created.id,
                name = created.name,
                currency = created.currency,
                initialBalance = created.initialBalance,
                balance = created.initialBalance,
                system = created.system,
                allowNegative = created.allowNegative,
                active = created.isActive,
                color = created.color,
                iconKey = created.icon,
            )
        }

    override suspend fun updateWalletProfile(request: UpdateWalletProfileRequest): WalletSettingsItem =
        withContext(Dispatchers.IO) {
            val updated = engine.updateWalletProfile(
                NativeWalletProfileRequest(
                    walletId = request.walletId,
                    name = request.name,
                    color = request.color,
                    icon = request.iconKey,
                )
            )
            WalletSettingsItem(
                id = updated.id,
                name = updated.name,
                currency = updated.currency,
                initialBalance = updated.initialBalance,
                balance = updated.initialBalance,
                system = updated.system,
                allowNegative = updated.allowNegative,
                active = updated.isActive,
                color = updated.color,
                iconKey = updated.icon,
            )
        }

    override suspend fun walletColorPalette(): List<String> = withContext(Dispatchers.IO) {
        engine.walletColorPalette()
    }

    override suspend fun walletIconCatalog(): List<String> = withContext(Dispatchers.IO) {
        engine.walletIconCatalog()
    }

    override suspend fun setSystemWalletInitialBalance(initialBalance: String): WalletSettingsItem =
        withContext(Dispatchers.IO) {
            engine.setSystemWalletInitialBalance(initialBalance).let { wallet ->
                WalletSettingsItem(
                    id = wallet.id,
                    name = wallet.name,
                    currency = wallet.currency,
                    initialBalance = wallet.initialBalance,
                    balance = wallet.initialBalance,
                    system = wallet.system,
                    allowNegative = wallet.allowNegative,
                    active = wallet.isActive,
                    color = wallet.color,
                    iconKey = wallet.icon,
                )
            }
        }

    override suspend fun setSystemWalletDetails(name: String, initialBalance: String): WalletSettingsItem =
        withContext(Dispatchers.IO) {
            engine.setSystemWalletDetails(name, initialBalance).let { wallet ->
                WalletSettingsItem(
                    id = wallet.id,
                    name = wallet.name,
                    currency = wallet.currency,
                    initialBalance = wallet.initialBalance,
                    balance = wallet.initialBalance,
                    system = wallet.system,
                    allowNegative = wallet.allowNegative,
                    active = wallet.isActive,
                    color = wallet.color,
                    iconKey = wallet.icon,
                )
            }
        }

    override suspend fun deleteWallet(walletId: Long): WalletDeleteResult = withContext(Dispatchers.IO) {
        val result = engine.deleteWallet(walletId)
        WalletDeleteResult(
            walletId = result.walletId,
            action = result.action,
        )
    }

    override suspend fun listBudgets(): List<BudgetItem> = withContext(Dispatchers.IO) {
        engine.listBudgets().map(::toBudgetItem)
    }

    override suspend fun budgetScopeSuggestions(scopeType: String): List<String> = withContext(Dispatchers.IO) {
        if (scopeType == "tag") engine.listTags()
        else (engine.listCategories("expense") + engine.listCategories("mandatory_expense")).distinct().sorted()
    }

    override suspend fun listBudgetResults(today: String?): List<BudgetResultItem> = withContext(Dispatchers.IO) {
        engine.listBudgetResults(today).map { result ->
            BudgetResultItem(
                budget = toBudgetItem(result.budget),
                spentBase = result.spentBase,
                spentMinor = result.spentMinor,
                remainingBase = result.remainingBase,
                usagePct = result.usagePct,
                timePct = result.timePct,
                status = result.status,
                paceStatus = result.paceStatus,
                forecastRemainingBase = result.forecastRemainingBase,
                forecastDeltaBase = result.forecastDeltaBase,
                forecastDaysLeft = result.forecastDaysLeft,
                forecastStatusKey = result.forecastStatusKey,
                forecastStatusParams = result.forecastStatusParams,
            )
        }
    }

    override suspend fun createBudget(request: CreateBudgetRequest): BudgetItem = withContext(Dispatchers.IO) {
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

    override suspend fun updateBudgetLimit(budgetId: Long, limitBase: String): BudgetItem = withContext(Dispatchers.IO) {
        engine.updateBudgetLimit(budgetId, limitBase).let(::toBudgetItem)
    }

    override suspend fun deleteBudget(budgetId: Long): Boolean = withContext(Dispatchers.IO) {
        engine.deleteBudget(budgetId)
    }

    override suspend fun distributionItems(activeOnly: Boolean): List<DistributionItem> = withContext(Dispatchers.IO) {
        engine.distributionItems(activeOnly).map(::toDistributionItem)
    }

    override suspend fun distributionSubitems(itemId: Long, activeOnly: Boolean): List<DistributionSubitem> = withContext(Dispatchers.IO) {
        engine.distributionSubitems(itemId, activeOnly).map(::toDistributionSubitem)
    }

    override suspend fun createDistributionItem(request: CreateDistributionItemRequest): DistributionItem = withContext(Dispatchers.IO) {
        engine.distributionCreateItem(NativeCreateDistributionItemRequest(request.name, request.groupName, request.sortOrder, request.pct)).let(::toDistributionItem)
    }

    override suspend fun createDistributionSubitem(request: CreateDistributionSubitemRequest): DistributionSubitem = withContext(Dispatchers.IO) {
        engine.distributionCreateSubitem(NativeCreateDistributionSubitemRequest(request.itemId, request.name, request.sortOrder, request.pct)).let(::toDistributionSubitem)
    }

    override suspend fun updateDistributionItemPct(itemId: Long, pct: Double): DistributionItem = withContext(Dispatchers.IO) {
        engine.distributionUpdateItemPct(itemId, pct).let(::toDistributionItem)
    }

    override suspend fun updateDistributionSubitemPct(subitemId: Long, pct: Double): DistributionSubitem = withContext(Dispatchers.IO) {
        engine.distributionUpdateSubitemPct(subitemId, pct).let(::toDistributionSubitem)
    }
    override suspend fun updateDistributionItem(itemId: Long, name: String, pct: Double): DistributionItem = withContext(Dispatchers.IO) {
        engine.distributionUpdateItem(itemId, name, pct).let(::toDistributionItem)
    }
    override suspend fun updateDistributionSubitem(subitemId: Long, name: String, pct: Double): DistributionSubitem = withContext(Dispatchers.IO) {
        engine.distributionUpdateSubitem(subitemId, name, pct).let(::toDistributionSubitem)
    }

    override suspend fun renameDistributionItem(itemId: Long, name: String): DistributionItem = withContext(Dispatchers.IO) {
        engine.distributionUpdateItemName(itemId, name).let(::toDistributionItem)
    }

    override suspend fun renameDistributionSubitem(subitemId: Long, name: String): DistributionSubitem = withContext(Dispatchers.IO) {
        engine.distributionUpdateSubitemName(subitemId, name).let(::toDistributionSubitem)
    }

    override suspend fun updateDistributionItemOrder(itemId: Long, order: Long) = withContext(Dispatchers.IO) { engine.distributionUpdateItemOrder(itemId, order) }
    override suspend fun updateDistributionSubitemOrder(subitemId: Long, order: Long) = withContext(Dispatchers.IO) { engine.distributionUpdateSubitemOrder(subitemId, order) }
    override suspend fun deleteDistributionItem(itemId: Long): Boolean = withContext(Dispatchers.IO) { engine.distributionDeleteItem(itemId); true }
    override suspend fun deleteDistributionSubitem(subitemId: Long): Boolean = withContext(Dispatchers.IO) { engine.distributionDeleteSubitem(subitemId); true }
    override suspend fun validateDistribution(): List<DistributionValidationError> = withContext(Dispatchers.IO) {
        engine.distributionValidate().map { DistributionValidationError(it.level, it.message) }
    }
    override suspend fun distributionHistory(startMonth: String, endMonth: String): List<DistributionMonthlyResult> = withContext(Dispatchers.IO) {
        engine.distributionHistory(startMonth, endMonth).map(::toDistributionMonthly)
    }
    override suspend fun distributionAvailableMonths(): List<String> = withContext(Dispatchers.IO) { engine.distributionAvailableMonths() }
    override suspend fun freezeClosedDistributionMonths(cutoffMonth: String): List<String> = withContext(Dispatchers.IO) { engine.distributionFreezeClosedMonths(cutoffMonth) }
    override suspend fun isDistributionMonthFixed(month: String): Boolean = withContext(Dispatchers.IO) { engine.distributionIsMonthFixed(month) }
    override suspend fun isDistributionMonthAutoFixed(month: String): Boolean = withContext(Dispatchers.IO) { engine.distributionIsMonthAutoFixed(month) }
    override suspend fun freezeDistributionMonth(month: String, autoFixed: Boolean): DistributionFrozenRow = withContext(Dispatchers.IO) { engine.distributionFreezeMonth(month, autoFixed).let(::toDistributionFrozenRow) }
    override suspend fun unfreezeDistributionMonth(month: String) = withContext(Dispatchers.IO) { engine.distributionUnfreezeMonth(month) }
    override suspend fun frozenDistributionRows(startMonth: String?, endMonth: String?): List<DistributionFrozenRow> = withContext(Dispatchers.IO) {
        engine.distributionFrozenRows(startMonth, endMonth).map(::toDistributionFrozenRow)
    }

    override suspend fun listDebts(): List<DebtItem> = withContext(Dispatchers.IO) {
        engine.listDebts().map {
            DebtItem(
                id = it.id,
                contactName = it.contactName,
                kind = it.kind,
                totalAmount = it.totalAmount,
                remainingAmount = it.remainingAmount,
                currency = it.currency,
                interestRate = it.interestRate,
                status = it.status,
                createdAt = it.createdAt,
                closedAt = it.closedAt,
            )
        }
    }

    override suspend fun listDebtPayments(debtId: Long): List<DebtPaymentItem> = withContext(Dispatchers.IO) {
        engine.listDebtPayments(debtId).map(::toDebtPaymentItem)
    }

    override suspend fun createDebt(request: CreateDebtRequest): DebtItem = withContext(Dispatchers.IO) {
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
        ).let {
            toDebtItem(it)
        }
    }

    override suspend fun registerDebtPayment(request: RegisterDebtPaymentRequest): DebtPaymentItem =
        withContext(Dispatchers.IO) {
            engine.registerDebtPayment(request.toNative()).let(::toDebtPaymentItem)
        }

    override suspend fun registerDebtWriteOff(request: RegisterDebtPaymentRequest): DebtPaymentItem =
        withContext(Dispatchers.IO) {
            engine.registerDebtWriteOff(request.toNative()).let(::toDebtPaymentItem)
        }

    override suspend fun closeDebt(request: RegisterDebtPaymentRequest): DebtItem = withContext(Dispatchers.IO) {
        engine.closeDebt(request.toNative()).let(::toDebtItem)
    }

    override suspend fun deleteDebt(debtId: Long): Boolean = withContext(Dispatchers.IO) {
        engine.deleteDebt(debtId)
    }

    override suspend fun deleteDebtPayment(paymentId: Long, deleteLinkedRecord: Boolean): DebtItem =
        withContext(Dispatchers.IO) {
            engine.deleteDebtPayment(paymentId, deleteLinkedRecord).let(::toDebtItem)
        }

    override suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem> = withContext(Dispatchers.IO) {
        engine.listMandatoryTemplates().map(::toMandatoryTemplateItem)
    }

    override suspend fun getMandatoryTemplate(templateId: Long): MandatoryTemplateItem? = withContext(Dispatchers.IO) {
        engine.getMandatoryTemplate(templateId)?.let(::toMandatoryTemplateItem)
    }

    override suspend fun createMandatoryTemplate(
        request: CreateMandatoryTemplateRequest,
    ): MandatoryTemplateItem = withContext(Dispatchers.IO) {
        engine.createMandatoryTemplate(
            NativeCreateMandatoryTemplateRequest(
                walletId = request.walletId,
                amountOriginal = request.amountOriginal,
                currency = request.currency,
                rateAtOperation = request.rateAtOperation,
                amountBase = request.amountBase,
                category = request.category,
                note = request.note,
                period = request.period,
                date = request.date,
            )
        ).let(::toMandatoryTemplateItem)
    }

    override suspend fun updateMandatoryTemplate(
        templateId: Long,
        request: UpdateMandatoryTemplateRequest,
    ): MandatoryTemplateItem = withContext(Dispatchers.IO) {
        engine.updateMandatoryTemplate(
            templateId,
            NativeUpdateMandatoryTemplateRequest(
                walletId = request.walletId,
                amountBase = request.amountBase,
                period = request.period,
                date = request.date,
            )
        ).let(::toMandatoryTemplateItem)
    }

    override suspend fun deleteMandatoryTemplate(templateId: Long): Boolean = withContext(Dispatchers.IO) {
        engine.deleteMandatoryTemplate(templateId)
    }

    override suspend fun deleteAllMandatoryTemplates(): Long = withContext(Dispatchers.IO) {
        engine.deleteAllMandatoryTemplates()
    }

    override suspend fun addMandatoryToRecords(
        request: AddMandatoryToRecordsRequest,
    ): OperationRecord = withContext(Dispatchers.IO) {
        engine.addMandatoryToRecords(
            NativeAddMandatoryToRecordsRequest(
                templateId = request.templateId,
                date = request.date,
                walletId = request.walletId,
            )
        ).let(::toOperationRecord)
    }

    override suspend fun applyMandatoryAutoPayments(today: String): MandatoryAutoPayResult =
        withContext(Dispatchers.IO) {
            engine.applyMandatoryAutoPayments(today).let { result ->
                MandatoryAutoPayResult(
                    createdRecords = result.createdRecords.map(::toOperationRecord),
                )
            }
        }

    override suspend fun previewImportMandatoryCsv(path: String): MandatoryImportResult =
        withContext(Dispatchers.IO) {
            engine.previewImportMandatoryCsv(path).toModel()
        }

    override suspend fun importMandatoryCsv(path: String): MandatoryImportResult =
        withContext(Dispatchers.IO) {
            engine.importMandatoryCsv(path).toModel()
        }

    override suspend fun exportMandatoryCsv(path: String): MandatoryExportResult =
        withContext(Dispatchers.IO) {
            engine.exportMandatoryCsv(path).toModel()
        }

    override suspend fun previewImportMandatoryXlsx(path: String): MandatoryImportResult =
        withContext(Dispatchers.IO) {
            engine.previewImportMandatoryXlsx(path).toModel()
        }

    override suspend fun importMandatoryXlsx(path: String): MandatoryImportResult =
        withContext(Dispatchers.IO) {
            engine.importMandatoryXlsx(path).toModel()
        }

    override suspend fun exportMandatoryXlsx(path: String): MandatoryExportResult =
        withContext(Dispatchers.IO) {
            engine.exportMandatoryXlsx(path).toModel()
        }

    override suspend fun runAudit(): List<AuditFinding> = withContext(Dispatchers.IO) {
        engine.auditRun().map {
            AuditFinding(
                check = it.check,
                severity = it.severity,
                message = it.message,
                entity = it.entity,
            )
        }
    }

    override suspend fun previewFullBackup(path: String): FullBackupResult = withContext(Dispatchers.IO) {
        engine.previewFullBackupJson(path).toModel()
    }

    override suspend fun importFullBackup(path: String): FullBackupResult = withContext(Dispatchers.IO) {
        engine.importFullBackupJson(path).toModel()
    }

    override suspend fun exportFullBackup(path: String): FullBackupResult = withContext(Dispatchers.IO) {
        engine.exportFullBackupJson(path).toModel()
    }

    private fun toOperationRecord(record: app.ledgera.engine.RecordDto): OperationRecord =
        OperationRecord(
            id = record.id,
            type = record.recordType,
            date = record.date,
            walletId = record.walletId,
            transferId = record.transferId,
            relatedDebtId = record.relatedDebtId,
            amountOriginal = record.amountOriginal,
            currency = record.currency,
            rateAtOperation = record.rateAtOperation,
            amountBase = record.amountBase,
            category = record.category,
            note = record.note,
            tags = record.tags,
        )

    private fun toTransferDetails(transfer: app.ledgera.engine.TransferDto): TransferDetails =
        TransferDetails(
            id = transfer.id,
            fromWalletId = transfer.fromWalletId,
            toWalletId = transfer.toWalletId,
            date = transfer.date,
            amountOriginal = transfer.amountOriginal,
            currency = transfer.currency,
            rateAtOperation = transfer.rateAtOperation,
            amountBase = transfer.amountBase,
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
            limitBase = budget.limitBase,
            limitBaseMinor = budget.limitBaseMinor,
            includeMandatory = budget.includeMandatory,
        )

    private fun toDebtItem(debt: app.ledgera.engine.DebtDto): DebtItem =
        DebtItem(
            id = debt.id,
            contactName = debt.contactName,
            kind = debt.kind,
            totalAmount = debt.totalAmount,
            remainingAmount = debt.remainingAmount,
            currency = debt.currency,
            interestRate = debt.interestRate,
            status = debt.status,
            createdAt = debt.createdAt,
            closedAt = debt.closedAt,
        )

    private fun toDebtPaymentItem(payment: app.ledgera.engine.DebtPaymentDto): DebtPaymentItem =
        DebtPaymentItem(
            id = payment.id,
            debtId = payment.debtId,
            recordId = payment.recordId,
            operationType = payment.operationType,
            principalPaid = payment.principalPaid,
            isWriteOff = payment.isWriteOff,
            paymentDate = payment.paymentDate,
        )

    private fun toMandatoryTemplateItem(template: app.ledgera.engine.MandatoryTemplateDto): MandatoryTemplateItem =
        MandatoryTemplateItem(
            id = template.id,
            walletId = template.walletId,
            amountOriginal = template.amountOriginal,
            currency = template.currency,
            rateAtOperation = template.rateAtOperation,
            amountBase = template.amountBase,
            category = template.category,
            note = template.note,
            period = template.period,
            date = template.date,
            autoPay = template.autoPay,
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
        FullBackupResult(path = path, importedRows = importedRows, budgetRows = budgetRows, distributionRows = distributionRows, assetRows = assetRows, assetSnapshotRows = assetSnapshotRows, goalRows = goalRows, currencyRateRows = currencyRateRows, checksum = checksum)

    private fun toDistributionSubitem(value: app.ledgera.engine.DistributionSubitemDto) = DistributionSubitem(value.id, value.itemId, value.name, value.sortOrder, value.pct, value.pctMinor, value.isActive, value.amountBase, value.amountMinor)
    private fun toDistributionItem(value: app.ledgera.engine.DistributionItemDto) = DistributionItem(value.id, value.name, value.groupName, value.sortOrder, value.pct, value.pctMinor, value.isActive, value.amountBase, value.amountMinor, value.subitems.map(::toDistributionSubitem))
    private fun toDistributionMonthly(value: app.ledgera.engine.DistributionMonthlyDto) = DistributionMonthlyResult(value.month, value.netIncomeBase, value.netIncomeMinor, value.isNegative, value.items.map(::toDistributionItem))
    private fun toDistributionFrozenRow(value: app.ledgera.engine.DistributionFrozenRowDto) = DistributionFrozenRow(value.month, value.columns.map { DistributionColumn(it.key, it.label, it.value) }, value.isNegative, value.autoFixed)
    private fun toDashboardAsset(value: app.ledgera.engine.AssetDto) = DashboardAsset(value.id, value.name, value.category, value.currency, value.isActive, value.createdAt, value.note, value.currentValue, value.currentValueMinor, value.currentSnapshotDate)
    private fun toDashboardGoal(value: app.ledgera.engine.GoalDto) = DashboardGoal(value.id, value.title, value.targetAmount, value.targetAmountMinor, value.currency, value.targetDate, value.isCompleted, value.createdAt, value.note, value.currentAmount, value.currentAmountMinor)
    private fun app.ledgera.engine.DashboardDto.toDashboardSnapshot() = DashboardSnapshot(
        baseCurrency = baseCurrency,
        netWorth = netWorth,
        totalAssets = totalAssets,
        activeAssetCount = activeAssetCount,
        totalAssetCount = totalAssetCount,
        completedGoalCount = completedGoalCount,
        totalGoalCount = totalGoalCount,
        capital = capital.map { DashboardCapitalPoint(it.month, it.balanceBase) },
        assetBreakdown = assetBreakdown.map { DashboardAssetBreakdown(it.label, it.amountBase, it.assetCount, it.color) },
        assets = assets.map(::toDashboardAsset),
        goals = goals.map(::toDashboardGoal),
    )
}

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

private fun SyncStatusDto.toModel() = SyncStatus(
    running = running,
    deviceId = deviceId,
    deviceName = deviceName,
    port = port,
    paired = paired,
    pairingOpen = pairingOpen,
    pairingExpiresInSeconds = pairingExpiresInS,
    discoveryActive = discoveryActive,
    lastError = lastError,
)
