package app.ledgera.model

data class OperationRecord(
    val id: Long,
    val type: String,
    val date: String,
    val walletId: Long,
    val transferId: Long? = null,
    val relatedDebtId: Long? = null,
    val amountOriginal: Money,
    val currency: String,
    val rateAtOperation: String,
    val amountBase: Money,
    val category: String,
    val note: String,
    val tags: List<String>,
    /** What links name the operation by; like the keys below, only the lists carry it. */
    val key: String? = null,
    /** The debt or loan it belongs to. */
    val debtKey: String? = null,
    /** The template a mandatory payment was booked from, when that is recorded. */
    val templateKey: String? = null,
)

data class OperationDraft(
    val id: Long? = null,
    val type: String = "expense",
    val date: String = "",
    val walletId: Long = 0,
    val amountOriginal: String = "",
    val currency: String = "KZT",
    val rateAtOperation: String = "1",
    val amountBase: String = "",
    val category: String = "",
    val note: String = "",
    val tagsText: String = "",
    val tagColors: Map<String, String> = emptyMap(),
)

data class OperationFilter(
    val startDate: String? = null,
    val endDate: String? = null,
    val walletId: Long? = null,
    /** `expense` covers mandatory payments too, as Analytics counts them. */
    val recordType: String? = null,
    val category: String? = null,
    val tag: String? = null,
    /** Budgets match a tag in any case; a tag chosen by hand matches exactly. */
    val tagAnyCase: Boolean = false,
    val withoutTransfers: Boolean = false,
    /** Together with [withoutTransfers]: also records of the old service category for transfers. */
    val withoutTransferCategory: Boolean = false,
    val withoutMandatory: Boolean = false,
    /** Only payments booked from one mandatory template: the one this decision belongs to. */
    val templateDecisionId: Long? = null,
)

/**
 * What the listed operations add up to in the base currency. A transfer counts as one
 * operation, and its amount is neither income nor an expense.
 */
data class OperationTotals(val count: Long, val income: Money, val expense: Money, val net: Money)

/** The categories the journal can be filtered by, by the type of their operations. */
data class OperationFilterCategories(val income: List<String>, val expense: List<String>)

data class CreateOperationRequest(
    val type: String,
    val date: String,
    val walletId: Long,
    val amountOriginal: String,
    val currency: String,
    val rateAtOperation: String,
    val amountBase: String,
    val category: String,
    val note: String,
    val tags: List<String> = emptyList(),
    val tagColors: Map<String, String> = emptyMap(),
)

data class UpdateOperationRequest(
    val type: String,
    val date: String,
    val walletId: Long,
    val transferId: Long? = null,
    val relatedDebtId: Long? = null,
    val amountOriginal: String,
    val currency: String,
    val rateAtOperation: String,
    val amountBase: String,
    val category: String,
    val note: String,
    val tags: List<String> = emptyList(),
    val tagColors: Map<String, String> = emptyMap(),
)

data class CreateTransferRequest(
    val fromWalletId: Long,
    val toWalletId: Long,
    val date: String,
    val amount: String,
    val currency: String,
    val note: String,
    val commissionAmount: String = "0",
    val commissionCurrency: String = "",
)

data class CreateTransferResult(
    val transferId: Long,
)

data class CurrencyTransferRequest(
    val fromWalletId: Long,
    val toWalletId: Long,
    val date: String,
    val amount: String,
    val amountCurrency: String,
    val note: String,
    val commissionAmount: String = "",
    val commissionCurrency: String = "",
)

data class CurrencyTransferResult(
    val id: Long,
    val fromWalletId: Long,
    val toWalletId: Long,
    val date: String,
    val sourceAmount: Money,
    val sourceCurrency: String,
    val targetAmount: Money,
    val targetCurrency: String,
    val conversionRate: String,
    val note: String,
)

data class CurrencyTransferQuote(
    val sourceAmount: Money,
    val sourceCurrency: String,
    val targetAmount: Money,
    val targetCurrency: String,
    val conversionRate: String,
    val sourceRate: String,
    val targetRate: String,
)

data class TransferDetails(
    val id: Long,
    val fromWalletId: Long,
    val toWalletId: Long,
    val date: String,
    val amountOriginal: Money,
    val currency: String,
    val rateAtOperation: String,
    val amountBase: Money,
    val note: String,
)

data class TransferDraft(
    val id: Long,
    val fromWalletId: Long = 0,
    val toWalletId: Long = 0,
    val date: String = "",
    val amount: String = "",
    val currency: String = "KZT",
    val note: String = "",
)

data class UpdateTransferRequest(
    val fromWalletId: Long,
    val toWalletId: Long,
    val date: String,
    val amount: String,
    val currency: String,
    val note: String,
)

data class UpdateTransferResult(
    val transferId: Long,
)

/** A wallet that may not go below zero but would, with the balance it would have. */
data class WalletOverdraft(val walletName: String, val balanceAfter: Money)

data class OperationDeleteResult(
    val deletedRecords: Long,
    val deletedTransfers: Long,
    val deletedDebtLinkedRecords: Long,
    val skippedRecords: Long,
)

data class OperationImportResult(
    val imported: Long,
    val skipped: Long,
    val errors: List<String>,
    val dryRun: Boolean,
    val blockingErrors: Boolean = false,
)

