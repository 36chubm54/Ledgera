//! What crosses to Kotlin: requests, rows and snapshots.

use super::*;

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct RecordFilterDto {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub wallet_id: Option<i64>,
    /// `expense` covers mandatory payments too.
    pub record_type: Option<String>,
    pub category: Option<String>,
    pub tag: Option<String>,
    pub tag_any_case: bool,
    pub without_transfers: bool,
    pub without_transfer_category: bool,
    pub without_mandatory: bool,
    /// Only payments booked from the mandatory template this decision belongs to.
    pub template_decision_id: Option<i64>,
}

/// What the listed records add up to; see `ledgera_engine_storage::RecordTotals`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordTotalsDto {
    pub count: i64,
    pub income_base: MoneyDto,
    pub expense_base: MoneyDto,
    /// Income less expenses.
    pub net_base: MoneyDto,
}

/// The categories the journal can be filtered by, by the type of their records.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordFilterCategoriesDto {
    pub income: Vec<String>,
    pub expense: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateRecordRequest {
    pub record_type: String,
    pub date: String,
    pub wallet_id: i64,
    pub amount_original: String,
    pub currency: String,
    pub rate_at_operation: String,
    pub amount_base: String,
    pub category: String,
    pub note: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UpdateRecordRequest {
    pub record_type: String,
    pub date: String,
    pub wallet_id: i64,
    pub amount_original: String,
    pub currency: String,
    pub rate_at_operation: String,
    pub amount_base: String,
    pub category: String,
    pub note: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TagColorAssignment {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TagColorDto {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateTransferRequest {
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount: String,
    pub currency: String,
    pub note: String,
    pub commission_amount: String,
    pub commission_currency: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateTransferResult {
    pub transfer_id: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UpdateTransferRequest {
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount: String,
    pub currency: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UpdateTransferResult {
    pub transfer_id: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateWalletRequest {
    pub name: String,
    pub currency: String,
    pub initial_balance: String,
    pub allow_negative: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateWalletProfileRequest {
    pub name: String,
    pub currency: String,
    pub initial_balance: String,
    pub allow_negative: bool,
    pub color: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WalletProfileRequest {
    pub wallet_id: i64,
    pub name: String,
    pub color: String,
    pub icon: String,
    pub allow_negative: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateDebtRequest {
    pub kind: String,
    pub contact_name: String,
    pub wallet_id: i64,
    pub amount: String,
    pub currency: String,
    pub created_at: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UpdateDebtRequest {
    pub debt_id: i64,
    pub contact_name: String,
    pub amount: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RegisterDebtPaymentRequest {
    pub debt_id: i64,
    pub wallet_id: Option<i64>,
    pub amount: String,
    pub payment_date: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateMandatoryTemplateRequest {
    pub wallet_id: i64,
    pub amount_original: String,
    pub currency: String,
    pub category: String,
    pub note: String,
    pub period: String,
    pub date: String,
}

/// A new template's amount, currency and date (empty = no auto-pay date, rate of today).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryTemplateQuoteRequest {
    pub amount_original: String,
    pub currency: String,
    pub date: String,
    /// The rate to use instead of the one of the date: that of an existing template.
    pub rate: Option<String>,
}

/// The rate and base amount the engine will store for a new template.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryTemplateQuoteDto {
    pub rate_at_operation: String,
    pub amount_base: MoneyDto,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UpdateMandatoryTemplateRequest {
    pub wallet_id: i64,
    /// In the template's currency; `None` leaves it as it is.
    pub amount_original: Option<String>,
    pub amount_base: String,
    pub period: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AddMandatoryToRecordsRequest {
    pub template_id: i64,
    pub date: String,
    pub wallet_id: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateBudgetRequest {
    pub category: String,
    pub scope_type: String,
    pub scope_value: String,
    pub start_date: String,
    pub end_date: String,
    pub limit_base: String,
    pub include_mandatory: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BudgetDto {
    pub id: i64,
    pub category: String,
    pub scope_type: String,
    pub scope_value: String,
    pub start_date: String,
    pub end_date: String,
    pub limit_base: MoneyDto,
    pub include_mandatory: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BudgetResultDto {
    pub budget: BudgetDto,
    pub spent_base: MoneyDto,
    /// Lists the records that make up `spent_base`.
    pub spent_filter: Option<RecordFilterDto>,
    pub remaining_base: MoneyDto,
    pub usage_pct: f64,
    pub time_pct: f64,
    pub status: String,
    pub pace_status: String,
    pub forecast_remaining_base: Option<MoneyDto>,
    pub forecast_delta_base: Option<MoneyDto>,
    pub forecast_days_left: Option<i64>,
    pub forecast_status_key: Option<String>,
    pub forecast_status_params: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FullBackupResultDto {
    pub path: String,
    pub imported_rows: i64,
    pub record_rows: i64,
    pub budget_rows: i64,
    pub distribution_rows: i64,
    pub asset_rows: i64,
    pub asset_snapshot_rows: i64,
    pub goal_rows: i64,
    pub currency_rate_rows: i64,
    pub checksum: String,
    /// Devices this ledger syncs with, at least (preview only): a restore
    /// replaces their data too.
    pub synced_devices: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DistributionItemDto {
    pub id: i64,
    pub name: String,
    pub group_name: String,
    pub sort_order: i64,
    pub pct: f64,
    pub pct_minor: i64,
    pub is_active: bool,
    pub amount_base: MoneyDto,
    pub subitems: Vec<DistributionSubitemDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DistributionSubitemDto {
    pub id: i64,
    pub item_id: i64,
    pub name: String,
    pub sort_order: i64,
    pub pct: f64,
    pub pct_minor: i64,
    pub is_active: bool,
    pub amount_base: MoneyDto,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DistributionMonthlyDto {
    pub month: String,
    pub net_income_base: MoneyDto,
    pub is_negative: bool,
    pub items: Vec<DistributionItemDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DistributionColumnDto {
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DistributionFrozenRowDto {
    pub month: String,
    pub columns: Vec<DistributionColumnDto>,
    pub is_negative: bool,
    pub auto_fixed: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DistributionValidationDto {
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateDistributionItemRequest {
    pub name: String,
    pub group_name: String,
    pub sort_order: i64,
    pub pct: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CreateDistributionSubitemRequest {
    pub item_id: i64,
    pub name: String,
    pub sort_order: i64,
    pub pct: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WalletDeleteResultDto {
    pub wallet_id: i64,
    pub action: String,
}

/// A wallet that may not go below zero but would, with the balance it would have.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WalletOverdraftDto {
    pub wallet_name: String,
    pub balance_after: MoneyDto,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OperationDeleteResultDto {
    pub deleted_records: i64,
    pub deleted_transfers: i64,
    pub deleted_debt_linked_records: i64,
    pub skipped_records: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OperationImportResultDto {
    pub imported: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
    pub dry_run: bool,
    pub blocking_errors: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OperationExportResultDto {
    pub exported_rows: i64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OperationSuggestionsDto {
    pub tags: Vec<String>,
    pub income_categories: Vec<String>,
    pub expense_categories: Vec<String>,
    pub notes: Vec<String>,
    pub income_notes: Vec<String>,
    pub expense_notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryImportResultDto {
    pub imported: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
    pub dry_run: bool,
    pub blocking_errors: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryExportResultDto {
    pub exported_rows: i64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AuditFindingDto {
    pub check: String,
    pub severity: String,
    pub message: String,
    pub entity: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordDto {
    pub id: i64,
    pub record_type: String,
    pub date: String,
    pub wallet_id: i64,
    pub transfer_id: Option<i64>,
    pub related_debt_id: Option<i64>,
    pub amount_original: MoneyDto,
    pub currency: String,
    pub rate_at_operation: String,
    pub amount_base: MoneyDto,
    pub category: String,
    pub note: String,
    pub tags: Vec<String>,
    /// What links name the record by (`ledgera_engine_storage::RecordLinks`). Only the lists fill
    /// in the keys.
    pub key: Option<String>,
    /// The debt or loan the record belongs to.
    pub debt_key: Option<String>,
    /// The template a mandatory payment was booked from, when that is recorded.
    pub template_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WalletDto {
    pub id: i64,
    pub name: String,
    pub currency: String,
    pub initial_balance: MoneyDto,
    pub system: bool,
    pub allow_negative: bool,
    pub is_active: bool,
    pub color: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WalletBalanceDto {
    pub wallet_id: i64,
    pub name: String,
    pub currency: String,
    pub balance: MoneyDto,
    /// Currencies this wallet needs and this device has no rate for; `balance` must not be
    /// shown then. Always empty for a balance that needs no current rate.
    pub missing_rates: Vec<String>,
    /// The same balance in the wallet's own currency, when that is not `currency` and is known.
    pub own_balance: Option<MoneyDto>,
    pub color: String,
    pub icon: String,
}

/// Daily balance series of one wallet for the sparkline; `balances` is empty when the
/// series is unavailable (a current rate is missing).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WalletBalanceSeriesDto {
    pub wallet_id: i64,
    pub currency: String,
    pub start_date: String,
    pub end_date: String,
    pub balances: Vec<f64>,
    /// `None` when the series is empty.
    pub change: Option<MoneyDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TransferDto {
    pub id: i64,
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount_original: MoneyDto,
    pub currency: String,
    pub rate_at_operation: String,
    pub amount_base: MoneyDto,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DebtDto {
    pub id: i64,
    pub contact_name: String,
    pub kind: String,
    pub total_amount: MoneyDto,
    pub remaining_amount: MoneyDto,
    pub currency: String,
    pub interest_rate: String,
    pub status: String,
    pub created_at: String,
    pub closed_at: Option<String>,
    /// Paid beyond the debt (payments made on two devices while apart); `None` when not.
    pub overpaid_amount: Option<MoneyDto>,
    pub key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DebtPaymentDto {
    pub id: i64,
    pub debt_id: i64,
    pub record_id: Option<i64>,
    pub operation_type: String,
    pub principal_paid: MoneyDto,
    pub is_write_off: bool,
    pub payment_date: String,
    /// The operation of this payment; `None` for a write-off or a deleted operation.
    pub record_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryTemplateDto {
    pub id: i64,
    pub wallet_id: i64,
    pub amount_original: MoneyDto,
    pub currency: String,
    pub rate_at_operation: String,
    pub amount_base: MoneyDto,
    pub category: String,
    pub note: String,
    pub period: String,
    pub date: String,
    pub auto_pay: bool,
    pub key: Option<String>,
    /// Lists the payments booked from the template; `None` when there are none.
    pub payments_filter: Option<RecordFilterDto>,
}

/// A planned auto-payment that waits for the user's decision.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryPendingDto {
    pub template_id: i64,
    pub planned_date: String,
    pub wallet_id: i64,
    pub amount_original: MoneyDto,
    pub amount_base: MoneyDto,
    pub category: String,
    pub note: String,
    pub period: String,
    /// A record that looks like this payment, already in the journal.
    pub similar_record: Option<SimilarRecordDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SimilarRecordDto {
    pub id: i64,
    pub date: String,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryPendingListDto {
    pub payments: Vec<MandatoryPendingDto>,
    /// The day the list was last shown by itself on this device; may be empty.
    pub reminded_on: String,
}

/// A planned payment as the user wants it booked; the amount is in the
/// template's currency.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConfirmMandatoryPaymentRequest {
    pub template_id: i64,
    pub planned_date: String,
    pub date: String,
    pub wallet_id: i64,
    pub amount_original: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SkipMandatoryPaymentRequest {
    pub template_id: i64,
    pub planned_date: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum KeyedRowDto {
    Record,
    Debt,
    MandatoryTemplate,
    Budget,
}

impl From<KeyedRowDto> for KeyedRow {
    fn from(row: KeyedRowDto) -> Self {
        match row {
            KeyedRowDto::Record => Self::Record,
            KeyedRowDto::Debt => Self::Debt,
            KeyedRowDto::MandatoryTemplate => Self::MandatoryTemplate,
            KeyedRowDto::Budget => Self::Budget,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MandatoryConfirmStateDto {
    Ready,
    InsufficientFunds,
    WalletUnavailable,
    InvalidDate,
    InvalidAmount,
    NoRate,
    AlreadyDecided,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryConfirmRowDto {
    pub template_id: i64,
    pub planned_date: String,
    pub state: MandatoryConfirmStateDto,
    pub amount_base: MoneyDto,
    /// The wallet's balance with this payment and the ones before it booked.
    pub balance_after: Option<MoneyDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MandatoryConfirmResultDto {
    pub payments: Vec<MandatoryConfirmRowDto>,
    pub created_records: Vec<RecordDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineStatusDto {
    pub ok: bool,
    pub db_path: String,
    pub message: String,
}

/// An amount of money: minor units (cents) of `currency`. Read DTOs carry money this
/// way, so the UI never does arithmetic on floating-point amounts.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MoneyDto {
    pub minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportFiltersDto {
    pub wallet_id: Option<i64>,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub category: String,
    pub tag: String,
    pub tag_mode: String,
    pub totals_mode: String,
    pub group_by_category: bool,
    pub language: String,
    pub region: String,
}

/// PDF statement colors (`#RRGGBB`), the light palette of the app's active theme.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportPdfThemeDto {
    pub primary: String,
    pub on_primary: String,
    pub primary_container: String,
    pub on_primary_container: String,
    pub surface: String,
    pub surface_variant: String,
    pub on_surface: String,
    pub on_surface_variant: String,
    pub outline: String,
    pub outline_variant: String,
    pub income: String,
    pub expense: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportSummaryDto {
    pub net_worth_fixed: MoneyDto,
    pub net_worth_current: MoneyDto,
    pub initial_balance: MoneyDto,
    pub records_total_fixed: MoneyDto,
    pub records_total_current: MoneyDto,
    pub final_balance_fixed: MoneyDto,
    pub final_balance_current: MoneyDto,
    pub fx_difference: MoneyDto,
    pub records_count: i64,
    pub transfers_count: i64,
    pub transfer_net_fixed: MoneyDto,
    pub transfer_net_current: MoneyDto,
    pub balance_label: String,
    pub active_tag: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportOperationRowDto {
    pub date: String,
    pub type_label: String,
    pub kind: String,
    pub category: String,
    pub tags_text: String,
    pub amount_base: MoneyDto,
    pub amount_current: MoneyDto,
    pub note: String,
    /// No rate: `amount_current` is zero and must not be shown as an amount.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportTransferRowDto {
    pub transfer_id: i64,
    pub date: String,
    pub from_wallet_id: i64,
    pub from_wallet_name: String,
    pub to_wallet_id: i64,
    pub to_wallet_name: String,
    pub source_amount: MoneyDto,
    pub source_currency: String,
    pub target_amount: MoneyDto,
    pub target_currency: String,
    pub historical_rate: String,
    pub source_amount_base: MoneyDto,
    pub target_amount_base: MoneyDto,
    pub source_amount_current: MoneyDto,
    pub target_amount_current: MoneyDto,
    pub commission_amount: MoneyDto,
    pub commission_currency: String,
    pub commission_amount_base: MoneyDto,
    pub commission_amount_current: MoneyDto,
    pub tags_text: String,
    pub note: String,
    pub integrity_status: String,
    pub integrity_message: String,
    pub source_incomplete: bool,
    pub target_incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportMonthlyRowDto {
    pub month: String,
    pub income: MoneyDto,
    pub expenses: MoneyDto,
    pub income_current: MoneyDto,
    pub expenses_current: MoneyDto,
    pub income_incomplete: bool,
    pub expenses_incomplete: bool,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportCategoryRowDto {
    pub category: String,
    pub operations_count: i64,
    pub total_base: MoneyDto,
    pub total_current: MoneyDto,
    /// An amount without a rate is missing from `total_current`.
    pub incomplete: bool,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportTagRowDto {
    pub tag: String,
    pub operations_count: i64,
    pub total_base: MoneyDto,
    pub total_current: MoneyDto,
    /// An amount without a rate is missing from `total_current`.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportDebtRowDto {
    pub contact_name: String,
    pub kind: String,
    pub status: String,
    pub created_at: String,
    pub closed_at: Option<String>,
    pub currency: String,
    pub total_amount: MoneyDto,
    pub remaining_amount: MoneyDto,
    pub settled_amount: MoneyDto,
    pub progress_percent: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportResultDto {
    pub title: String,
    pub base_currency: String,
    pub display_currency: String,
    pub filters: ReportFiltersDto,
    pub summary: ReportSummaryDto,
    pub operations: Vec<ReportOperationRowDto>,
    pub transfers: Vec<ReportTransferRowDto>,
    pub monthly: Vec<ReportMonthlyRowDto>,
    pub categories: Vec<ReportCategoryRowDto>,
    pub tags: Vec<ReportTagRowDto>,
    pub debts: Vec<ReportDebtRowDto>,
    /// Currencies without a rate whose amounts the report leaves out.
    pub missing_rates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReportExportResultDto {
    pub exported_rows: i64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsFiltersDto {
    pub period_start: String,
    pub period_end: String,
    pub wallet_id: Option<i64>,
    pub category: String,
    pub tag: String,
    pub tag_mode: String,
    pub totals_mode: String,
    pub group_by_category: bool,
    pub breakdown_mode: String,
    pub pie_period: String,
    pub daily_month: String,
    pub monthly_year: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsSummaryDto {
    pub net_worth_base: MoneyDto,
    pub savings_rate: f64,
    pub burn_rate: MoneyDto,
    pub average_monthly_income: MoneyDto,
    pub average_monthly_expenses: MoneyDto,
    pub year_income: MoneyDto,
    pub year_expense: MoneyDto,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsCapitalPointDto {
    pub month: String,
    pub balance_base: MoneyDto,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsBreakdownRowDto {
    pub label: String,
    pub amount_base: MoneyDto,
    pub record_count: i64,
    /// Lists exactly the records of this figure; none when no filter can.
    pub filter: Option<RecordFilterDto>,
    pub color: String,
    pub is_other: bool,
    pub details: Vec<AnalyticsBreakdownDetailDto>,
    /// An amount without a rate is missing from `amount_base`.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsBreakdownDetailDto {
    pub label: String,
    pub amount_base: MoneyDto,
    pub record_count: i64,
    pub filter: Option<RecordFilterDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsMonthlyRowDto {
    pub month: String,
    pub income_base: MoneyDto,
    pub expenses_base: MoneyDto,
    pub cashflow_base: MoneyDto,
    pub savings_rate: f64,
    pub income_filter: Option<RecordFilterDto>,
    pub expenses_filter: Option<RecordFilterDto>,
    pub cashflow_filter: Option<RecordFilterDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsDailyRowDto {
    pub day: String,
    pub income_base: MoneyDto,
    pub expenses_base: MoneyDto,
    pub income_filter: Option<RecordFilterDto>,
    pub expenses_filter: Option<RecordFilterDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalyticsSnapshotDto {
    /// Currencies without a rate: of the figures of the records, and of `capital` with the net
    /// worth, which count every wallet and record whatever the filters are.
    pub missing_rates: Vec<String>,
    pub capital_missing_rates: Vec<String>,
    pub summary: AnalyticsSummaryDto,
    pub capital: Vec<AnalyticsCapitalPointDto>,
    pub categories: Vec<AnalyticsBreakdownRowDto>,
    pub grouped_categories: Vec<AnalyticsBreakdownRowDto>,
    pub tags: Vec<AnalyticsBreakdownRowDto>,
    pub infographic_categories: Vec<AnalyticsBreakdownRowDto>,
    pub monthly: Vec<AnalyticsMonthlyRowDto>,
    pub daily: Vec<AnalyticsDailyRowDto>,
    pub infographic_monthly: Vec<AnalyticsMonthlyRowDto>,
    pub infographic_daily: Vec<AnalyticsDailyRowDto>,
    pub suggested_categories: Vec<String>,
    pub suggested_tags: Vec<String>,
    pub infographic_months: Vec<String>,
    pub infographic_years: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AssetDto {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub currency: String,
    pub is_active: bool,
    pub created_at: String,
    pub note: String,
    pub current_value: MoneyDto,
    pub current_snapshot_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DashboardAssetSnapshotUpdate {
    pub asset_id: i64,
    pub value: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyRateDto {
    pub id: i64,
    pub base_currency: String,
    pub currency: String,
    pub rate: String,
    pub effective_date: String,
    pub source: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyRateRequest {
    pub base_currency: String,
    pub currency: String,
    pub rate: String,
    pub effective_date: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderConfig {
    pub backend: String,
    pub primary_provider: String,
    pub fallback_provider: String,
    pub timeout_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyRefreshRequest {
    pub refresh_id: String,
    pub backend: String,
    pub base_currency: String,
    pub primary_provider: String,
    pub fallback_provider: String,
    pub effective_date: String,
    pub fetched_at: String,
    pub provider_payload: String,
    pub payload_format: String,
    /// Key of the primary provider only.
    pub api_key: String,
    /// Key of the fallback provider only.
    pub fallback_api_key: String,
    pub credential_ref: String,
    pub timeout_seconds: i64,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyRefreshResultDto {
    pub refresh_id: String,
    pub status: String,
    pub selected_provider: String,
    pub rates_count: i64,
    pub effective_date: String,
    pub fetched_at: String,
    pub fallback_chain: String,
    pub diagnostic: String,
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyRefreshStatusDto {
    pub refresh_id: String,
    pub backend: String,
    pub requested_provider: String,
    pub selected_provider: String,
    pub status: String,
    pub effective_date: String,
    pub fetched_at: String,
    pub fallback_chain: String,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderStatusDto {
    pub name: String,
    pub configured: bool,
    pub selected: bool,
    pub last_status: String,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderDefinitionRequest {
    pub provider_id: String,
    pub display_name: String,
    pub endpoint: String,
    pub http_method: String,
    pub response_format: String,
    pub currency_path: String,
    pub rate_path: String,
    pub effective_date_path: String,
    pub aliases_json: String,
    pub response_base_currency: String,
    pub rate_semantics: String,
    pub auth_mode: String,
    pub credential_ref: String,
    pub request_body: String,
    pub timeout_seconds: i64,
    pub retry_count: i64,
    pub redirect_limit: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderDefinitionDto {
    pub provider_id: String,
    pub display_name: String,
    pub endpoint: String,
    pub http_method: String,
    pub response_format: String,
    pub currency_path: String,
    pub rate_path: String,
    pub effective_date_path: String,
    pub aliases_json: String,
    pub response_base_currency: String,
    pub rate_semantics: String,
    pub auth_mode: String,
    pub credential_ref: String,
    pub request_body: String,
    pub timeout_seconds: i64,
    pub retry_count: i64,
    pub redirect_limit: i64,
    pub schema_version: i64,
    pub active: bool,
    pub tested_at: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderSettingDto {
    pub provider_id: String,
    pub mode: String,
    pub primary_enabled: bool,
    pub fallback_enabled: bool,
    pub credential_status: String,
    pub last_status: String,
    pub last_diagnostic: String,
    pub last_checked_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderSettingRequest {
    pub provider_id: String,
    pub mode: String,
    pub primary_enabled: bool,
    pub fallback_enabled: bool,
    pub credential_status: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderTestRequest {
    pub provider_id: String,
    pub base_currency: String,
    pub effective_date: String,
    pub tested_at: String,
    pub provider_payload: String,
    pub api_key: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyProviderTestResultDto {
    pub provider_id: String,
    pub status: String,
    pub rates_count: i64,
    pub effective_date: String,
    pub diagnostic: String,
    pub activated: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyRateSnapshotDto {
    pub id: i64,
    pub refresh_id: String,
    pub provider: String,
    pub base_currency: String,
    pub currency: String,
    pub rate: String,
    pub effective_date: String,
    pub fetched_at: String,
    pub status: String,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyTransferRequest {
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount: String,
    pub amount_currency: String,
    pub note: String,
    pub commission_amount: String,
    pub commission_currency: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyTransferDto {
    pub id: i64,
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub source_amount: MoneyDto,
    pub source_currency: String,
    pub target_amount: MoneyDto,
    pub target_currency: String,
    pub conversion_rate: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrencyTransferQuoteDto {
    pub source_amount: MoneyDto,
    pub source_currency: String,
    pub target_amount: MoneyDto,
    pub target_currency: String,
    pub conversion_rate: String,
    pub source_rate: String,
    pub target_rate: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AssetBreakdownDto {
    pub label: String,
    pub amount_base: MoneyDto,
    pub asset_count: i64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CapitalPointDto {
    pub month: String,
    pub balance_base: MoneyDto,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GoalDto {
    pub id: i64,
    pub title: String,
    pub target_amount: MoneyDto,
    pub currency: String,
    pub target_date: Option<String>,
    pub is_completed: bool,
    pub created_at: String,
    pub note: String,
    pub current_amount: MoneyDto,
    /// The assets counted in `current_amount`.
    pub asset_ids: Vec<i64>,
    /// The wallets and assets chosen for the goal; `None` counts all the money in its currency.
    pub money: Option<GoalMoneyDto>,
}

/// Both lists are empty when everything chosen was deleted.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GoalMoneyDto {
    pub wallet_ids: Vec<i64>,
    pub asset_ids: Vec<i64>,
}

/// What a person writes about a goal.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GoalRequestDto {
    pub title: String,
    pub target_amount: String,
    pub currency: String,
    pub target_date: Option<String>,
    pub note: String,
    /// As in `GoalDto`: `None` counts all the money in its currency.
    pub money: Option<GoalMoneyDto>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GoalAmountDto {
    pub amount: MoneyDto,
    /// Currencies without a rate here; the amount is without them.
    pub missing_rates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DashboardDto {
    pub base_currency: String,
    /// Currencies in use without a rate here; the totals are without them.
    pub missing_rates: Vec<String>,
    pub net_worth: MoneyDto,
    pub total_assets: MoneyDto,
    pub active_asset_count: i64,
    pub total_asset_count: i64,
    pub completed_goal_count: i64,
    pub total_goal_count: i64,
    pub capital: Vec<CapitalPointDto>,
    pub asset_breakdown: Vec<AssetBreakdownDto>,
    pub assets: Vec<AssetDto>,
    pub goals: Vec<GoalDto>,
    /// The active wallets, to choose the money of a goal from.
    pub wallets: Vec<WalletBalanceDto>,
}

/// Everything the Operations screen shows, read in one call. Optional parts are
/// `None` (or empty) when they cannot be read, so the screen keeps what it had.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OperationsSnapshotDto {
    pub base_currency: String,
    pub records: Vec<RecordDto>,
    /// What `records` add up to.
    pub totals: RecordTotalsDto,
    pub filter_categories: Option<RecordFilterCategoriesDto>,
    /// What the template of the filter is called; `None` without one or when it is deleted.
    pub filter_template_name: Option<String>,
    pub wallets: Vec<WalletDto>,
    /// Balances at the current rate, in the order wallets are listed.
    pub wallet_balances: Vec<WalletBalanceDto>,
    /// Sparkline series; empty when they cannot be computed.
    pub wallet_series: Vec<WalletBalanceSeriesDto>,
    pub suggestions: Option<OperationSuggestionsDto>,
    pub tag_colors: Option<Vec<TagColorDto>>,
    pub tag_palette: Vec<String>,
}

/// Everything the Settings screen reads from the engine, in one call. Credential
/// status is not here: secrets live in the UI's secure storage, not in the engine.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsSnapshotDto {
    pub base_currency: String,
    pub wallets: Vec<WalletDto>,
    /// `None` when balances cannot be computed.
    pub wallet_balances: Option<Vec<WalletBalanceDto>>,
    pub wallet_color_palette: Vec<String>,
    pub wallet_icon_catalog: Vec<String>,
    pub supported_currencies: Vec<String>,
    pub currency_rates: Vec<CurrencyRateDto>,
    pub currency_refresh_status: Option<CurrencyRefreshStatusDto>,
    pub currency_provider_statuses: Vec<CurrencyProviderStatusDto>,
    pub currency_provider_definitions: Vec<CurrencyProviderDefinitionDto>,
    pub currency_provider_settings: Vec<CurrencyProviderSettingDto>,
}