data class OperationExportResult(
    val exportedRows: Long,
    val path: String,
)

data class OperationSuggestions(
    val tags: List<String> = emptyList(),
    val incomeCategories: List<String> = emptyList(),
    val expenseCategories: List<String> = emptyList(),
    val notes: List<String> = emptyList(),
    val incomeNotes: List<String> = emptyList(),
    val expenseNotes: List<String> = emptyList(),
)

data class TagColor(
    val name: String,
    val color: String,
)

data class MandatoryImportResult(
    val imported: Long,
    val skipped: Long,
    val errors: List<String>,
    val dryRun: Boolean,
    val blockingErrors: Boolean = false,
)

data class MandatoryExportResult(
    val exportedRows: Long,
    val path: String,
)

data class WalletOption(
    val id: Long,
    val name: String,
    val currency: String,
    /** In the wallet's currency, or in the base currency for current-rate balances. */
    val balance: Money = Money.zero(currency),
    val color: String = "#2acbb9",
    val iconKey: String = "wallet",
    /** Currencies the balance needs and this device has no rate for; [balance] must not be shown then. */
    val missingRates: List<String> = emptyList(),
    /** The balance in the wallet's own currency, when [balance] is in another one and this one is known. */
    val ownBalance: Money? = null,
)

/**
 * Daily balance of one wallet over the sparkline window, oldest first, in [currency]
 * (the base currency at current rates). The last value equals the wallet's current balance.
 */
data class WalletBalanceSeries(
    val walletId: Long,
    val currency: String,
    val startDate: String,
    val endDate: String,
    val balances: List<Double>,
    /** `last - first`; `null` when the series is empty. */
    val change: Money?,
)

data class WalletSettingsItem(
    val id: Long,
    val name: String,
    val currency: String,
    val initialBalance: Money,
    /** In the wallet's currency, or in the base currency for current-rate balances. */
    val balance: Money,
    val system: Boolean,
    val allowNegative: Boolean,
    val active: Boolean,
    val color: String = "#2acbb9",
    val iconKey: String = "wallet",
    /** `false` when the engine could not compute the current balance; [balance] must not be shown. */
    val balanceAvailable: Boolean = true,
    /** Currencies the balance needs and this device has no rate for; [balance] must not be shown then. */
    val missingRates: List<String> = emptyList(),
    /** The balance in the wallet's own currency, when [balance] is in another one and this one is known. */
    val ownBalance: Money? = null,
)

data class CurrencyRate(
    val id: Long,
    val baseCurrency: String,
    val currency: String,
    val rate: String,
    val effectiveDate: String,
    val source: String,
    val createdAt: String,
)

data class CurrencyRefreshRequest(
    val refreshId: String = "",
    val backend: String = "python",
    val baseCurrency: String,
    val primaryProvider: String = "nbk",
    val fallbackProvider: String = "exchange_rate",
    val effectiveDate: String,
    val fetchedAt: String,
    val providerPayload: String = "",
    val payloadFormat: String = "",
    /** Key of the primary provider; the fallback has its own, so no key reaches another service. */
    val apiKey: String = "",
    val fallbackApiKey: String = "",
    val credentialRef: String = "",
    val timeoutSeconds: Long = 10,
    val dryRun: Boolean = false,
)

data class CurrencyProviderConfig(
    val backend: String = "python",
    val primaryProvider: String = "nbk",
    val fallbackProvider: String = "exchange_rate",
    val timeoutSeconds: Long = 10,
)

data class CurrencyRefreshResult(
    val refreshId: String,
    val status: String,
    val selectedProvider: String,
    val ratesCount: Long,
    val effectiveDate: String,
    val fetchedAt: String,
    val fallbackChain: String,
    val diagnostic: String,
    val stale: Boolean,
)

data class CurrencyRefreshStatus(
    val refreshId: String,
    val backend: String,
    val requestedProvider: String,
    val selectedProvider: String,
    val status: String,
    val effectiveDate: String,
    val fetchedAt: String,
    val fallbackChain: String,
    val diagnostic: String,
)

data class CurrencyRateSnapshot(
    val id: Long,
    val refreshId: String,
    val provider: String,
    val baseCurrency: String,
    val currency: String,
    val rate: String,
    val effectiveDate: String,
    val fetchedAt: String,
    val status: String,
    val diagnostic: String,
)

data class CurrencyProviderStatus(
    val name: String,
    val configured: Boolean,
    val selected: Boolean,
    val lastStatus: String,
    val diagnostic: String,
)

data class CurrencyProviderDefinitionRequest(
    val providerId: String,
    val displayName: String,
    val endpoint: String,
    val httpMethod: String = "GET",
    val responseFormat: String = "json",
    val currencyPath: String,
    val ratePath: String,
    val effectiveDatePath: String = "",
    val aliasesJson: String = "{}",
    val responseBaseCurrency: String,
    val rateSemantics: String = "quote_per_base",
    val authMode: String = "none",
    val credentialRef: String = "",
    val requestBody: String = "",
    val timeoutSeconds: Long = 10,
    val retryCount: Long = 0,
    val redirectLimit: Long = 3,
)

data class CurrencyProviderDefinition(
    val providerId: String,
    val displayName: String,
    val endpoint: String,
    val httpMethod: String,
    val responseFormat: String,
    val currencyPath: String,
    val ratePath: String,
    val effectiveDatePath: String,
    val aliasesJson: String,
    val responseBaseCurrency: String,
    val rateSemantics: String,
    val authMode: String,
    val credentialRef: String,
    val requestBody: String,
    val timeoutSeconds: Long,
    val retryCount: Long,
    val redirectLimit: Long,
    val schemaVersion: Long,
    val active: Boolean,
    val testedAt: String,
    val createdAt: String,
    val updatedAt: String,
)

data class CurrencyProviderSetting(
    val providerId: String,
    val mode: String,
    val primaryEnabled: Boolean,
    val fallbackEnabled: Boolean,
    val credentialStatus: String,
    val lastStatus: String,
    val lastDiagnostic: String,
    val lastCheckedAt: String,
)

data class CurrencyProviderSettingRequest(
    val providerId: String,
    val mode: String,
    val primaryEnabled: Boolean,
    val fallbackEnabled: Boolean,
    val credentialStatus: String,
)

data class CurrencyProviderTestRequest(
    val providerId: String,
    val baseCurrency: String,
    val effectiveDate: String,
    val testedAt: String,
    val providerPayload: String = "",
    val apiKey: String = "",
)

data class CurrencyProviderTestResult(
    val providerId: String,
    val status: String,
    val ratesCount: Long,
    val effectiveDate: String,
    val diagnostic: String,
    val activated: Boolean,
)

data class CreateWalletRequest(
    val name: String,
    val currency: String,
    val initialBalance: String,
    val allowNegative: Boolean,
    val color: String = "",
    val iconKey: String = "wallet",
)

data class UpdateWalletProfileRequest(
    val walletId: Long,
    val name: String,
    val color: String,
    val iconKey: String,
    val allowNegative: Boolean,
)

data class WalletDeleteResult(
    val walletId: Long,
    val action: String,
)

/** A copy the app made by itself of entries that the data of a sync group replaced or deleted. */
data class AutomaticBackup(
    val path: String,
    /** Unix time (s). */
    val madeAt: Long,
    /** It opens with the key of its ledger, elsewhere with its recovery key. */
    val protected: Boolean,
)

data class FullBackupResult(
    val path: String,
    /** Rows of all tables, most of which the person has never seen. */
    val importedRows: Long,
    val budgetRows: Long,
    val distributionRows: Long = 0,
    val assetRows: Long = 0,
    val assetSnapshotRows: Long = 0,
    val goalRows: Long = 0,
    val currencyRateRows: Long = 0,
    val checksum: String,
    /** Paired sync devices of this ledger (preview only): restoring replaces their data too. */
    val syncedDevices: Long = 0,
    val recordRows: Long = 0,
)

data class DistributionSubitem(
    val id: Long,
    val itemId: Long,
    val name: String,
    val sortOrder: Long,
    val pct: Double,
    val pctMinor: Long,
    val isActive: Boolean,
    val amountBase: Money,
)

data class DistributionItem(
    val id: Long,
    val name: String,
    val groupName: String,
    val sortOrder: Long,
    val pct: Double,
    val pctMinor: Long,
    val isActive: Boolean,
    val amountBase: Money,
    val subitems: List<DistributionSubitem>,
)

data class DistributionMonthlyResult(
    val month: String,
    val netIncomeBase: Money,
    val isNegative: Boolean,
    val items: List<DistributionItem>,
)

data class DistributionColumn(val key: String, val label: String, val value: String)

data class DistributionFrozenRow(
    val month: String,
    val columns: List<DistributionColumn>,
    val isNegative: Boolean,
    val autoFixed: Boolean,
)

data class DistributionValidationError(val level: String, val message: String)

data class CreateDistributionItemRequest(
    val name: String,
    val groupName: String = "",
    val sortOrder: Long = 0,
    val pct: Double,
)

data class CreateDistributionSubitemRequest(
    val itemId: Long,
    val name: String,
    val sortOrder: Long = 0,
    val pct: Double,
)

data class DebtItem(
    val id: Long,
    val contactName: String,
    val kind: String,
    val totalAmount: Money,
    val remainingAmount: Money,
    val currency: String,
    val interestRate: String,
    val status: String,
    val createdAt: String,
    val closedAt: String? = null,
    /** Paid beyond the debt: two devices each recorded a payment while apart. Null when not. */
    val overpaidAmount: Money? = null,
    val key: String? = null,
)

data class DebtPaymentItem(
    val id: Long,
    val debtId: Long,
    val recordId: Long? = null,
    val operationType: String,
    val principalPaid: Money,
    val isWriteOff: Boolean,
    val paymentDate: String,
    /** The operation of this payment; null for a write-off or a deleted operation. */
    val recordKey: String? = null,
)

data class DebtDraft(
    val kind: String = "debt",
    val contactName: String = "",
    val walletId: Long = 0,
    val amount: String = "",
    val currency: String = "KZT",
    val createdAt: String = "",
    val note: String = "",
)

data class DebtActionDraft(
    val action: String = "payment",
    val debtId: Long = 0,
    val walletId: Long = 0,
    val amount: String = "",
    val paymentDate: String = "",
    val note: String = "",
)

/** Edit form of an existing debt/loan card. A closed card keeps its amount. */
data class DebtEditDraft(
    val debtId: Long,
    val kind: String = "debt",
    val contactName: String = "",
    val amount: String = "",
    val createdAt: String = "",
    val closed: Boolean = false,
)

data class UpdateDebtRequest(
    val debtId: Long,
    val contactName: String,
    val amount: String,
    val createdAt: String,
)

data class CreateDebtRequest(
    val kind: String,
    val contactName: String,
    val walletId: Long,
    val amount: String,
    val currency: String,
    val createdAt: String,
    val note: String,
)

data class RegisterDebtPaymentRequest(
    val debtId: Long,
    val walletId: Long?,
    val amount: String,
    val paymentDate: String,
    val note: String,
)

data class MandatoryTemplateItem(
    val id: Long,
    val walletId: Long,
    val amountOriginal: Money,
    val currency: String,
    val rateAtOperation: String,
    val amountBase: Money,
    val category: String,
    val note: String,
    val period: String,
    val date: String,
    val autoPay: Boolean,
    val key: String? = null,
    /** Lists the payments booked from the template; null when there are none. */
    val paymentsFilter: OperationFilter? = null,
)

/** The category of a mandatory payment that nobody gave another one. */
const val MANDATORY_CATEGORY = "Mandatory"

data class MandatoryTemplateDraft(
    val id: Long? = null,
    val walletId: Long = 0,
    val amountOriginal: String = "",
    val currency: String = "KZT",
    val rateAtOperation: String = "1",
    val amountBase: String = "",
    val category: String = MANDATORY_CATEGORY,
    val note: String = "",
    val period: String = "monthly",
    val date: String = "",
) {
    /** Its amount and its amount in the base currency are two numbers. */
    fun isForeign(baseCurrency: String): Boolean = !currency.trim().equals(baseCurrency.trim(), ignoreCase = true)

    /** Without what the engine fills in for a new template: the rate and the base amount. */
    val typed: MandatoryTemplateDraft get() = if (id == null) copy(rateAtOperation = "", amountBase = "") else this
}

data class MandatoryAddToRecordsDraft(
    val templateId: Long = 0,
    val walletId: Long = 0,
    val date: String = "",
)

/** A new template; the engine resolves its rate and base amount (see [MandatoryTemplateQuote]). */
data class CreateMandatoryTemplateRequest(
    val walletId: Long,
    val amountOriginal: String,
    val currency: String,
    val category: String,
    val note: String,
    val period: String,
    val date: String,
)

/** Amount, currency and auto-pay date (YYYY-MM-DD, empty = rate of today) of a new template. */
data class MandatoryTemplateQuoteRequest(
    val amountOriginal: String,
    val currency: String,
    val date: String,
    /** The rate to use instead of the one of the date: that of an existing template. */
    val rate: String? = null,
)

/** The rate and base amount the engine will store for a new template. */
data class MandatoryTemplateQuote(
    val rateAtOperation: String,
    val amountBase: Money,
)

data class UpdateMandatoryTemplateRequest(
    val walletId: Long,
    /** In the template's currency; null leaves it as it is. */
    val amountOriginal: String?,
    val amountBase: String,
    val period: String,
    val date: String,
)

data class AddMandatoryToRecordsRequest(
    val templateId: Long,
    val date: String,
    val walletId: Long,
)

/** A planned auto-payment that waits for the user's decision; dates are YYYY-MM-DD. */
data class PendingPayment(
    val templateId: Long,
    val plannedDate: String,
    val walletId: Long,
    val amountOriginal: Money,
    val amountBase: Money,
    val category: String,
    val note: String,
    val period: String,
    /** A record that looks like this payment, already in the journal. */
    val similarRecord: SimilarRecord? = null,
)

data class SimilarRecord(
    val id: Long,
    val date: String,
    val category: String,
)

data class PendingPaymentList(
    val payments: List<PendingPayment> = emptyList(),
    /** The day the list was last shown on this device; empty when it never was. */
    val remindedOn: String = "",
)

data class ConfirmPaymentRequest(
    val templateId: Long,
    val plannedDate: String,
    val date: String,
    val walletId: Long,
    val amountOriginal: String,
)

data class SkipPaymentRequest(
    val templateId: Long,
    val plannedDate: String,
)

enum class PaymentState {
    Ready,
    InsufficientFunds,
    WalletUnavailable,
    InvalidDate,
    InvalidAmount,
    NoRate,
    AlreadyDecided,
}

/** What booking one payment would do. */
data class PaymentPreview(
    val state: PaymentState,
    val amountBase: Money,
    /** In the wallet's currency; `null` when there is no rate to compute it. */
    val balanceAfter: Money? = null,
)

data class AuditFinding(
    val check: String,
    val severity: String,
    val message: String,
    val entity: String,
)

data class AuditSummary(
    val errors: Int,
    val warnings: Int,
    val ok: Int,
    val total: Int,
)

data class EngineStatus(
    val ok: Boolean,
    val dbPath: String,
    val message: String,
)

data class CreateBudgetRequest(
    val category: String,
    val scopeType: String,
    val scopeValue: String,
    val startDate: String,
    val endDate: String,
    val limitBase: String,
    val includeMandatory: Boolean,
)

data class BudgetItem(
    val id: Long,
    val category: String,
    val scopeType: String,
    val scopeValue: String,
    val startDate: String,
    val endDate: String,
    val limitBase: Money,
    val includeMandatory: Boolean,
)

data class BudgetResultItem(
    val budget: BudgetItem,
    val spentBase: Money,
    /** Lists the records that make up [spentBase]; see [AnalyticsBreakdownRow.filter]. */
    val spentFilter: OperationFilter? = null,
    val remainingBase: Money,
    val usagePct: Double,
    val timePct: Double,
    val status: String,
    val paceStatus: String,
    val forecastRemainingBase: Money?,
    val forecastDeltaBase: Money?,
    val forecastDaysLeft: Long?,
    val forecastStatusKey: String?,
    val forecastStatusParams: String?,
)

data class ReportFilters(
    val walletId: Long? = null,
    val periodStart: String? = null,
    val periodEnd: String? = null,
    val category: String = "",
    val tag: String = "",
    val tagMode: String = "or",
    val totalsMode: String = "fixed",
    val groupByCategory: Boolean = false,
    val language: String = "en",
    val region: String = "KZ",
)

data class ReportSummary(
    val netWorthFixed: Money,
    val netWorthCurrent: Money,
    val initialBalance: Money,
    val recordsTotalFixed: Money,
    val recordsTotalCurrent: Money,
    val finalBalanceFixed: Money,
    val finalBalanceCurrent: Money,
    val fxDifference: Money,
    val recordsCount: Long,
    val balanceLabel: String,
    val activeTag: String,
    val transfersCount: Long = 0,
    val transferNetFixed: Money,
    val transferNetCurrent: Money,
)

data class ReportOperationRow(
    val date: String,
    val typeLabel: String,
    val kind: String,
    val category: String,
    val tagsText: String,
    val amountBase: Money,
    val amountCurrent: Money,
    val note: String,
    /** No rate: [amountCurrent] is zero and is not an amount. */
    val incomplete: Boolean = false,
)

data class ReportTransferRow(
    val transferId: Long,
    val date: String,
    val fromWalletId: Long,
    val fromWalletName: String,
    val toWalletId: Long,
    val toWalletName: String,
    val sourceAmount: Money,
    val sourceCurrency: String,
    val targetAmount: Money,
    val targetCurrency: String,
    val historicalRate: String,
    val sourceAmountBase: Money,
    val targetAmountBase: Money,
    val sourceAmountCurrent: Money,
    val targetAmountCurrent: Money,
    val commissionAmount: Money,
    val commissionCurrency: String,
    val commissionAmountBase: Money,
    val commissionAmountCurrent: Money,
    val tagsText: String,
    val note: String,
    val integrityStatus: String,
    val integrityMessage: String,
    val sourceIncomplete: Boolean = false,
)

/** Here and below "incomplete" means that an amount without a rate is missing from the current figure. */
data class ReportMonthlyRow(
    val month: String,
    val income: Money,
    val expenses: Money,
    val incomeCurrent: Money,
    val expensesCurrent: Money,
    val incomeIncomplete: Boolean = false,
    val expensesIncomplete: Boolean = false,
)
data class ReportCategoryRow(
    val category: String,
    val operationsCount: Long,
    val totalBase: Money,
    val totalCurrent: Money,
    val incomplete: Boolean = false,
)
data class ReportTagRow(
    val tag: String,
    val operationsCount: Long,
    val totalBase: Money,
    val totalCurrent: Money,
    val incomplete: Boolean = false,
)
data class ReportDebtRow(
    val contactName: String,
    val kind: String,
    val status: String,
    val createdAt: String,
    val closedAt: String?,
    val currency: String,
    val totalAmount: Money,
    val remainingAmount: Money,
    val settledAmount: Money,
    val progressPercent: Double,
)

data class ReportResult(
    val title: String,
    val baseCurrency: String,
    val displayCurrency: String,
    val filters: ReportFilters,
    val summary: ReportSummary,
    val operations: List<ReportOperationRow>,
    val monthly: List<ReportMonthlyRow>,
    val categories: List<ReportCategoryRow>,
    val tags: List<ReportTagRow>,
    val debts: List<ReportDebtRow>,
    val transfers: List<ReportTransferRow> = emptyList(),
    /** Currencies without a rate whose amounts the report leaves out. */
    val missingRates: List<String> = emptyList(),
)

data class ReportExportResult(val exportedRows: Long, val path: String)

/**
 * Colors of the PDF statement as `#RRGGBB`, taken from the light palette of the active theme:
 * paper stays white even when the app shows a dark palette.
 */
data class ReportPdfPalette(
    val primary: String,
    val onPrimary: String,
    val primaryContainer: String,
    val onPrimaryContainer: String,
    val surface: String,
    val surfaceVariant: String,
    val onSurface: String,
    val onSurfaceVariant: String,
    val outline: String,
    val outlineVariant: String,
    val income: String,
    val expense: String,
)

data class AnalyticsFilters(
    val periodStart: String,
    val periodEnd: String,
    val walletId: Long? = null,
    val category: String = "",
    val tag: String = "",
    val tagMode: String = "or",
    val totalsMode: String = "fixed",
    val groupByCategory: Boolean = false,
    val breakdownMode: String = "category",
    val piePeriod: String = "all_time",
    val dailyMonth: String = "",
    val monthlyYear: String = "",
)

data class AnalyticsSummary(
    val netWorthBase: Money,
    val savingsRate: Double,
    val burnRate: Money,
    val averageMonthlyIncome: Money,
    val averageMonthlyExpenses: Money,
    val yearIncome: Money,
    val yearExpense: Money,
)

data class AnalyticsCapitalPoint(val month: String, val balanceBase: Money)

data class AnalyticsBreakdownRow(
    val label: String,
    val amountBase: Money,
    val recordCount: Long,
    val color: String,
    val isOther: Boolean,
    val details: List<AnalyticsBreakdownDetail> = emptyList(),
    /**
     * Lists exactly the records this figure adds up, with dates as the engine writes them. Null
     * when there is no such list. The same goes for every filter that comes with a figure.
     */
    val filter: OperationFilter? = null,
    /** An amount without a rate is missing from [amountBase]. */
    val incomplete: Boolean = false,
)

data class AnalyticsBreakdownDetail(
    val label: String,
    val amountBase: Money,
    val recordCount: Long,
    val filter: OperationFilter? = null,
)

data class AnalyticsMonthlyRow(
    val month: String,
    val incomeBase: Money,
    val expensesBase: Money,
    val cashflowBase: Money,
    val savingsRate: Double,
    val incomeFilter: OperationFilter? = null,
    val expensesFilter: OperationFilter? = null,
    val cashflowFilter: OperationFilter? = null,
)

data class AnalyticsDailyRow(
    val day: String,
    val incomeBase: Money,
    val expensesBase: Money,
    val incomeFilter: OperationFilter? = null,
    val expensesFilter: OperationFilter? = null,
)

data class AnalyticsSnapshot(
    val summary: AnalyticsSummary,
    val capital: List<AnalyticsCapitalPoint>,
    val categories: List<AnalyticsBreakdownRow>,
    val groupedCategories: List<AnalyticsBreakdownRow> = emptyList(),
    val tags: List<AnalyticsBreakdownRow>,
    val infographicCategories: List<AnalyticsBreakdownRow> = emptyList(),
    val monthly: List<AnalyticsMonthlyRow>,
    val daily: List<AnalyticsDailyRow>,
    val infographicMonthly: List<AnalyticsMonthlyRow>,
    val infographicDaily: List<AnalyticsDailyRow> = emptyList(),
    val suggestedCategories: List<String> = emptyList(),
    val suggestedTags: List<String> = emptyList(),
    val infographicMonths: List<String> = emptyList(),
    val infographicYears: List<String> = emptyList(),
    /** Currencies without a rate whose amounts the figures of the records leave out. */
    val missingRates: List<String> = emptyList(),
    /** The same for [capital] and the net worth, which count every wallet whatever the filters are. */
    val capitalMissingRates: List<String> = emptyList(),
)

data class DashboardAsset(
    val id: Long,
    val name: String,
    val category: String,
    val currency: String,
    val isActive: Boolean,
    val createdAt: String,
    val note: String,
    val currentValue: Money,
    val currentSnapshotDate: String?,
)

data class DashboardAssetSnapshotUpdate(val assetId: Long, val value: String, val note: String)

data class DashboardAssetBreakdown(val label: String, val amountBase: Money, val assetCount: Long, val color: String)
data class DashboardCapitalPoint(val month: String, val balanceBase: Money)
data class DashboardGoal(
    val id: Long,
    val title: String,
    val targetAmount: Money,
    val currency: String,
    val targetDate: String?,
    val isCompleted: Boolean,
    val createdAt: String,
    val note: String,
    val currentAmount: Money,
    /** The assets counted in [currentAmount]. */
    val assetIds: List<Long> = emptyList(),
    /** What was chosen for the goal; null counts all the money in its currency. */
    val money: GoalMoney? = null,
)

/** The wallets and assets chosen for a goal. Both are empty when everything chosen was deleted. */
data class GoalMoney(val walletIds: List<Long>, val assetIds: List<Long>)

/** What a person writes about a goal. Nothing in [money] counts all the money in the goal's currency. */
data class GoalRequest(
    val title: String,
    val targetAmount: String,
    val currency: String,
    val targetDate: String?,
    val note: String = "",
    /** As in [DashboardGoal]: null counts all the money in its currency. */
    val money: GoalMoney? = null,
)

/** [amount] is without the [missingRates]: currencies this device has no rate for. */
data class GoalAmount(val amount: Money, val missingRates: List<String> = emptyList())

/**
 * What the Operations screen reads from the engine, in one call. A null part could not
 * be read; the screen then keeps what it showed before.
 */
data class OperationsSnapshot(
    val baseCurrency: String,
    val records: List<OperationRecord>,
    val totals: OperationTotals? = null,
    val filterCategories: OperationFilterCategories? = null,
    /** What the template of the filter is called; null without one or when it is deleted. */
    val filterTemplateName: String? = null,
    val wallets: List<WalletOption>,
    /** Deactivated wallets: not to choose from, but their operations still name them. */
    val inactiveWallets: List<WalletOption> = emptyList(),
    /** Sparkline series; empty unless [wallets] carry balances at the current rate. */
    val walletSeries: List<WalletBalanceSeries> = emptyList(),
    val suggestions: OperationSuggestions? = null,
    val tagColors: List<TagColor>? = null,
    val tagPalette: List<String>? = null,
)

/** What the Settings screen reads, in one call. Credential statuses come from secure storage. */
data class SettingsSnapshot(
    val baseCurrency: String,
    val wallets: List<WalletSettingsItem>,
    val walletColorPalette: List<String> = emptyList(),
    val walletIconCatalog: List<String> = emptyList(),
    val supportedCurrencies: List<String> = emptyList(),
    val currencyRates: List<CurrencyRate> = emptyList(),
    val currencyRefreshStatus: CurrencyRefreshStatus? = null,
    val currencyProviderStatuses: List<CurrencyProviderStatus> = emptyList(),
    val currencyProviderDefinitions: List<CurrencyProviderDefinition> = emptyList(),
    val currencyProviderSettings: List<CurrencyProviderSetting> = emptyList(),
    /** By provider id; always holds "exchange_rate". */
    val credentialStatuses: Map<String, String> = mapOf(EXCHANGE_RATE_PROVIDER_ID to "Missing"),
)

const val EXCHANGE_RATE_PROVIDER_ID = "exchange_rate"

data class DashboardSnapshot(
    val baseCurrency: String,
    val netWorth: Money,
    val totalAssets: Money,
    val activeAssetCount: Long,
    val totalAssetCount: Long,
    val completedGoalCount: Long,
    val totalGoalCount: Long,
    val capital: List<DashboardCapitalPoint>,
    val assetBreakdown: List<DashboardAssetBreakdown>,
    val assets: List<DashboardAsset>,
    val goals: List<DashboardGoal>,
    /** Active wallets at the current rates, to choose the money of a goal from. */
    val wallets: List<WalletOption> = emptyList(),
    /** Currencies in use without a rate on this device; the totals are without them. */
    val missingRates: List<String> = emptyList(),
)

/** Local-network sync (P2P). The group key belongs in secure storage, never in settings. */
data class SyncStartRequest(
    val deviceName: String,
    val groupKey: String?,
    val discovery: Boolean = true,
    val port: Long = 0,
    /** Exchange on its own after edits and when a peer has news; off = only the "Exchange" buttons. */
    val autoSync: Boolean = true,
    /** This installation's id, kept in user settings: a ledger file copied from another computer syncs as a new device. */
    val installId: String? = null,
)
data class SyncStatus(
    val running: Boolean,
    val deviceId: String,
    val deviceName: String,
    val port: Long,
    val paired: Boolean,
    val pairingOpen: Boolean,
    val pairingExpiresInSeconds: Long,
    val discoveryActive: Boolean,
    val lastError: SyncErrorCode?,
    /** Changes received from peers since the service started, background pulls included. */
    /** Short TLS fingerprint of this device (`7F3A-91C2`), to compare by eye when pairing. */
    val fingerprint: String = "",
    val autoSync: Boolean = true,
    /** An exchange with a peer is running right now. */
    val syncing: Boolean = false,
    /** Changes the other device still has for this one in that exchange; 0 = unknown. */
    val syncingLeft: Long = 0,
    /** Unix time (s) of the last successful exchange; 0 = none yet. */
    val lastSyncSeconds: Long = 0,
    /** Received changes not applied yet: they wait for data they refer to, or for a clock to catch up. */
    val pendingChanges: Long = 0,
    /** Of [pendingChanges], those held back because the sending device's clock is more than a day ahead. */
    val pendingClockAhead: Long = 0,
    /** The number of the ledger; empty for one from before profiles. */
    val ledger: String = "",
    val baseCurrency: String? = null,
)
/** [fingerprint] is this device's short TLS fingerprint (`7F3A-91C2`), shown next to the code. */
data class SyncPairing(val code: String, val expiresInSeconds: Long, val groupKey: String, val fingerprint: String = "")

/** [peerFingerprint] must match the one the other device shows. */
data class SyncJoinResult(
    val groupKey: String,
    val peerDeviceId: String,
    val peerName: String,
    val received: Long,
    val peerFingerprint: String = "",
    /** Where this ledger's entries were saved before the group's data replaced them. */
    val backupPath: String? = null,
    /** Paired, but the first exchange broke off: a later one brings the entries. */
    val unfinished: Boolean = false,
)

/** A whole ledger is on its way to this device or from it. [percent] counts changes; null while their number is unknown. */
data class SyncLoading(val percent: Int?)

data class SyncNearbyDevice(
    val deviceId: String,
    val name: String,
    val address: String,
    val sameGroup: Boolean,
    val pairingOpen: Boolean,
    /** It pairs with one tap; an older build only by code. */
    val asks: Boolean = false,
)

/** Which way the ledger goes when devices pair with one tap, seen from the device that asks. */
enum class SyncAskWant { TAKE, GIVE, MERGE }

/** What a person has to know before asking a device. */
data class SyncAskLook(
    val deviceId: String,
    val name: String,
    /** Null when both devices have entries: the person says. */
    val want: SyncAskWant?,
    /** False when the base currencies differ. */
    val canMerge: Boolean,
    /** Both are in one group already, and one of them only missed its new key. */
    val keyOnly: Boolean = false,
    /** Devices this one leaves by taking the other's ledger or merging. */
    val leaves: List<String> = emptyList(),
)

/** [number] is on both screens, to compare by eye. */
data class SyncAskStarted(val number: String, val expiresInSeconds: Long)

sealed interface SyncAskProgress {
    data class Waiting(val secondsLeft: Long) : SyncAskProgress
    data object Allowed : SyncAskProgress
    data object Declined : SyncAskProgress
    data object Expired : SyncAskProgress
}

/** The question another device put on this screen. */
data class SyncAsked(
    val id: String,
    val name: String,
    val number: String,
    val want: SyncAskWant,
    val expiresInSeconds: Long,
    /** The entries here make way for the other's, after a backup. */
    val replaces: Boolean = false,
    val keyOnly: Boolean = false,
    /** Devices this one leaves by allowing it. */
    val leaves: List<String> = emptyList(),
)

/** Changes of one table (`records`, `wallets`, ...) in an exchange. */
data class SyncTableCount(val tableName: String, val count: Long)

/** How this device reaches a paired one. */
enum class SyncReach {
    /** Heard on the network or answered recently. */
    Direct,
    /** Cannot be reached from here, but connects here by itself (a guest behind NAT). */
    Inbound,
    Offline;

    companion object {
        fun parse(value: String): SyncReach = when (value) {
            "direct" -> Direct
            "inbound" -> Inbound
            else -> Offline
        }
    }
}

data class SyncPeer(
    val deviceId: String,
    val name: String,
    val address: String,
    val lastSyncAt: String?,
    val online: Boolean,
    val reach: SyncReach = if (online) SyncReach.Direct else SyncReach.Offline,
    /** Changes of this ledger the device does not have yet; null while unknown. */
    val pending: Long? = null,
    val lastExchangeAt: String? = null,
    val lastReceived: Long = 0,
    val lastSent: Long = 0,
    val lastReceivedByTable: List<SyncTableCount> = emptyList(),
    val lastSentByTable: List<SyncTableCount> = emptyList(),
)

data class SyncPeerResult(
    val deviceId: String,
    val name: String,
    val received: Long,
    val error: SyncErrorCode?,
    val sent: Long = 0,
    val receivedByTable: List<SyncTableCount> = emptyList(),
    val sentByTable: List<SyncTableCount> = emptyList(),
    /** Not reachable from here, but it connects by itself: changes go then. */
    val waitsForPeer: Boolean = false,
)

/** An edit of this device that a later version from another device replaced. */
data class SyncConflict(
    val tableName: String,
    val uuid: String,
    val lostHlc: String,
    val wonHlc: String,
    val recordedAt: String,
    val id: Long = 0,
    val wonBy: String = "",
    val wonByName: String = "",
    val lostLabel: String = "",
    /** Null when the entry was deleted. */
    val wonLabel: String? = null,
)

/** Cloud sync through the relay. The device token belongs in secure storage, never in settings. */
data class CloudSignIn(val accountId: String, val email: String, val deviceId: String, val deviceToken: String)

data class CloudDevice(
    val id: String,
    val name: String,
    val createdAtSeconds: Long,
    val lastSeenSeconds: Long,
    /** This device. */
    val current: Boolean,
)

data class CloudAccount(
    val accountId: String,
    val email: String,
    val devices: List<CloudDevice>,
    val maxDevices: Long,
    val usedBytes: Long,
    val quotaBytes: Long,
    val hasKeyBackup: Boolean = false,
)

/** The account's recovery copy of the group key, as this device sees it. */
enum class RecoveryKeyState {
    NONE,
    SAVED,
    /** The copy holds an older group key: it would not restore the group. */
    STALE;

    companion object {
        fun fromEngine(value: String): RecoveryKeyState = when (value) {
            "saved" -> SAVED
            "stale" -> STALE
            else -> NONE
        }
    }
}

data class CloudStatus(
    val running: Boolean,
    val server: String,
    val email: String,
    /** The last request reached the server. */
    val online: Boolean,
    /** The server no longer knows this device (revoked from another one): sign in again. */
    val signedOut: Boolean,
    /** Another device erased this ledger from the cloud: the cloud goes off for it. */
    val erased: Boolean = false,
    /** This device has no group key yet: pair it with another device of the account. */
    val needsPairing: Boolean,
    val syncing: Boolean = false,
    /** Unix time (s) of the last successful exchange; 0 = none yet. */
    val lastSyncSeconds: Long = 0,
    val sent: Long = 0,
    val received: Long = 0,
    val pairingOpen: Boolean = false,
    val pairingExpiresInSeconds: Long = 0,
    val lastError: SyncErrorCode? = null,
)

/** How this device talks to the account it is signed in to. */
class CloudAccess(val server: String, val token: String)

/** A ledger as its recovery copy on the server keeps it. Not a data class: it holds a key. */
class SavedLedger(
    /** The number of the ledger; empty for one from before profiles. */
    val ledger: String,
    val groupKey: String,
    val baseCurrency: String?,
    /** The name of its profile; empty when the person gave none. */
    val name: String,
)

/** What this device knows of the group of a profile. Not a data class: it holds a key. */
class ProfileGroup(
    val profileId: String,
    val name: String,
    /** Null until the ledger was open with sync on. */
    val ledger: String?,
    val baseCurrency: String?,
    /** Null when it is in no group. */
    val groupKey: String?,
    /** It syncs through the cloud account. */
    val inCloud: Boolean,
) {
    fun saved(): SavedLedger? =
        if (ledger != null && groupKey != null) SavedLedger(ledger, groupKey, baseCurrency, name) else null
}

data class CloudPairing(val code: String, val expiresInSeconds: Long)
