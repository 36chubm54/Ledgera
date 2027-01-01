use ledgera_engine_core::{minor_to_money_value, to_minor_units};
use ledgera_engine_storage::{
    AnalyticsBreakdownRow, AnalyticsFilters, AnalyticsSnapshot, AssetPayload,
    AssetSnapshotUpdatePayload, AuditFindingRow, BudgetCreatePayload, BudgetPayload,
    BudgetResultPayload, CurrencyProviderDefinitionPayload, CurrencyProviderDefinitionRow,
    CurrencyProviderSettingPayload, CurrencyProviderSettingRow, CurrencyProviderTestResultRow,
    CurrencyRatePayload, CurrencyRateRow, CurrencyRateSnapshotRow, CurrencyRefreshRequestPayload,
    CurrencyRefreshResultRow, CurrencyRefreshStatusRow, CurrencyTransferCreatePayload,
    CurrencyTransferQuoteRow, CurrencyTransferRow, DashboardPayload, DebtCreatePayload,
    DebtPayload, DebtPaymentPayload, DebtPaymentRequestPayload, DebtUpdatePayload, DistributionItemPayload,
    DistributionMonthlyPayload, DistributionSubitemPayload, FrozenDistributionPayload, GoalPayload,
    MandatoryAddToRecordsPayload, MandatoryConfirmPayload, MandatoryConfirmRow,
    MandatoryConfirmState, MandatoryExpenseRow, MandatoryPendingRow, MandatorySkipPayload,
    MandatoryExportResult, MandatoryImportResult, MandatoryTemplateCreatePayload,
    MandatoryTemplateQuotePayload, MandatoryTemplateUpdatePayload, OperationDeleteResult,
    OperationExportResult, OperationImportResult, RecordFilterPayload, RecordRow,
    ReportCategoryRow, ReportDebtRow, ReportExportResult, ReportFilters, ReportMonthlyRow, ReportPdfTheme,
    ReportOperationRow, ReportResult, ReportTagRow, ReportTransferRow,
    SUPPORTED_CURRENCY_PROVIDER_NAMES, StandaloneRecordCreatePayload,
    StandaloneRecordUpdatePayload, TagColorAssignment as StorageTagColorAssignment,
    TransferCreatePayload, TransferRow, TransferUpdatePayload, WalletBalanceRow,
    WalletBalanceSeriesRow, WalletCreatePayload, WalletProfileUpdatePayload, WalletRow,
    analytics_generate, analytics_list_categories, analytics_list_months, analytics_list_tags,
    analytics_list_years, asset_add_snapshot, asset_add_snapshots_bulk, asset_activate, asset_create,
    asset_deactivate, asset_delete, asset_erase, asset_rows, asset_update, audit_run_for_date, base_currency_code, budget_create,
    budget_delete, budget_results, budget_rows, budget_update_limit, create_currency_transfer,
    create_standalone_record_with_tag_colors, create_transfer, create_wallet,
    create_wallet_with_profile, currency_provider_definition_problems,
    currency_provider_definition_rows, currency_provider_setting_rows, currency_rate_rows,
    currency_rate_snapshot_rows, currency_transfer_quote, current_local_date, dashboard_payload,
    debt_close_validated, debt_create, debt_delete, debt_delete_payment, debt_payment_rows,
    debt_overpaid_minor, debt_register_payment_validated, debt_register_write_off_validated, debt_rows,
    debt_update,
    delete_all_operations_keeping_copy, delete_currency_provider_definition, delete_currency_rate,
    delete_operations_selection, overdrafts_after_delete, delete_standalone_record, delete_transfer, delete_wallet,
    distinct_record_categories, distinct_record_notes, distribution_available_months,
    distribution_create_item, distribution_create_subitem, distribution_delete_item,
    distribution_delete_subitem, distribution_freeze_closed_months, distribution_frozen_rows,
    distribution_history_months, distribution_is_month_auto_fixed, distribution_is_month_fixed,
    distribution_item_rows, distribution_monthly_payload, distribution_subitem_rows,
    distribution_unfreeze_month, distribution_update_item, distribution_update_item_name,
    distribution_update_item_order, distribution_update_item_pct, distribution_update_subitem,
    distribution_update_subitem_name, distribution_update_subitem_order,
    distribution_update_subitem_pct, distribution_validate_structure,
    distribution_write_frozen_row, export_mandatory_csv,
    export_mandatory_xlsx, export_records_csv, export_records_xlsx, filtered_record_list_rows, debt_payment_record_keys, debt_keys, record_links, template_name,
    template_payment_filters, template_keys,
    record_filter_categories, record_totals,
    GoalDraft, GoalMoney, goal_add, goal_amount, goal_update, goal_delete, goal_rows, goal_set_completed,
    import_mandatory_csv, import_mandatory_xlsx, import_records_csv, import_records_xlsx,
    KeyedRow, current_row_key, initialize_database, latest_currency_refresh_status, ledger_revision, mandatory_add_to_records,
    mandatory_confirm_payments, mandatory_confirm_preview, mandatory_mark_reminded,
    mandatory_pending_payments, mandatory_skip_payments, mandatory_expense_row, mandatory_expense_rows,
    mandatory_template_create, mandatory_template_delete, mandatory_template_delete_all,
    mandatory_template_quote, mandatory_template_update, normalize_tag_colors,
    operation_suggestions, preview_import_mandatory_csv,
    preview_import_mandatory_xlsx, preview_import_records_csv, preview_import_records_xlsx,
    refresh_currency_rates, report_export_csv, report_export_pdf_themed, report_export_xlsx,
    report_generate, set_base_currency, set_system_wallet_details,
    complete_initial_setup, initial_setup_pending,
    set_system_wallet_initial_balance, standalone_record_get_row,
    LedgerCompatibility, ledger_compatibility, lock_ledger, storage_set_connection_pooling,
    view_ledger,
    supported_currencies,
    tag_color_palette, tag_color_rows, tag_names, test_currency_provider_definition,
    transfer_get_row, update_standalone_record_with_tag_colors, update_transfer,
    update_wallet_profile, upsert_currency_provider_definition, upsert_currency_provider_setting,
    upsert_currency_rate, wallet_balance_row, wallet_color_palette,
    WalletCurrentBalanceRow, wallet_current_balance_rows, wallet_current_balance_series, wallet_icon_catalog,
    wallet_list_rows,
};
use std::fmt;
use std::path::Path;

mod backup_ffi;
mod https_ffi;
mod ledger_lock_ffi;
mod profiles_ffi;
mod relay_ffi;
mod sync_ffi;
mod updater_ffi;
pub use updater_ffi::*;
pub use sync_ffi::{
    SyncConflictDto, SyncFailure, SyncJoinResultDto, SyncNearbyDeviceDto, SyncPairingDto,
    SyncPeerDto, SyncPeerResultDto, SyncStartRequest, SyncStatusDto,
};

uniffi::setup_scaffolding!("ledgera_engine");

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

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum LedgeraEngineError {
    Validation { message: String },
    Storage { message: String },
}

impl fmt::Display for LedgeraEngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation { message } | Self::Storage { message } => {
                formatter.write_str(message)
            }
        }
    }
}

impl std::error::Error for LedgeraEngineError {}

#[derive(uniffi::Object)]
pub struct LedgeraEngine {
    db_path: String,
}

impl LedgeraEngine {
    /// The listed records with their links.
    fn records_to_dto(
        &self,
        rows: Vec<RecordRow>,
        filter: &RecordFilterPayload,
        base: &str,
    ) -> Result<Vec<RecordDto>, LedgeraEngineError> {
        let mut links = record_links(&self.db_path, filter).map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let links = links.remove(&row.id);
                let (key, debt_key, template_key) = links
                    .map(|links| (Some(links.key), links.debt_key, links.template_key))
                    .unwrap_or_default();
                RecordDto { key, debt_key, template_key, ..record_to_dto(row, base) }
            })
            .collect())
    }
}

#[uniffi::export]
impl LedgeraEngine {
    /// Fails when the ledger cannot be opened: it is locked, damaged or newer than this build.
    #[uniffi::constructor(name = "new")]
    pub fn open(db_path: String) -> Result<Self, LedgeraEngineError> {
        // The desktop app makes many short storage calls; reusing connections spares each one
        // a fresh schema parse, which the sync triggers make several milliseconds long.
        storage_set_connection_pooling(true);
        if let Err(reason) = initialize_database(&db_path) {
            // A ledger that reads but could not be brought up to date (an old layout, a
            // read-only disk) opens as before: the screens that can work still do.
            let readable = Path::new(&db_path).exists()
                && ledger_compatibility(&db_path) == Ok(LedgerCompatibility::Supported);
            if !readable {
                return Err(storage_error(reason));
            }
        }
        Ok(Self { db_path })
    }

    /// A ledger of the archive: it can be read and exported, and every change is
    /// refused until it is released. An old one is brought up to date first,
    /// after a copy of it was made next to it.
    #[uniffi::constructor]
    pub fn open_for_viewing(db_path: String) -> Result<Self, LedgeraEngineError> {
        storage_set_connection_pooling(true);
        view_ledger(&db_path).map_err(storage_error)?;
        Ok(Self { db_path })
    }

    /// Lets go of the ledger file when the app closes this ledger. Sync has to
    /// be stopped before; a later call simply opens the file again, unless it is
    /// encrypted: then it has to be unlocked first.
    pub fn release_file(&self) {
        lock_ledger(&self.db_path);
    }

    /// Grows with every change to this ledger's data in this process, whether
    /// made here or received from another device. Reads no database.
    pub fn ledger_revision(&self) -> i64 {
        ledger_revision(&self.db_path)
    }

    /// The key that a row listed at `since_revision` has now, `None` when it is gone or can no
    /// longer be told. Reads no file.
    pub fn current_row_key(&self, row: KeyedRowDto, key: String, since_revision: i64) -> Option<String> {
        current_row_key(&self.db_path, row.into(), &key, since_revision)
    }

    pub fn engine_status(&self) -> EngineStatusDto {
        let ok = Path::new(&self.db_path).exists();
        EngineStatusDto {
            ok,
            db_path: self.db_path.clone(),
            message: if ok {
                "ready".to_owned()
            } else {
                "database file does not exist".to_owned()
            },
        }
    }

    pub fn generate_report(
        &self,
        filters: ReportFiltersDto,
    ) -> Result<ReportResultDto, LedgeraEngineError> {
        report_generate(
            &self.db_path,
            &ReportFilters {
                wallet_id: filters.wallet_id,
                period_start: filters.period_start,
                period_end: filters.period_end,
                category: filters.category,
                tag: filters.tag,
                tag_mode: filters.tag_mode,
                totals_mode: filters.totals_mode,
                group_by_category: filters.group_by_category,
                language: filters.language,
                region: filters.region,
            },
        )
        .map(report_to_dto)
        .map_err(storage_error)
    }

    pub fn generate_analytics_snapshot(
        &self,
        filters: AnalyticsFiltersDto,
    ) -> Result<AnalyticsSnapshotDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        analytics_generate(
            &self.db_path,
            &AnalyticsFilters {
                period_start: filters.period_start,
                period_end: filters.period_end,
                wallet_id: filters.wallet_id,
                category: filters.category,
                tag: filters.tag,
                tag_mode: filters.tag_mode,
                totals_mode: filters.totals_mode,
                group_by_category: filters.group_by_category,
                breakdown_mode: filters.breakdown_mode,
                pie_period: filters.pie_period,
                daily_month: filters.daily_month,
                monthly_year: filters.monthly_year,
            },
        )
        .map(|result| analytics_to_dto(result, &base))
        .map_err(storage_error)
    }

    pub fn operations_snapshot(
        &self,
        filter: RecordFilterDto,
        sparkline_days: i64,
    ) -> Result<OperationsSnapshotDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let filter = record_filter_from_dto(filter);
        let rows = filtered_record_list_rows(&self.db_path, &filter).map_err(storage_error)?;
        let totals = record_totals(&rows).map_err(storage_error)?;
        Ok(OperationsSnapshotDto {
            base_currency: self.base_currency()?,
            totals: RecordTotalsDto {
                count: totals.count,
                income_base: minor_money(totals.income_base, &base),
                expense_base: minor_money(totals.expense_base, &base),
                net_base: minor_money(totals.income_base - totals.expense_base, &base),
            },
            records: self.records_to_dto(rows, &filter, &base)?,
            filter_template_name: filter
                .template_decision_id
                .and_then(|id| template_name(&self.db_path, id).ok().flatten()),
            filter_categories: record_filter_categories(&self.db_path).ok().map(|categories| {
                RecordFilterCategoriesDto {
                    income: categories.income,
                    expense: categories.expense,
                }
            }),
            wallets: self.list_wallets()?,
            wallet_balances: self.wallet_current_balances()?,
            wallet_series: self
                .wallet_balance_series(sparkline_days)
                .unwrap_or_default(),
            suggestions: self.operation_suggestions().ok(),
            tag_colors: self.list_tag_colors().ok(),
            tag_palette: self.tag_color_palette(),
        })
    }

    pub fn settings_snapshot(&self) -> Result<SettingsSnapshotDto, LedgeraEngineError> {
        Ok(SettingsSnapshotDto {
            base_currency: self.base_currency()?,
            wallets: self.list_wallets()?,
            wallet_balances: self.wallet_current_balances().ok(),
            wallet_color_palette: self.wallet_color_palette(),
            wallet_icon_catalog: self.wallet_icon_catalog(),
            supported_currencies: self.supported_currencies()?,
            currency_rates: self.currency_rates()?,
            currency_refresh_status: self.currency_refresh_status().ok(),
            currency_provider_statuses: self.currency_provider_statuses().unwrap_or_default(),
            currency_provider_definitions: self.currency_provider_definitions().unwrap_or_default(),
            currency_provider_settings: self.currency_provider_settings().unwrap_or_default(),
        })
    }

    pub fn dashboard_snapshot(&self) -> Result<DashboardDto, LedgeraEngineError> {
        dashboard_payload(&self.db_path)
            .and_then(|mut row| {
                let wallets = current_balances_to_dto(&self.db_path, std::mem::take(&mut row.wallets))?;
                Ok(dashboard_to_dto(row, wallets))
            })
            .map_err(storage_error)
    }

    pub fn dashboard_assets(&self, active_only: bool) -> Result<Vec<AssetDto>, LedgeraEngineError> {
        asset_rows(&self.db_path, active_only)
            .map(|rows| rows.into_iter().map(asset_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn dashboard_create_asset(
        &self,
        name: String,
        category: String,
        currency: String,
        value: String,
        snapshot_date: String,
        note: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_create(
            &self.db_path,
            &name,
            &category,
            &currency,
            &value,
            &snapshot_date,
            &note,
        )
        .map(asset_to_dto)
        .map_err(storage_error)
    }

    // Signature mirrors the UniFFI UDL method, so it cannot take a request struct.
    #[allow(clippy::too_many_arguments)]
    pub fn dashboard_update_asset(
        &self,
        asset_id: i64,
        name: String,
        category: String,
        currency: String,
        value: String,
        snapshot_date: String,
        note: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_update(
            &self.db_path,
            asset_id,
            &name,
            &category,
            &currency,
            &value,
            &snapshot_date,
            &note,
        )
        .map(asset_to_dto)
        .map_err(storage_error)
    }

    pub fn dashboard_add_asset_snapshot(
        &self,
        asset_id: i64,
        value: String,
        snapshot_date: String,
        note: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_add_snapshot(&self.db_path, asset_id, &value, &snapshot_date, &note)
            .map(asset_to_dto)
            .map_err(storage_error)
    }

    pub fn dashboard_add_asset_snapshots(
        &self,
        updates: Vec<DashboardAssetSnapshotUpdate>,
        snapshot_date: String,
    ) -> Result<Vec<AssetDto>, LedgeraEngineError> {
        let payloads = updates
            .into_iter()
            .map(|update| AssetSnapshotUpdatePayload {
                asset_id: update.asset_id,
                value: update.value,
                note: update.note,
            })
            .collect::<Vec<_>>();
        asset_add_snapshots_bulk(&self.db_path, &payloads, &snapshot_date)
            .map(|rows| rows.into_iter().map(asset_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn dashboard_activate_asset(&self, asset_id: i64) -> Result<AssetDto, LedgeraEngineError> {
        asset_activate(&self.db_path, asset_id)
            .map(asset_to_dto)
            .map_err(storage_error)
    }

    /// The asset counts only in the months before that of `day` (YYYY-MM-DD).
    pub fn dashboard_deactivate_asset(
        &self,
        asset_id: i64,
        day: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_deactivate(&self.db_path, asset_id, &day)
            .map(asset_to_dto)
            .map_err(storage_error)
    }

    /// The asset leaves the lists and totals; its snapshots stay in the capital of the months
    /// before that of `day` (YYYY-MM-DD).
    pub fn dashboard_delete_asset(
        &self,
        asset_id: i64,
        day: String,
    ) -> Result<(), LedgeraEngineError> {
        asset_delete(&self.db_path, asset_id, &day).map_err(storage_error)
    }

    /// Removes the asset with its snapshots, from the past months too.
    pub fn dashboard_erase_asset(&self, asset_id: i64) -> Result<(), LedgeraEngineError> {
        asset_erase(&self.db_path, asset_id).map_err(storage_error)
    }

    pub fn dashboard_goals(&self) -> Result<Vec<GoalDto>, LedgeraEngineError> {
        goal_rows(&self.db_path)
            .map(|rows| rows.into_iter().map(goal_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn dashboard_create_goal(
        &self,
        request: GoalRequestDto,
    ) -> Result<GoalDto, LedgeraEngineError> {
        let created_at = current_local_date();
        let created_at = format!(
            "{:04}-{:02}-{:02}",
            created_at.0, created_at.1, created_at.2
        );
        let money = request.money.clone().map(goal_money);
        goal_add(&self.db_path, &goal_draft(&request, money.as_ref()), &created_at)
            .map(goal_to_dto)
            .map_err(storage_error)
    }

    pub fn dashboard_update_goal(
        &self,
        goal_id: i64,
        request: GoalRequestDto,
    ) -> Result<GoalDto, LedgeraEngineError> {
        let money = request.money.clone().map(goal_money);
        goal_update(&self.db_path, goal_id, &goal_draft(&request, money.as_ref()))
            .map(goal_to_dto)
            .map_err(storage_error)
    }

    /// What a goal in `currency` would count now with this money chosen.
    pub fn dashboard_goal_amount(
        &self,
        currency: String,
        money: Option<GoalMoneyDto>,
    ) -> Result<GoalAmountDto, LedgeraEngineError> {
        let currency = currency.trim().to_uppercase();
        goal_amount(&self.db_path, &currency, money.map(goal_money).as_ref())
            .map(|counted| GoalAmountDto {
                amount: minor_money(counted.amount_minor, &currency),
                missing_rates: counted.missing_rates,
            })
            .map_err(storage_error)
    }

    pub fn dashboard_set_goal_completed(
        &self,
        goal_id: i64,
        completed: bool,
    ) -> Result<(), LedgeraEngineError> {
        goal_set_completed(&self.db_path, goal_id, completed).map_err(storage_error)
    }

    pub fn dashboard_delete_goal(&self, goal_id: i64) -> Result<(), LedgeraEngineError> {
        goal_delete(&self.db_path, goal_id).map_err(storage_error)
    }

    pub fn list_analytics_categories(
        &self,
        period_start: String,
        period_end: String,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_categories(&self.db_path, &period_start, &period_end).map_err(storage_error)
    }

    pub fn list_analytics_tags(
        &self,
        period_start: String,
        period_end: String,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_tags(&self.db_path, &period_start, &period_end).map_err(storage_error)
    }

    pub fn list_analytics_months(&self) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_months(&self.db_path).map_err(storage_error)
    }

    pub fn list_analytics_years(&self) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_years(&self.db_path).map_err(storage_error)
    }

    pub fn export_report_csv(
        &self,
        filters: ReportFiltersDto,
        path: String,
    ) -> Result<ReportExportResultDto, LedgeraEngineError> {
        report_export_csv(&self.db_path, &report_filters_from_dto(filters), &path)
            .map(report_export_to_dto)
            .map_err(storage_error)
    }

    pub fn export_report_xlsx(
        &self,
        filters: ReportFiltersDto,
        path: String,
    ) -> Result<ReportExportResultDto, LedgeraEngineError> {
        report_export_xlsx(&self.db_path, &report_filters_from_dto(filters), &path)
            .map(report_export_to_dto)
            .map_err(storage_error)
    }

    /// `theme` is the light palette of the app's active theme; `None` keeps the default colors.
    #[uniffi::method(default(theme = None))]
    pub fn export_report_pdf(
        &self,
        filters: ReportFiltersDto,
        path: String,
        theme: Option<ReportPdfThemeDto>,
    ) -> Result<ReportExportResultDto, LedgeraEngineError> {
        let theme = theme.map(report_pdf_theme_from_dto).unwrap_or_default();
        report_export_pdf_themed(
            &self.db_path,
            &report_filters_from_dto(filters),
            &path,
            &theme,
        )
            .map(report_export_to_dto)
            .map_err(storage_error)
    }

    pub fn base_currency(&self) -> Result<String, LedgeraEngineError> {
        base_currency_code(&self.db_path).map_err(storage_error)
    }

    pub fn set_base_currency(&self, currency: String) -> Result<String, LedgeraEngineError> {
        set_base_currency(&self.db_path, &currency).map_err(storage_error)
    }

    pub fn supported_currencies(&self) -> Result<Vec<String>, LedgeraEngineError> {
        supported_currencies(&self.db_path).map_err(storage_error)
    }

    pub fn currency_rates(&self) -> Result<Vec<CurrencyRateDto>, LedgeraEngineError> {
        currency_rate_rows(&self.db_path)
            .map(|rows| rows.into_iter().map(currency_rate_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn upsert_currency_rate(
        &self,
        request: CurrencyRateRequest,
    ) -> Result<CurrencyRateDto, LedgeraEngineError> {
        upsert_currency_rate(
            &self.db_path,
            &CurrencyRatePayload {
                base_currency: request.base_currency,
                currency: request.currency,
                rate: request.rate,
                effective_date: request.effective_date,
                source: request.source,
            },
        )
        .map(currency_rate_to_dto)
        .map_err(storage_error)
    }

    pub fn delete_currency_rate(&self, rate_id: i64) -> Result<bool, LedgeraEngineError> {
        delete_currency_rate(&self.db_path, rate_id).map_err(storage_error)
    }

    pub fn refresh_currency_rates(
        &self,
        request: CurrencyRefreshRequest,
    ) -> Result<CurrencyRefreshResultDto, LedgeraEngineError> {
        let refresh_id = if request.refresh_id.trim().is_empty() {
            format!("{}-{}", request.effective_date, request.fetched_at)
        } else {
            request.refresh_id.clone()
        };
        refresh_currency_rates(
            &self.db_path,
            &CurrencyRefreshRequestPayload {
                refresh_id,
                backend: request.backend,
                base_currency: request.base_currency,
                primary_provider: request.primary_provider,
                fallback_provider: request.fallback_provider,
                effective_date: request.effective_date,
                fetched_at: request.fetched_at,
                provider_payload: request.provider_payload,
                payload_format: request.payload_format,
                api_key: request.api_key,
                fallback_api_key: request.fallback_api_key,
                credential_ref: request.credential_ref,
                timeout_seconds: request.timeout_seconds,
                dry_run: request.dry_run,
            },
        )
        .map(currency_refresh_result_to_dto)
        .map_err(storage_error)
    }

    pub fn currency_refresh_status(&self) -> Result<CurrencyRefreshStatusDto, LedgeraEngineError> {
        latest_currency_refresh_status(&self.db_path)
            .map(currency_refresh_status_to_dto)
            .map_err(storage_error)
    }

    pub fn currency_rate_snapshots(
        &self,
    ) -> Result<Vec<CurrencyRateSnapshotDto>, LedgeraEngineError> {
        currency_rate_snapshot_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(currency_rate_snapshot_to_dto)
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn currency_provider_statuses(
        &self,
    ) -> Result<Vec<CurrencyProviderStatusDto>, LedgeraEngineError> {
        let run = latest_currency_refresh_status(&self.db_path).ok();
        let provider_settings =
            currency_provider_setting_rows(&self.db_path).map_err(storage_error)?;
        // What a refresh asks first while nobody has chosen a provider.
        let chosen = provider_settings.iter().any(|setting| {
            setting.primary_enabled
                || setting.mode == "primary"
                || SUPPORTED_CURRENCY_PROVIDER_NAMES.contains(&setting.provider_id.as_str())
        });
        let asked_first = run
            .as_ref()
            .map(|run| run.requested_provider.as_str())
            .filter(|name| !["", "static", "cache"].contains(name))
            .unwrap_or("nbk");
        let selected = if chosen { "" } else { asked_first };
        let mut result: Vec<CurrencyProviderStatusDto> = SUPPORTED_CURRENCY_PROVIDER_NAMES
            .iter()
            .copied()
            .map(|name| {
                let configured_setting = provider_settings
                    .iter()
                    .find(|setting| setting.provider_id == name);
                let (last_status, diagnostic) = answer_of_provider(run.as_ref(), name);
                CurrencyProviderStatusDto {
                    name: name.to_owned(),
                    configured: true,
                    selected: configured_setting
                        .map(|setting| setting.primary_enabled || setting.mode == "primary")
                        .unwrap_or(selected == name),
                    last_status: if configured_setting
                        .map(|setting| setting.mode == "manual-only")
                        .unwrap_or(false)
                    {
                        "manual-only".to_owned()
                    } else {
                        last_status
                    },
                    diagnostic,
                }
            })
            .collect();
        for definition in currency_provider_definition_rows(&self.db_path).map_err(storage_error)? {
            let provider_id = definition.provider_id;
            let configured_setting = provider_settings
                .iter()
                .find(|setting| setting.provider_id == provider_id);
            let (last_status, diagnostic) = answer_of_provider(run.as_ref(), &provider_id);
            result.push(CurrencyProviderStatusDto {
                name: provider_id.clone(),
                configured: definition.active,
                selected: configured_setting
                    .map(|setting| setting.primary_enabled || setting.mode == "primary")
                    .unwrap_or(selected == provider_id),
                last_status: if definition.active {
                    last_status
                } else {
                    "manual-only".to_owned()
                },
                diagnostic,
            });
        }
        Ok(result)
    }

    pub fn currency_provider_definitions(
        &self,
    ) -> Result<Vec<CurrencyProviderDefinitionDto>, LedgeraEngineError> {
        currency_provider_definition_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(currency_provider_definition_to_dto)
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn currency_provider_settings(
        &self,
    ) -> Result<Vec<CurrencyProviderSettingDto>, LedgeraEngineError> {
        currency_provider_setting_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(currency_provider_setting_to_dto)
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn upsert_currency_provider_setting(
        &self,
        request: CurrencyProviderSettingRequest,
    ) -> Result<CurrencyProviderSettingDto, LedgeraEngineError> {
        upsert_currency_provider_setting(
            &self.db_path,
            &CurrencyProviderSettingPayload {
                provider_id: request.provider_id,
                mode: request.mode,
                primary_enabled: request.primary_enabled,
                fallback_enabled: request.fallback_enabled,
                credential_status: request.credential_status,
            },
        )
        .map(currency_provider_setting_to_dto)
        .map_err(storage_error)
    }

    pub fn upsert_currency_provider_definition(
        &self,
        request: CurrencyProviderDefinitionRequest,
    ) -> Result<CurrencyProviderDefinitionDto, LedgeraEngineError> {
        let now = current_local_date_text();
        upsert_currency_provider_definition(
            &self.db_path,
            &provider_definition_payload(request),
            &now,
        )
        .map(currency_provider_definition_to_dto)
        .map_err(storage_error)
    }

    /// Every problem the form for a custom provider should show; empty means it can be saved.
    pub fn check_currency_provider_definition(
        &self,
        request: CurrencyProviderDefinitionRequest,
    ) -> Vec<String> {
        currency_provider_definition_problems(&provider_definition_payload(request))
    }

    pub fn delete_currency_provider_definition(
        &self,
        provider_id: String,
    ) -> Result<bool, LedgeraEngineError> {
        delete_currency_provider_definition(&self.db_path, &provider_id).map_err(storage_error)
    }

    pub fn test_currency_provider(
        &self,
        request: CurrencyProviderTestRequest,
    ) -> Result<CurrencyProviderTestResultDto, LedgeraEngineError> {
        test_currency_provider_definition(
            &self.db_path,
            &request.provider_id,
            &request.base_currency,
            &request.effective_date,
            &request.tested_at,
            &request.provider_payload,
            &request.api_key,
        )
        .map(currency_provider_test_result_to_dto)
        .map_err(storage_error)
    }

    pub fn list_records(
        &self,
        filter: RecordFilterDto,
    ) -> Result<Vec<RecordDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let filter = record_filter_from_dto(filter);
        let rows = filtered_record_list_rows(&self.db_path, &filter).map_err(storage_error)?;
        self.records_to_dto(rows, &filter, &base)
    }

    pub fn get_record(&self, record_id: i64) -> Result<Option<RecordDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        standalone_record_get_row(&self.db_path, record_id)
            .map(|row| row.map(|row| record_to_dto(row, &base)))
            .map_err(storage_error)
    }

    pub fn create_record(
        &self,
        request: CreateRecordRequest,
    ) -> Result<RecordDto, LedgeraEngineError> {
        self.create_record_with_tag_colors(request, Vec::new())
    }

    pub fn create_record_with_tag_colors(
        &self,
        request: CreateRecordRequest,
        tag_colors: Vec<TagColorAssignment>,
    ) -> Result<RecordDto, LedgeraEngineError> {
        validate_create_request(&request)?;
        let payload = StandaloneRecordCreatePayload {
            record_type: request.record_type,
            date: request.date,
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            currency: request.currency,
            rate_at_operation: request.rate_at_operation,
            amount_base: request.amount_base,
            category: request.category,
            note: request.note,
            tags: request.tags,
        };
        let assignments = tag_colors
            .into_iter()
            .map(|assignment| StorageTagColorAssignment {
                name: assignment.name,
                color: assignment.color,
            })
            .collect::<Vec<_>>();
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        create_standalone_record_with_tag_colors(&self.db_path, &payload, &assignments)
            .map(|row| record_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn update_record(
        &self,
        record_id: i64,
        request: UpdateRecordRequest,
    ) -> Result<RecordDto, LedgeraEngineError> {
        self.update_record_with_tag_colors(record_id, request, Vec::new())
    }

    pub fn update_record_with_tag_colors(
        &self,
        record_id: i64,
        request: UpdateRecordRequest,
        tag_colors: Vec<TagColorAssignment>,
    ) -> Result<RecordDto, LedgeraEngineError> {
        validate_update_request(&request)?;
        let payload = StandaloneRecordUpdatePayload {
            record_type: request.record_type,
            date: request.date,
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            currency: request.currency,
            rate_at_operation: request.rate_at_operation,
            amount_base: request.amount_base,
            category: request.category,
            note: request.note,
            tags: request.tags,
        };
        let assignments = tag_colors
            .into_iter()
            .map(|assignment| StorageTagColorAssignment {
                name: assignment.name,
                color: assignment.color,
            })
            .collect::<Vec<_>>();
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        update_standalone_record_with_tag_colors(&self.db_path, record_id, &payload, &assignments)
            .map(|row| record_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn delete_record(&self, record_id: i64) -> Result<bool, LedgeraEngineError> {
        delete_standalone_record(&self.db_path, record_id).map_err(storage_error)
    }

    pub fn create_transfer(
        &self,
        request: CreateTransferRequest,
    ) -> Result<CreateTransferResult, LedgeraEngineError> {
        let payload = TransferCreatePayload {
            from_wallet_id: request.from_wallet_id,
            to_wallet_id: request.to_wallet_id,
            date: request.date,
            amount: request.amount,
            currency: request.currency,
            note: request.note,
            commission_amount: request.commission_amount,
            commission_currency: request.commission_currency,
        };
        create_transfer(&self.db_path, &payload)
            .map(|row| CreateTransferResult {
                transfer_id: row.id,
            })
            .map_err(storage_error)
    }

    pub fn create_currency_transfer(
        &self,
        request: CurrencyTransferRequest,
    ) -> Result<CurrencyTransferDto, LedgeraEngineError> {
        create_currency_transfer(
            &self.db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: request.from_wallet_id,
                to_wallet_id: request.to_wallet_id,
                date: request.date,
                amount: request.amount,
                amount_currency: request.amount_currency,
                note: request.note,
                commission_amount: request.commission_amount,
                commission_currency: request.commission_currency,
            },
        )
        .map(currency_transfer_to_dto)
        .map_err(storage_error)
    }

    pub fn quote_currency_transfer(
        &self,
        request: CurrencyTransferRequest,
    ) -> Result<CurrencyTransferQuoteDto, LedgeraEngineError> {
        currency_transfer_quote(
            &self.db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: request.from_wallet_id,
                to_wallet_id: request.to_wallet_id,
                date: request.date,
                amount: request.amount,
                amount_currency: request.amount_currency,
                note: request.note,
                commission_amount: request.commission_amount,
                commission_currency: request.commission_currency,
            },
        )
        .map(currency_transfer_quote_to_dto)
        .map_err(storage_error)
    }

    pub fn get_transfer(
        &self,
        transfer_id: i64,
    ) -> Result<Option<TransferDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        transfer_get_row(&self.db_path, transfer_id)
            .map(|row| row.map(|row| transfer_to_dto(row, &base)))
            .map_err(storage_error)
    }

    pub fn update_transfer(
        &self,
        transfer_id: i64,
        request: UpdateTransferRequest,
    ) -> Result<UpdateTransferResult, LedgeraEngineError> {
        let payload = TransferUpdatePayload {
            from_wallet_id: request.from_wallet_id,
            to_wallet_id: request.to_wallet_id,
            date: request.date,
            amount: request.amount,
            currency: request.currency,
            note: request.note,
        };
        update_transfer(&self.db_path, transfer_id, &payload)
            .map(|row| UpdateTransferResult {
                transfer_id: row.id,
            })
            .map_err(storage_error)
    }

    pub fn delete_transfer(&self, transfer_id: i64) -> Result<bool, LedgeraEngineError> {
        delete_transfer(&self.db_path, transfer_id).map_err(storage_error)
    }

    pub fn delete_all_operations(&self) -> Result<OperationDeleteResultDto, LedgeraEngineError> {
        delete_all_operations_keeping_copy(&self.db_path)
            .map(operation_delete_to_dto)
            .map_err(storage_error)
    }

    /// What to warn about before these operations are deleted.
    pub fn overdrafts_after_delete(
        &self,
        record_ids: Vec<i64>,
        transfer_ids: Vec<i64>,
    ) -> Result<Vec<WalletOverdraftDto>, LedgeraEngineError> {
        let rows = overdrafts_after_delete(&self.db_path, &record_ids, &transfer_ids)
            .map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|row| WalletOverdraftDto {
                balance_after: minor_money(row.balance_after_minor, &row.currency),
                wallet_name: row.wallet_name,
            })
            .collect())
    }

    pub fn delete_operations_selection(
        &self,
        record_ids: Vec<i64>,
        transfer_ids: Vec<i64>,
    ) -> Result<OperationDeleteResultDto, LedgeraEngineError> {
        delete_operations_selection(&self.db_path, &record_ids, &transfer_ids)
            .map(operation_delete_to_dto)
            .map_err(storage_error)
    }

    pub fn preview_import_records_csv(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        preview_import_records_csv(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_records_csv(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        import_records_csv(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_records_csv(
        &self,
        path: String,
    ) -> Result<OperationExportResultDto, LedgeraEngineError> {
        export_records_csv(&self.db_path, &path)
            .map(operation_export_to_dto)
            .map_err(storage_error)
    }

    pub fn preview_import_records_xlsx(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        preview_import_records_xlsx(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_records_xlsx(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        import_records_xlsx(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_records_xlsx(
        &self,
        path: String,
    ) -> Result<OperationExportResultDto, LedgeraEngineError> {
        export_records_xlsx(&self.db_path, &path)
            .map(operation_export_to_dto)
            .map_err(storage_error)
    }

    pub fn list_tags(&self) -> Result<Vec<String>, LedgeraEngineError> {
        tag_names(&self.db_path).map_err(storage_error)
    }

    pub fn list_categories(&self, record_type: String) -> Result<Vec<String>, LedgeraEngineError> {
        distinct_record_categories(&self.db_path, &record_type).map_err(storage_error)
    }

    pub fn list_record_notes(
        &self,
        record_type: Option<String>,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        distinct_record_notes(&self.db_path, record_type.as_deref()).map_err(storage_error)
    }

    pub fn operation_suggestions(&self) -> Result<OperationSuggestionsDto, LedgeraEngineError> {
        operation_suggestions(&self.db_path)
            .map(|suggestions| OperationSuggestionsDto {
                tags: suggestions.tags,
                income_categories: suggestions.income_categories,
                expense_categories: suggestions.expense_categories,
                notes: suggestions.notes,
                income_notes: suggestions.income_notes,
                expense_notes: suggestions.expense_notes,
            })
            .map_err(storage_error)
    }

    pub fn list_tag_colors(&self) -> Result<Vec<TagColorDto>, LedgeraEngineError> {
        tag_color_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| TagColorDto {
                        name: row.name,
                        color: row.color,
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn tag_color_palette(&self) -> Vec<String> {
        tag_color_palette()
    }

    pub fn normalize_tag_colors(&self) -> Result<(), LedgeraEngineError> {
        normalize_tag_colors(&self.db_path).map_err(storage_error)
    }

    pub fn list_wallets(&self) -> Result<Vec<WalletDto>, LedgeraEngineError> {
        wallet_list_rows(&self.db_path)
            .map(|rows| rows.into_iter().map(wallet_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn set_system_wallet_initial_balance(
        &self,
        initial_balance: String,
    ) -> Result<WalletDto, LedgeraEngineError> {
        set_system_wallet_initial_balance(&self.db_path, &initial_balance)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    /// True on the first launch of a ledger this engine just created: the UI must ask for the
    /// base currency before anything is recorded.
    pub fn initial_setup_pending(&self) -> Result<bool, LedgeraEngineError> {
        initial_setup_pending(&self.db_path).map_err(storage_error)
    }

    pub fn complete_initial_setup(
        &self,
        base_currency: String,
        wallet_name: String,
        initial_balance: String,
    ) -> Result<WalletDto, LedgeraEngineError> {
        complete_initial_setup(&self.db_path, &base_currency, &wallet_name, &initial_balance)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn set_system_wallet_details(
        &self,
        name: String,
        initial_balance: String,
    ) -> Result<WalletDto, LedgeraEngineError> {
        set_system_wallet_details(&self.db_path, &name, &initial_balance)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn create_wallet(
        &self,
        request: CreateWalletRequest,
    ) -> Result<WalletDto, LedgeraEngineError> {
        let payload = WalletCreatePayload {
            name: request.name,
            currency: request.currency,
            initial_balance: request.initial_balance,
            allow_negative: request.allow_negative,
        };
        create_wallet(&self.db_path, &payload)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn create_wallet_with_profile(
        &self,
        request: CreateWalletProfileRequest,
    ) -> Result<WalletDto, LedgeraEngineError> {
        let payload = WalletCreatePayload {
            name: request.name,
            currency: request.currency,
            initial_balance: request.initial_balance,
            allow_negative: request.allow_negative,
        };
        create_wallet_with_profile(&self.db_path, &payload, &request.color, &request.icon)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn update_wallet_profile(
        &self,
        request: WalletProfileRequest,
    ) -> Result<WalletDto, LedgeraEngineError> {
        update_wallet_profile(
            &self.db_path,
            &WalletProfileUpdatePayload {
                wallet_id: request.wallet_id,
                name: request.name,
                color: request.color,
                icon: request.icon,
                allow_negative: request.allow_negative,
            },
        )
        .map(wallet_to_dto)
        .map_err(storage_error)
    }

    pub fn wallet_color_palette(&self) -> Vec<String> {
        wallet_color_palette()
    }

    pub fn wallet_icon_catalog(&self) -> Vec<String> {
        wallet_icon_catalog()
    }

    pub fn delete_wallet(
        &self,
        wallet_id: i64,
    ) -> Result<WalletDeleteResultDto, LedgeraEngineError> {
        delete_wallet(&self.db_path, wallet_id)
            .map(|result| WalletDeleteResultDto {
                wallet_id: result.wallet_id,
                action: result.action,
            })
            .map_err(storage_error)
    }

    pub fn list_budgets(&self) -> Result<Vec<BudgetDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| budget_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn list_budget_results(
        &self,
        today: Option<String>,
    ) -> Result<Vec<BudgetResultDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_results(&self.db_path, today.as_deref())
            .map(|rows| {
                rows.into_iter()
                    .map(|row| budget_result_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn create_budget(
        &self,
        request: CreateBudgetRequest,
    ) -> Result<BudgetDto, LedgeraEngineError> {
        let (limit_value, limit_base_minor) = budget_limit_values(&request.limit_base)?;
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_create(
            &self.db_path,
            BudgetCreatePayload {
                category: &request.category,
                scope_type: &request.scope_type,
                scope_value: &request.scope_value,
                start_date: &request.start_date,
                end_date: &request.end_date,
                limit_base: limit_value,
                limit_base_minor,
                include_mandatory: request.include_mandatory,
            },
        )
        .map(|row| budget_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn update_budget_limit(
        &self,
        budget_id: i64,
        limit_base: String,
    ) -> Result<BudgetDto, LedgeraEngineError> {
        let (limit_value, limit_base_minor) = budget_limit_values(&limit_base)?;
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_update_limit(&self.db_path, budget_id, limit_value, limit_base_minor)
            .map(|row| budget_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn delete_budget(&self, budget_id: i64) -> Result<bool, LedgeraEngineError> {
        budget_delete(&self.db_path, budget_id)
            .map(|_| true)
            .map_err(storage_error)
    }

    pub fn distribution_items(
        &self,
        active_only: bool,
    ) -> Result<Vec<DistributionItemDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_item_rows(&self.db_path, active_only)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| distribution_item_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn distribution_subitems(
        &self,
        item_id: i64,
        active_only: bool,
    ) -> Result<Vec<DistributionSubitemDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_subitem_rows(&self.db_path, item_id, active_only)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| distribution_subitem_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn distribution_create_item(
        &self,
        request: CreateDistributionItemRequest,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let pct_minor = (request.pct * 100.0).round() as i64;
        distribution_create_item(
            &self.db_path,
            &request.name,
            &request.group_name,
            request.sort_order,
            request.pct,
            pct_minor,
        )
        .map(|row| distribution_item_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_create_subitem(
        &self,
        request: CreateDistributionSubitemRequest,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let pct_minor = (request.pct * 100.0).round() as i64;
        distribution_create_subitem(
            &self.db_path,
            request.item_id,
            &request.name,
            request.sort_order,
            request.pct,
            pct_minor,
        )
        .map(|row| distribution_subitem_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_item_pct(
        &self,
        item_id: i64,
        pct: f64,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_item_pct(&self.db_path, item_id, pct, (pct * 100.0).round() as i64)
            .map(|row| distribution_item_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_update_subitem_pct(
        &self,
        subitem_id: i64,
        pct: f64,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_subitem_pct(
            &self.db_path,
            subitem_id,
            pct,
            (pct * 100.0).round() as i64,
        )
        .map(|row| distribution_subitem_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_item(
        &self,
        item_id: i64,
        name: String,
        pct: f64,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_item(
            &self.db_path,
            item_id,
            &name,
            pct,
            (pct * 100.0).round() as i64,
        )
        .map(|row| distribution_item_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_item_name(
        &self,
        item_id: i64,
        name: String,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_item_name(&self.db_path, item_id, &name)
            .map(|row| distribution_item_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_update_subitem(
        &self,
        subitem_id: i64,
        name: String,
        pct: f64,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_subitem(
            &self.db_path,
            subitem_id,
            &name,
            pct,
            (pct * 100.0).round() as i64,
        )
        .map(|row| distribution_subitem_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_subitem_name(
        &self,
        subitem_id: i64,
        name: String,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_subitem_name(&self.db_path, subitem_id, &name)
            .map(|row| distribution_subitem_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_update_item_order(
        &self,
        item_id: i64,
        sort_order: i64,
    ) -> Result<(), LedgeraEngineError> {
        distribution_update_item_order(&self.db_path, item_id, sort_order).map_err(storage_error)
    }

    pub fn distribution_update_subitem_order(
        &self,
        subitem_id: i64,
        sort_order: i64,
    ) -> Result<(), LedgeraEngineError> {
        distribution_update_subitem_order(&self.db_path, subitem_id, sort_order)
            .map_err(storage_error)
    }

    pub fn distribution_delete_item(&self, item_id: i64) -> Result<(), LedgeraEngineError> {
        distribution_delete_item(&self.db_path, item_id).map_err(storage_error)
    }

    pub fn distribution_delete_subitem(&self, subitem_id: i64) -> Result<(), LedgeraEngineError> {
        distribution_delete_subitem(&self.db_path, subitem_id).map_err(storage_error)
    }

    pub fn distribution_validate(
        &self,
    ) -> Result<Vec<DistributionValidationDto>, LedgeraEngineError> {
        distribution_validate_structure(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| DistributionValidationDto {
                        level: row.level,
                        message: row.message,
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn distribution_monthly(
        &self,
        month: String,
    ) -> Result<DistributionMonthlyDto, LedgeraEngineError> {
        let (start, end) = distribution_month_bounds(&month)?;
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_monthly_payload(&self.db_path, &month, &start, &end)
            .map(|row| distribution_monthly_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_history(
        &self,
        start_month: String,
        end_month: String,
    ) -> Result<Vec<DistributionMonthlyDto>, LedgeraEngineError> {
        distribution_history_months(&self.db_path, &start_month, &end_month)
            .map_err(storage_error)?
            .into_iter()
            .map(|month| self.distribution_monthly(month))
            .collect()
    }

    pub fn distribution_available_months(&self) -> Result<Vec<String>, LedgeraEngineError> {
        distribution_available_months(&self.db_path).map_err(storage_error)
    }

    pub fn distribution_freeze_closed_months(
        &self,
        cutoff_month: String,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        distribution_freeze_closed_months(&self.db_path, &cutoff_month).map_err(storage_error)
    }

    pub fn distribution_is_month_fixed(&self, month: String) -> Result<bool, LedgeraEngineError> {
        distribution_is_month_fixed(&self.db_path, &month).map_err(storage_error)
    }

    pub fn distribution_is_month_auto_fixed(
        &self,
        month: String,
    ) -> Result<bool, LedgeraEngineError> {
        distribution_is_month_auto_fixed(&self.db_path, &month).map_err(storage_error)
    }

    pub fn distribution_freeze_month(
        &self,
        month: String,
        auto_fixed: bool,
    ) -> Result<DistributionFrozenRowDto, LedgeraEngineError> {
        let distribution = self.distribution_monthly(month.clone())?;
        let mut columns = vec![
            DistributionColumnDto {
                key: "month".to_owned(),
                label: "Month".to_owned(),
                value: month.clone(),
            },
            DistributionColumnDto {
                key: "fixed".to_owned(),
                label: "Fixed".to_owned(),
                value: "Yes".to_owned(),
            },
            DistributionColumnDto {
                key: "net_income".to_owned(),
                label: "Net income".to_owned(),
                value: format_money_minor(distribution.net_income_base.minor),
            },
        ];
        for item in &distribution.items {
            columns.push(DistributionColumnDto {
                key: format!("item_{}", item.id),
                label: item.name.clone(),
                value: format_money_minor(item.amount_base.minor),
            });
            for subitem in &item.subitems {
                columns.push(DistributionColumnDto {
                    key: format!("sub_{}", subitem.id),
                    label: subitem.name.clone(),
                    value: format_money_minor(subitem.amount_base.minor),
                });
            }
        }
        let row = DistributionFrozenRowDto {
            month,
            columns,
            is_negative: distribution.is_negative,
            auto_fixed,
        };
        let headings: Vec<(String, String)> = row
            .columns
            .iter()
            .map(|column| (column.key.clone(), column.label.clone()))
            .collect();
        let values: Vec<(String, String)> = row
            .columns
            .iter()
            .map(|column| (column.key.clone(), column.value.clone()))
            .collect();
        let payload = FrozenDistributionPayload {
            month: row.month.clone(),
            column_order: row
                .columns
                .iter()
                .map(|column| column.key.clone())
                .collect(),
            headings_by_column: headings,
            values_by_column: values,
            is_negative: row.is_negative,
            auto_fixed: row.auto_fixed,
        };
        distribution_write_frozen_row(&self.db_path, &payload).map_err(storage_error)?;
        Ok(row)
    }

    pub fn distribution_unfreeze_month(&self, month: String) -> Result<(), LedgeraEngineError> {
        distribution_unfreeze_month(&self.db_path, &month).map_err(storage_error)
    }

    pub fn distribution_frozen_rows(
        &self,
        start_month: Option<String>,
        end_month: Option<String>,
    ) -> Result<Vec<DistributionFrozenRowDto>, LedgeraEngineError> {
        distribution_frozen_rows(&self.db_path, start_month.as_deref(), end_month.as_deref())
            .map(|rows| rows.into_iter().map(distribution_frozen_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn list_debts(&self) -> Result<Vec<DebtDto>, LedgeraEngineError> {
        let overpaid = debt_overpaid_minor(&self.db_path).map_err(storage_error)?;
        let keys = debt_keys(&self.db_path).map_err(storage_error)?;
        debt_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| {
                        let excess = overpaid
                            .get(&row.id)
                            .map(|minor| minor_money(*minor, &row.currency));
                        DebtDto {
                            overpaid_amount: excess,
                            key: keys.get(&row.id).cloned(),
                            ..debt_to_dto(row)
                        }
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn list_debt_payments(
        &self,
        debt_id: i64,
    ) -> Result<Vec<DebtPaymentDto>, LedgeraEngineError> {
        let currency = debt_currency(&self.db_path, debt_id)?;
        let records = debt_payment_record_keys(&self.db_path).map_err(storage_error)?;
        debt_payment_rows(&self.db_path, Some(debt_id))
            .map(|rows| {
                rows.into_iter()
                    .map(|row| DebtPaymentDto {
                        record_key: records.get(&row.id).cloned(),
                        ..debt_payment_to_dto(row, &currency)
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn create_debt(&self, request: CreateDebtRequest) -> Result<DebtDto, LedgeraEngineError> {
        let payload = DebtCreatePayload {
            kind: request.kind,
            contact_name: request.contact_name,
            wallet_id: request.wallet_id,
            amount: request.amount,
            currency: request.currency,
            created_at: request.created_at,
            note: request.note,
        };
        debt_create(&self.db_path, &payload)
            .map(debt_to_dto)
            .map_err(storage_error)
    }

    pub fn update_debt(&self, request: UpdateDebtRequest) -> Result<DebtDto, LedgeraEngineError> {
        let payload = DebtUpdatePayload {
            debt_id: request.debt_id,
            contact_name: request.contact_name,
            amount: request.amount,
            created_at: request.created_at,
        };
        let row = debt_update(&self.db_path, &payload).map_err(storage_error)?;
        let overpaid = debt_overpaid_minor(&self.db_path).map_err(storage_error)?;
        let excess = overpaid
            .get(&row.id)
            .map(|minor| minor_money(*minor, &row.currency));
        Ok(DebtDto {
            overpaid_amount: excess,
            ..debt_to_dto(row)
        })
    }

    pub fn register_debt_payment(
        &self,
        request: RegisterDebtPaymentRequest,
    ) -> Result<DebtPaymentDto, LedgeraEngineError> {
        let currency = debt_currency(&self.db_path, request.debt_id)?;
        debt_register_payment_validated(&self.db_path, &debt_payment_request_payload(request))
            .map(|row| debt_payment_to_dto(row, &currency))
            .map_err(storage_error)
    }

    pub fn register_debt_write_off(
        &self,
        request: RegisterDebtPaymentRequest,
    ) -> Result<DebtPaymentDto, LedgeraEngineError> {
        let currency = debt_currency(&self.db_path, request.debt_id)?;
        debt_register_write_off_validated(&self.db_path, &debt_payment_request_payload(request))
            .map(|row| debt_payment_to_dto(row, &currency))
            .map_err(storage_error)
    }

    pub fn close_debt(
        &self,
        request: RegisterDebtPaymentRequest,
    ) -> Result<DebtDto, LedgeraEngineError> {
        debt_close_validated(&self.db_path, &debt_payment_request_payload(request))
            .map(debt_to_dto)
            .map_err(storage_error)
    }

    pub fn delete_debt(&self, debt_id: i64) -> Result<bool, LedgeraEngineError> {
        debt_delete(&self.db_path, debt_id)
            .map(|_| true)
            .map_err(storage_error)
    }

    pub fn delete_debt_payment(
        &self,
        payment_id: i64,
        delete_linked_record: bool,
    ) -> Result<DebtDto, LedgeraEngineError> {
        debt_delete_payment(&self.db_path, payment_id, delete_linked_record)
            .map(debt_to_dto)
            .map_err(storage_error)
    }

    pub fn list_mandatory_templates(
        &self,
    ) -> Result<Vec<MandatoryTemplateDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let keys = template_keys(&self.db_path).map_err(storage_error)?;
        let mut payments = template_payment_filters(&self.db_path).map_err(storage_error)?;
        mandatory_expense_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| MandatoryTemplateDto {
                        key: keys.get(&row.id).cloned(),
                        payments_filter: payments.remove(&row.id).map(record_filter_to_dto),
                        ..mandatory_template_to_dto(row, &base)
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn get_mandatory_template(
        &self,
        template_id: i64,
    ) -> Result<Option<MandatoryTemplateDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_expense_row(&self.db_path, template_id)
            .map(|row| row.map(|row| mandatory_template_to_dto(row, &base)))
            .map_err(storage_error)
    }

    pub fn create_mandatory_template(
        &self,
        request: CreateMandatoryTemplateRequest,
    ) -> Result<MandatoryTemplateDto, LedgeraEngineError> {
        let payload = MandatoryTemplateCreatePayload {
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            currency: request.currency,
            category: request.category,
            note: request.note,
            period: request.period,
            date: request.date,
        };
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_template_create(&self.db_path, &payload)
            .map(|row| mandatory_template_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn quote_mandatory_template(
        &self,
        request: MandatoryTemplateQuoteRequest,
    ) -> Result<MandatoryTemplateQuoteDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_template_quote(
            &self.db_path,
            &MandatoryTemplateQuotePayload {
                amount_original: request.amount_original,
                currency: request.currency,
                date: request.date,
                rate: request.rate,
            },
        )
        .map(|quote| MandatoryTemplateQuoteDto {
            rate_at_operation: quote.rate_at_operation,
            amount_base: minor_money(quote.amount_base_minor, &base),
        })
        .map_err(storage_error)
    }

    pub fn update_mandatory_template(
        &self,
        template_id: i64,
        request: UpdateMandatoryTemplateRequest,
    ) -> Result<MandatoryTemplateDto, LedgeraEngineError> {
        let payload = MandatoryTemplateUpdatePayload {
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            amount_base: request.amount_base,
            period: request.period,
            date: request.date,
        };
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_template_update(&self.db_path, template_id, &payload)
            .map(|row| mandatory_template_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn delete_mandatory_template(&self, template_id: i64) -> Result<bool, LedgeraEngineError> {
        mandatory_template_delete(&self.db_path, template_id).map_err(storage_error)
    }

    pub fn delete_all_mandatory_templates(&self) -> Result<i64, LedgeraEngineError> {
        mandatory_template_delete_all(&self.db_path).map_err(storage_error)
    }

    pub fn add_mandatory_to_records(
        &self,
        request: AddMandatoryToRecordsRequest,
    ) -> Result<RecordDto, LedgeraEngineError> {
        let payload = MandatoryAddToRecordsPayload {
            template_id: request.template_id,
            date: request.date,
            wallet_id: request.wallet_id,
        };
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_add_to_records(&self.db_path, &payload)
            .map(|row| record_to_dto(row, &base))
            .map_err(storage_error)
    }

    /// Planned auto-payments up to `today` that are neither booked nor skipped.
    pub fn pending_mandatory_payments(
        &self,
        today: String,
    ) -> Result<MandatoryPendingListDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let list = mandatory_pending_payments(&self.db_path, &today).map_err(storage_error)?;
        Ok(MandatoryPendingListDto {
            payments: list
                .payments
                .into_iter()
                .map(|row| mandatory_pending_to_dto(row, &base))
                .collect(),
            reminded_on: list.reminded_on,
        })
    }

    /// What booking the payments would do: nothing is written.
    pub fn preview_mandatory_payments(
        &self,
        payments: Vec<ConfirmMandatoryPaymentRequest>,
    ) -> Result<Vec<MandatoryConfirmRowDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let rows = mandatory_confirm_preview(&self.db_path, &confirm_payloads(payments))
            .map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|row| mandatory_confirm_row_to_dto(row, &base))
            .collect())
    }

    /// Books the payments that can be booked; the others keep waiting.
    pub fn confirm_mandatory_payments(
        &self,
        payments: Vec<ConfirmMandatoryPaymentRequest>,
    ) -> Result<MandatoryConfirmResultDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let result = mandatory_confirm_payments(&self.db_path, &confirm_payloads(payments))
            .map_err(storage_error)?;
        Ok(MandatoryConfirmResultDto {
            payments: result
                .payments
                .into_iter()
                .map(|row| mandatory_confirm_row_to_dto(row, &base))
                .collect(),
            created_records: result
                .created_records
                .into_iter()
                .map(|row| record_to_dto(row, &base))
                .collect(),
        })
    }

    /// Never offers these dates again, on any device. Returns how many were skipped.
    pub fn skip_mandatory_payments(
        &self,
        payments: Vec<SkipMandatoryPaymentRequest>,
    ) -> Result<i64, LedgeraEngineError> {
        let items: Vec<MandatorySkipPayload> = payments
            .into_iter()
            .map(|item| MandatorySkipPayload {
                template_id: item.template_id,
                planned_date: item.planned_date,
            })
            .collect();
        mandatory_skip_payments(&self.db_path, &items).map_err(storage_error)
    }

    /// Remembers that the list was shown on `date`: it opens by itself once a day.
    pub fn mark_mandatory_reminded(&self, date: String) -> Result<(), LedgeraEngineError> {
        mandatory_mark_reminded(&self.db_path, &date).map_err(storage_error)
    }

    pub fn preview_import_mandatory_csv(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        preview_import_mandatory_csv(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_mandatory_csv(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        import_mandatory_csv(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_mandatory_csv(
        &self,
        path: String,
    ) -> Result<MandatoryExportResultDto, LedgeraEngineError> {
        export_mandatory_csv(&self.db_path, &path)
            .map(mandatory_export_to_dto)
            .map_err(storage_error)
    }

    pub fn preview_import_mandatory_xlsx(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        preview_import_mandatory_xlsx(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_mandatory_xlsx(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        import_mandatory_xlsx(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_mandatory_xlsx(
        &self,
        path: String,
    ) -> Result<MandatoryExportResultDto, LedgeraEngineError> {
        export_mandatory_xlsx(&self.db_path, &path)
            .map(mandatory_export_to_dto)
            .map_err(storage_error)
    }

    pub fn audit_run(&self) -> Result<Vec<AuditFindingDto>, LedgeraEngineError> {
        audit_run_for_date(&self.db_path, &current_local_date_text())
            .map(|findings| findings.into_iter().map(audit_finding_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn wallet_current_balances(&self) -> Result<Vec<WalletBalanceDto>, LedgeraEngineError> {
        wallet_current_balance_rows(&self.db_path)
            .and_then(|rows| current_balances_to_dto(&self.db_path, rows))
            .map_err(storage_error)
    }

    pub fn wallet_balance(
        &self,
        wallet_id: i64,
    ) -> Result<Option<WalletBalanceDto>, LedgeraEngineError> {
        let styles = wallet_list_rows(&self.db_path)
            .map_err(storage_error)?
            .into_iter()
            .map(|wallet| (wallet.id, (wallet.color, wallet.icon)))
            .collect::<std::collections::HashMap<_, _>>();
        wallet_balance_row(&self.db_path, wallet_id)
            .map(|row| row.map(|value| wallet_balance_to_dto(value, &styles)))
            .map_err(storage_error)
    }

    pub fn wallet_balance_series(
        &self,
        days: i64,
    ) -> Result<Vec<WalletBalanceSeriesDto>, LedgeraEngineError> {
        if !(1..=366).contains(&days) {
            return Err(validation_error(
                "Wallet balance series length must be 1..=366 days",
            ));
        }
        wallet_current_balance_series(&self.db_path, current_local_date(), days as u32)
            .map(|rows| rows.into_iter().map(wallet_balance_series_to_dto).collect())
            .map_err(storage_error)
    }
}

/// What the last refresh heard from one provider: its status and its own part of the diagnostic.
fn answer_of_provider(run: Option<&CurrencyRefreshStatusRow>, name: &str) -> (String, String) {
    let never = || ("never".to_owned(), String::new());
    let Some(run) = run else { return never() };
    if run.selected_provider == name {
        return (run.status.clone(), String::new());
    }
    // Those behind the one that answered were not asked.
    let asked = run
        .fallback_chain
        .split(',')
        .take_while(|provider| *provider != run.selected_provider)
        .any(|provider| provider == name);
    if !asked {
        return never();
    }
    let own = format!("{name}: ");
    let diagnostic = run
        .diagnostic
        .split("; ")
        .find_map(|part| part.strip_prefix(&own))
        .unwrap_or_default();
    ("error".to_owned(), diagnostic.to_owned())
}

fn provider_definition_payload(
    request: CurrencyProviderDefinitionRequest,
) -> CurrencyProviderDefinitionPayload {
    CurrencyProviderDefinitionPayload {
        provider_id: request.provider_id,
        display_name: request.display_name,
        endpoint: request.endpoint,
        http_method: request.http_method,
        response_format: request.response_format,
        currency_path: request.currency_path,
        rate_path: request.rate_path,
        effective_date_path: request.effective_date_path,
        aliases_json: request.aliases_json,
        response_base_currency: request.response_base_currency,
        rate_semantics: request.rate_semantics,
        auth_mode: request.auth_mode,
        credential_ref: request.credential_ref,
        request_body: request.request_body,
        timeout_seconds: request.timeout_seconds,
        retry_count: request.retry_count,
        redirect_limit: request.redirect_limit,
    }
}

fn validate_create_request(request: &CreateRecordRequest) -> Result<(), LedgeraEngineError> {
    let record_type = request.record_type.trim().to_lowercase();
    if record_type != "income" && record_type != "expense" {
        return Err(validation_error(
            "Only income and expense records are supported in alpha.4 Operations",
        ));
    }
    if request.date.trim().is_empty() {
        return Err(validation_error("Record date is required"));
    }
    validate_ymd_date(request.date.trim())?;
    if request.wallet_id <= 0 {
        return Err(validation_error("wallet_id must be positive"));
    }
    validate_currency_code(&request.currency)?;
    if request.category.trim().is_empty() {
        return Err(validation_error("Category is required"));
    }
    Ok(())
}

fn validate_update_request(request: &UpdateRecordRequest) -> Result<(), LedgeraEngineError> {
    let record_type = request.record_type.trim().to_lowercase();
    if record_type != "income" && record_type != "expense" {
        return Err(validation_error(
            "Only income and expense records are supported in beta.1 Operations",
        ));
    }
    if request.date.trim().is_empty() {
        return Err(validation_error("Record date is required"));
    }
    validate_ymd_date(request.date.trim())?;
    if request.wallet_id <= 0 {
        return Err(validation_error("wallet_id must be positive"));
    }
    validate_currency_code(&request.currency)?;
    if request.category.trim().is_empty() {
        return Err(validation_error("Category is required"));
    }
    Ok(())
}

fn validate_ymd_date(value: &str) -> Result<(), LedgeraEngineError> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(validation_error("Date must use YYYY-MM-DD format"));
    }
    let year = parse_date_part(value, 0, 4, "year")?;
    let month = parse_date_part(value, 5, 7, "month")?;
    let day = parse_date_part(value, 8, 10, "day")?;
    if !(1..=12).contains(&month) {
        return Err(validation_error("Date month must be between 01 and 12"));
    }
    let max_day = days_in_month(year, month);
    if day < 1 || day > max_day {
        return Err(validation_error(&format!(
            "Date day must be between 01 and {max_day:02}"
        )));
    }
    if (year, month, day) < (1970, 1, 1) {
        return Err(validation_error("Date cannot be earlier than 1970-01-01"));
    }
    if (year, month, day) > current_local_date() {
        return Err(validation_error("Date cannot be in the future"));
    }
    Ok(())
}

fn parse_date_part(
    value: &str,
    start: usize,
    end: usize,
    name: &str,
) -> Result<i32, LedgeraEngineError> {
    let part = &value[start..end];
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(validation_error(&format!(
            "Date {name} must contain digits only"
        )));
    }
    part.parse::<i32>()
        .map_err(|_| validation_error(&format!("Date {name} is invalid")))
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn validate_currency_code(value: &str) -> Result<(), LedgeraEngineError> {
    let currency = value.trim();
    if currency.len() != 3 || !currency.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(validation_error("Currency code must contain 3 letters"));
    }
    Ok(())
}

fn report_to_dto(result: ReportResult) -> ReportResultDto {
    // Report amounts are in the base currency: "fixed" at the operation's rate,
    // "current" revalued at today's rate.
    let base = result.base_currency.clone();
    let base = base.as_str();
    ReportResultDto {
        title: result.title,
        missing_rates: result.missing_rates,
        base_currency: result.base_currency,
        display_currency: result.display_currency,
        filters: ReportFiltersDto {
            wallet_id: result.filters.wallet_id,
            period_start: result.filters.period_start.clone(),
            period_end: result.filters.period_end.clone(),
            category: result.filters.category.clone(),
            tag: result.filters.tag.clone(),
            tag_mode: result.filters.tag_mode.clone(),
            totals_mode: result.filters.totals_mode.clone(),
            group_by_category: result.filters.group_by_category,
            language: result.filters.language.clone(),
            region: result.filters.region.clone(),
        },
        summary: ReportSummaryDto {
            net_worth_fixed: minor_money(result.summary.net_worth_fixed, base),
            net_worth_current: minor_money(result.summary.net_worth_current, base),
            initial_balance: minor_money(result.summary.initial_balance, base),
            records_total_fixed: minor_money(result.summary.records_total_fixed, base),
            records_total_current: minor_money(result.summary.records_total_current, base),
            final_balance_fixed: minor_money(result.summary.final_balance_fixed, base),
            final_balance_current: minor_money(result.summary.final_balance_current, base),
            fx_difference: minor_money(result.summary.fx_difference, base),
            records_count: result.summary.records_count,
            transfers_count: result.summary.transfers_count,
            transfer_net_fixed: minor_money(result.summary.transfer_net_fixed, base),
            transfer_net_current: minor_money(result.summary.transfer_net_current, base),
            balance_label: result.summary.balance_label,
            active_tag: result.summary.active_tag,
        },
        operations: result
            .operations
            .into_iter()
            .map(|row| report_operation_to_dto(row, base))
            .collect(),
        transfers: result
            .transfers
            .into_iter()
            .map(|row| report_transfer_to_dto(row, base))
            .collect(),
        monthly: result
            .monthly
            .into_iter()
            .map(|row| report_monthly_to_dto(row, base))
            .collect(),
        categories: result
            .categories
            .into_iter()
            .map(|row| report_category_to_dto(row, base))
            .collect(),
        tags: result
            .tags
            .into_iter()
            .map(|row| report_tag_to_dto(row, base))
            .collect(),
        debts: result.debts.into_iter().map(report_debt_to_dto).collect(),
    }
}

fn record_filter_from_dto(filter: RecordFilterDto) -> RecordFilterPayload {
    RecordFilterPayload {
        start_date: filter.start_date,
        end_date: filter.end_date,
        wallet_id: filter.wallet_id,
        record_type: filter.record_type,
        category: filter.category,
        tag: filter.tag,
        tag_any_case: filter.tag_any_case,
        without_transfers: filter.without_transfers,
        without_transfer_category: filter.without_transfer_category,
        without_mandatory: filter.without_mandatory,
        template_decision_id: filter.template_decision_id,
    }
}

fn record_filter_to_dto(filter: RecordFilterPayload) -> RecordFilterDto {
    RecordFilterDto {
        start_date: filter.start_date,
        end_date: filter.end_date,
        wallet_id: filter.wallet_id,
        record_type: filter.record_type,
        category: filter.category,
        tag: filter.tag,
        tag_any_case: filter.tag_any_case,
        without_transfers: filter.without_transfers,
        without_transfer_category: filter.without_transfer_category,
        without_mandatory: filter.without_mandatory,
        template_decision_id: filter.template_decision_id,
    }
}

/// Analytics amounts are all in the base currency.
fn analytics_to_dto(result: AnalyticsSnapshot, base: &str) -> AnalyticsSnapshotDto {
    AnalyticsSnapshotDto {
        missing_rates: result.missing_rates,
        capital_missing_rates: result.capital_missing_rates,
        summary: AnalyticsSummaryDto {
            net_worth_base: minor_money(result.summary.net_worth_base, base),
            savings_rate: result.summary.savings_rate,
            burn_rate: minor_money(result.summary.burn_rate, base),
            average_monthly_income: minor_money(result.summary.average_monthly_income, base),
            average_monthly_expenses: minor_money(result.summary.average_monthly_expenses, base),
            year_income: minor_money(result.summary.year_income, base),
            year_expense: minor_money(result.summary.year_expense, base),
        },
        capital: result
            .capital
            .into_iter()
            .map(|row| AnalyticsCapitalPointDto {
                month: row.month,
                balance_base: minor_money(row.balance_base, base),
            })
            .collect(),
        categories: result
            .categories
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        grouped_categories: result
            .grouped_categories
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        tags: result
            .tags
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        infographic_categories: result
            .infographic_categories
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        monthly: result
            .monthly
            .into_iter()
            .map(|row| analytics_monthly_to_dto(row, base))
            .collect(),
        daily: result
            .daily
            .into_iter()
            .map(|row| analytics_daily_to_dto(row, base))
            .collect(),
        infographic_monthly: result
            .infographic_monthly
            .into_iter()
            .map(|row| analytics_monthly_to_dto(row, base))
            .collect(),
        infographic_daily: result
            .infographic_daily
            .into_iter()
            .map(|row| analytics_daily_to_dto(row, base))
            .collect(),
        suggested_categories: result.suggested_categories,
        suggested_tags: result.suggested_tags,
        infographic_months: result.infographic_months,
        infographic_years: result.infographic_years,
    }
}

fn analytics_breakdown_to_dto(row: AnalyticsBreakdownRow, base: &str) -> AnalyticsBreakdownRowDto {
    AnalyticsBreakdownRowDto {
        label: row.label,
        amount_base: minor_money(row.amount_base, base),
        record_count: row.record_count,
        filter: row.filter.map(record_filter_to_dto),
        color: row.color,
        is_other: row.is_other,
        incomplete: row.incomplete,
        details: row
            .details
            .into_iter()
            .map(|detail| AnalyticsBreakdownDetailDto {
                label: detail.label,
                amount_base: minor_money(detail.amount_base, base),
                record_count: detail.record_count,
                filter: detail.filter.map(record_filter_to_dto),
            })
            .collect(),
    }
}

fn analytics_daily_to_dto(
    row: ledgera_engine_storage::AnalyticsDailyRow,
    base: &str,
) -> AnalyticsDailyRowDto {
    AnalyticsDailyRowDto {
        day: row.day,
        income_base: minor_money(row.income_base, base),
        expenses_base: minor_money(row.expenses_base, base),
        income_filter: row.income_filter.map(record_filter_to_dto),
        expenses_filter: row.expenses_filter.map(record_filter_to_dto),
    }
}

fn analytics_monthly_to_dto(
    row: ledgera_engine_storage::AnalyticsMonthlyRow,
    base: &str,
) -> AnalyticsMonthlyRowDto {
    AnalyticsMonthlyRowDto {
        month: row.month,
        income_base: minor_money(row.income_base, base),
        expenses_base: minor_money(row.expenses_base, base),
        cashflow_base: minor_money(row.cashflow_base, base),
        savings_rate: row.savings_rate,
        income_filter: row.income_filter.map(record_filter_to_dto),
        expenses_filter: row.expenses_filter.map(record_filter_to_dto),
        cashflow_filter: row.cashflow_filter.map(record_filter_to_dto),
    }
}

fn report_pdf_theme_from_dto(theme: ReportPdfThemeDto) -> ReportPdfTheme {
    ReportPdfTheme {
        primary: theme.primary,
        on_primary: theme.on_primary,
        primary_container: theme.primary_container,
        on_primary_container: theme.on_primary_container,
        surface: theme.surface,
        surface_variant: theme.surface_variant,
        on_surface: theme.on_surface,
        on_surface_variant: theme.on_surface_variant,
        outline: theme.outline,
        outline_variant: theme.outline_variant,
        income: theme.income,
        expense: theme.expense,
    }
}

fn report_filters_from_dto(filters: ReportFiltersDto) -> ReportFilters {
    ReportFilters {
        wallet_id: filters.wallet_id,
        period_start: filters.period_start,
        period_end: filters.period_end,
        category: filters.category,
        tag: filters.tag,
        tag_mode: filters.tag_mode,
        totals_mode: filters.totals_mode,
        group_by_category: filters.group_by_category,
        language: filters.language,
        region: filters.region,
    }
}

fn report_export_to_dto(result: ReportExportResult) -> ReportExportResultDto {
    ReportExportResultDto {
        exported_rows: result.exported_rows,
        path: result.path,
    }
}

fn report_operation_to_dto(row: ReportOperationRow, base: &str) -> ReportOperationRowDto {
    ReportOperationRowDto {
        date: row.date,
        type_label: row.type_label,
        kind: row.kind,
        category: row.category,
        tags_text: row.tags_text,
        amount_base: minor_money(row.amount_base, base),
        amount_current: minor_money(row.amount_current, base),
        note: row.note,
        incomplete: row.incomplete,
    }
}

fn report_transfer_to_dto(row: ReportTransferRow, base: &str) -> ReportTransferRowDto {
    ReportTransferRowDto {
        transfer_id: row.transfer_id,
        date: row.date,
        from_wallet_id: row.from_wallet_id,
        from_wallet_name: row.from_wallet_name,
        to_wallet_id: row.to_wallet_id,
        to_wallet_name: row.to_wallet_name,
        source_amount: minor_money(row.source_amount, &row.source_currency),
        source_currency: row.source_currency,
        target_amount: minor_money(row.target_amount, &row.target_currency),
        target_currency: row.target_currency,
        historical_rate: row.historical_rate,
        source_amount_base: minor_money(row.source_amount_base, base),
        target_amount_base: minor_money(row.target_amount_base, base),
        source_amount_current: minor_money(row.source_amount_current, base),
        target_amount_current: minor_money(row.target_amount_current, base),
        commission_amount: minor_money(row.commission_amount, &row.commission_currency),
        commission_currency: row.commission_currency,
        commission_amount_base: minor_money(row.commission_amount_base, base),
        commission_amount_current: minor_money(row.commission_amount_current, base),
        tags_text: row.tags_text,
        note: row.note,
        integrity_status: row.integrity_status,
        integrity_message: row.integrity_message,
        source_incomplete: row.source_incomplete,
        target_incomplete: row.target_incomplete,
    }
}

fn report_monthly_to_dto(row: ReportMonthlyRow, base: &str) -> ReportMonthlyRowDto {
    ReportMonthlyRowDto {
        month: row.month,
        income: minor_money(row.income, base),
        expenses: minor_money(row.expenses, base),
        income_current: minor_money(row.income_current, base),
        expenses_current: minor_money(row.expenses_current, base),
        income_incomplete: row.income_incomplete,
        expenses_incomplete: row.expenses_incomplete,
    }
}

fn report_category_to_dto(row: ReportCategoryRow, base: &str) -> ReportCategoryRowDto {
    ReportCategoryRowDto {
        category: row.category,
        operations_count: row.operations_count,
        total_base: minor_money(row.total_base, base),
        total_current: minor_money(row.total_current, base),
        incomplete: row.incomplete,
    }
}

fn report_tag_to_dto(row: ReportTagRow, base: &str) -> ReportTagRowDto {
    ReportTagRowDto {
        tag: row.tag,
        operations_count: row.operations_count,
        total_base: minor_money(row.total_base, base),
        total_current: minor_money(row.total_current, base),
        incomplete: row.incomplete,
    }
}

fn report_debt_to_dto(row: ReportDebtRow) -> ReportDebtRowDto {
    ReportDebtRowDto {
        contact_name: row.contact_name,
        kind: row.kind,
        status: row.status,
        created_at: row.created_at,
        closed_at: row.closed_at,
        total_amount: minor_money(row.total_amount, &row.currency),
        remaining_amount: minor_money(row.remaining_amount, &row.currency),
        settled_amount: minor_money(row.settled_amount, &row.currency),
        currency: row.currency,
        progress_percent: row.progress_percent,
    }
}

fn record_to_dto(row: RecordRow, base: &str) -> RecordDto {
    RecordDto {
        id: row.id,
        record_type: row.record_type,
        date: row.date,
        wallet_id: row.wallet_id,
        transfer_id: row.transfer_id,
        related_debt_id: row.related_debt_id,
        amount_original: minor_money(row.amount_original, &row.currency),
        rate_at_operation: format_rate(row.rate_at_operation),
        amount_base: minor_money(row.amount_base, base),
        currency: row.currency,
        category: row.category,
        note: row.note,
        tags: row.tags,
        key: None,
        debt_key: None,
        template_key: None,
    }
}

fn wallet_to_dto(row: WalletRow) -> WalletDto {
    WalletDto {
        id: row.id,
        name: row.name,
        initial_balance: minor_money(row.initial_balance, &row.currency),
        currency: row.currency,
        system: row.system,
        allow_negative: row.allow_negative,
        is_active: row.is_active,
        color: row.color,
        icon: row.icon,
    }
}

fn currency_rate_to_dto(row: CurrencyRateRow) -> CurrencyRateDto {
    CurrencyRateDto {
        id: row.id,
        base_currency: row.base_currency,
        currency: row.currency,
        rate: row.rate_text,
        effective_date: row.effective_date,
        source: row.source,
        created_at: row.created_at,
    }
}

fn currency_refresh_result_to_dto(row: CurrencyRefreshResultRow) -> CurrencyRefreshResultDto {
    CurrencyRefreshResultDto {
        refresh_id: row.refresh_id,
        status: row.status,
        selected_provider: row.selected_provider,
        rates_count: row.rates_count,
        effective_date: row.effective_date,
        fetched_at: row.fetched_at,
        fallback_chain: row.fallback_chain,
        diagnostic: row.diagnostic,
        stale: row.stale,
    }
}

fn currency_refresh_status_to_dto(row: CurrencyRefreshStatusRow) -> CurrencyRefreshStatusDto {
    CurrencyRefreshStatusDto {
        refresh_id: row.refresh_id,
        backend: row.backend,
        requested_provider: row.requested_provider,
        selected_provider: row.selected_provider,
        status: row.status,
        effective_date: row.effective_date,
        fetched_at: row.fetched_at,
        fallback_chain: row.fallback_chain,
        diagnostic: row.diagnostic,
    }
}

fn currency_rate_snapshot_to_dto(row: CurrencyRateSnapshotRow) -> CurrencyRateSnapshotDto {
    CurrencyRateSnapshotDto {
        id: row.id,
        refresh_id: row.refresh_id,
        provider: row.provider,
        base_currency: row.base_currency,
        currency: row.currency,
        rate: row.rate_text,
        effective_date: row.effective_date,
        fetched_at: row.fetched_at,
        status: row.status,
        diagnostic: row.diagnostic,
    }
}

fn currency_provider_definition_to_dto(
    row: CurrencyProviderDefinitionRow,
) -> CurrencyProviderDefinitionDto {
    CurrencyProviderDefinitionDto {
        provider_id: row.provider_id,
        display_name: row.display_name,
        endpoint: row.endpoint,
        http_method: row.http_method,
        response_format: row.response_format,
        currency_path: row.currency_path,
        rate_path: row.rate_path,
        effective_date_path: row.effective_date_path,
        aliases_json: row.aliases_json,
        response_base_currency: row.response_base_currency,
        rate_semantics: row.rate_semantics,
        auth_mode: row.auth_mode,
        credential_ref: row.credential_ref,
        request_body: row.request_body,
        timeout_seconds: row.timeout_seconds,
        retry_count: row.retry_count,
        redirect_limit: row.redirect_limit,
        schema_version: row.schema_version,
        active: row.active,
        tested_at: row.tested_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn currency_provider_setting_to_dto(row: CurrencyProviderSettingRow) -> CurrencyProviderSettingDto {
    CurrencyProviderSettingDto {
        provider_id: row.provider_id,
        mode: row.mode,
        primary_enabled: row.primary_enabled,
        fallback_enabled: row.fallback_enabled,
        credential_status: row.credential_status,
        last_status: row.last_status,
        last_diagnostic: row.last_diagnostic,
        last_checked_at: row.last_checked_at,
    }
}

fn currency_provider_test_result_to_dto(
    row: CurrencyProviderTestResultRow,
) -> CurrencyProviderTestResultDto {
    CurrencyProviderTestResultDto {
        provider_id: row.provider_id,
        status: row.status,
        rates_count: row.rates_count,
        effective_date: row.effective_date,
        diagnostic: row.diagnostic,
        activated: row.activated,
    }
}

fn currency_transfer_to_dto(row: CurrencyTransferRow) -> CurrencyTransferDto {
    CurrencyTransferDto {
        id: row.id,
        from_wallet_id: row.from_wallet_id,
        to_wallet_id: row.to_wallet_id,
        date: row.date,
        source_amount: minor_money(row.source_amount, &row.source_currency),
        source_currency: row.source_currency,
        target_amount: minor_money(row.target_amount, &row.target_currency),
        target_currency: row.target_currency,
        conversion_rate: row.conversion_rate,
        note: row.note,
    }
}

fn currency_transfer_quote_to_dto(row: CurrencyTransferQuoteRow) -> CurrencyTransferQuoteDto {
    CurrencyTransferQuoteDto {
        source_amount: minor_money(row.source_amount, &row.source_currency),
        source_currency: row.source_currency,
        target_amount: minor_money(row.target_amount, &row.target_currency),
        target_currency: row.target_currency,
        conversion_rate: row.conversion_rate,
        source_rate: row.source_rate,
        target_rate: row.target_rate,
    }
}

fn wallet_balance_series_to_dto(row: WalletBalanceSeriesRow) -> WalletBalanceSeriesDto {
    let start_date = row
        .points
        .first()
        .map(|point| point.0.clone())
        .unwrap_or_default();
    let end_date = row
        .points
        .last()
        .map(|point| point.0.clone())
        .unwrap_or_default();
    let change = match (row.points.first(), row.points.last()) {
        (Some(first), Some(last)) => Some(MoneyDto {
            minor: last.1 - first.1,
            currency: row.currency.clone(),
        }),
        _ => None,
    };
    WalletBalanceSeriesDto {
        wallet_id: row.wallet_id,
        currency: row.currency,
        start_date,
        end_date,
        // Chart coordinates, not displayed amounts.
        balances: row
            .points
            .into_iter()
            .map(|point| minor_to_money_value(point.1))
            .collect(),
        change,
    }
}

fn wallet_balance_to_dto(
    row: WalletBalanceRow,
    styles: &std::collections::HashMap<i64, (String, String)>,
) -> WalletBalanceDto {
    let (color, icon) = styles
        .get(&row.0)
        .cloned()
        .unwrap_or_else(|| ("#2acbb9".to_owned(), "wallet".to_owned()));
    WalletBalanceDto {
        wallet_id: row.0,
        name: row.1,
        balance: minor_money(row.3 + row.4, &row.2),
        currency: row.2,
        missing_rates: Vec::new(),
        own_balance: None,
        color,
        icon,
    }
}

fn operation_delete_to_dto(result: OperationDeleteResult) -> OperationDeleteResultDto {
    OperationDeleteResultDto {
        deleted_records: result.deleted_records,
        deleted_transfers: result.deleted_transfers,
        deleted_debt_linked_records: result.deleted_debt_linked_records,
        skipped_records: result.skipped_records,
    }
}

fn operation_import_to_dto(result: OperationImportResult) -> OperationImportResultDto {
    OperationImportResultDto {
        imported: result.imported,
        skipped: result.skipped,
        errors: result.errors,
        dry_run: result.dry_run,
        blocking_errors: result.blocking_errors,
    }
}

fn operation_export_to_dto(result: OperationExportResult) -> OperationExportResultDto {
    OperationExportResultDto {
        exported_rows: result.exported_rows,
        path: result.path,
    }
}

fn mandatory_import_to_dto(result: MandatoryImportResult) -> MandatoryImportResultDto {
    MandatoryImportResultDto {
        imported: result.imported,
        skipped: result.skipped,
        errors: result.errors,
        dry_run: result.dry_run,
        blocking_errors: result.blocking_errors,
    }
}

fn mandatory_export_to_dto(result: MandatoryExportResult) -> MandatoryExportResultDto {
    MandatoryExportResultDto {
        exported_rows: result.exported_rows,
        path: result.path,
    }
}

fn audit_finding_to_dto(row: AuditFindingRow) -> AuditFindingDto {
    AuditFindingDto {
        check: row.check,
        severity: row.severity,
        message: row.message,
        entity: row.detail,
    }
}

fn mandatory_template_to_dto(row: MandatoryExpenseRow, base: &str) -> MandatoryTemplateDto {
    MandatoryTemplateDto {
        id: row.id,
        wallet_id: row.wallet_id,
        amount_original: minor_money(row.amount_original, &row.currency),
        rate_at_operation: format_rate(row.rate_at_operation),
        amount_base: minor_money(row.amount_base, base),
        currency: row.currency,
        category: row.category,
        note: row.note,
        period: row.period,
        date: row.date,
        auto_pay: row.auto_pay,
        key: None,
        payments_filter: None,
    }
}

fn mandatory_pending_to_dto(row: MandatoryPendingRow, base: &str) -> MandatoryPendingDto {
    MandatoryPendingDto {
        template_id: row.template_id,
        planned_date: row.planned_date,
        wallet_id: row.wallet_id,
        amount_original: minor_money(row.amount_original, &row.currency),
        amount_base: minor_money(row.amount_base, base),
        category: row.category,
        note: row.note,
        period: row.period,
        similar_record: row.similar_record.map(|record| SimilarRecordDto {
            id: record.id,
            date: record.date,
            category: record.category,
        }),
    }
}

fn confirm_payloads(
    payments: Vec<ConfirmMandatoryPaymentRequest>,
) -> Vec<MandatoryConfirmPayload> {
    payments
        .into_iter()
        .map(|item| MandatoryConfirmPayload {
            template_id: item.template_id,
            planned_date: item.planned_date,
            date: item.date,
            wallet_id: item.wallet_id,
            amount_original: item.amount_original,
        })
        .collect()
}

fn mandatory_confirm_row_to_dto(row: MandatoryConfirmRow, base: &str) -> MandatoryConfirmRowDto {
    MandatoryConfirmRowDto {
        template_id: row.template_id,
        planned_date: row.planned_date,
        state: match row.state {
            MandatoryConfirmState::Ready => MandatoryConfirmStateDto::Ready,
            MandatoryConfirmState::InsufficientFunds => MandatoryConfirmStateDto::InsufficientFunds,
            MandatoryConfirmState::WalletUnavailable => MandatoryConfirmStateDto::WalletUnavailable,
            MandatoryConfirmState::InvalidDate => MandatoryConfirmStateDto::InvalidDate,
            MandatoryConfirmState::InvalidAmount => MandatoryConfirmStateDto::InvalidAmount,
            MandatoryConfirmState::NoRate => MandatoryConfirmStateDto::NoRate,
            MandatoryConfirmState::AlreadyDecided => MandatoryConfirmStateDto::AlreadyDecided,
        },
        amount_base: minor_money(row.amount_base, base),
        balance_after: row
            .balance_after
            .map(|balance| minor_money(balance, &row.wallet_currency)),
    }
}

fn transfer_to_dto(row: TransferRow, base: &str) -> TransferDto {
    TransferDto {
        id: row.id,
        from_wallet_id: row.from_wallet_id,
        to_wallet_id: row.to_wallet_id,
        date: row.date,
        amount_original: minor_money(row.amount_original, &row.currency),
        rate_at_operation: format_rate(row.rate_at_operation),
        amount_base: minor_money(row.amount_base, base),
        currency: row.currency,
        note: row.note,
    }
}

fn budget_to_dto(row: BudgetPayload, base: &str) -> BudgetDto {
    BudgetDto {
        id: row.id,
        category: row.category,
        scope_type: row.scope_type,
        scope_value: row.scope_value,
        start_date: row.start_date,
        end_date: row.end_date,
        limit_base: minor_money(row.limit_base_minor, base),
        include_mandatory: row.include_mandatory,
    }
}

fn budget_result_to_dto(row: BudgetResultPayload, base: &str) -> BudgetResultDto {
    BudgetResultDto {
        budget: budget_to_dto(row.budget, base),
        spent_base: minor_money(row.spent_minor, base),
        spent_filter: row.spent_filter.map(record_filter_to_dto),
        remaining_base: minor_money(row.remaining_base, base),
        usage_pct: row.usage_pct,
        time_pct: row.time_pct,
        status: row.status,
        pace_status: row.pace_status,
        forecast_remaining_base: row
            .forecast_remaining_base
            .map(|value| minor_money(value, base)),
        forecast_delta_base: row
            .forecast_delta_base
            .map(|value| minor_money(value, base)),
        forecast_days_left: row.forecast_days_left,
        forecast_status_key: row.forecast_status_key,
        forecast_status_params: row.forecast_status_params,
    }
}

fn full_backup_result_to_dto(row: ledgera_engine_storage::FullBackupResult) -> FullBackupResultDto {
    FullBackupResultDto {
        path: row.path,
        imported_rows: row.imported_rows,
        record_rows: row.record_rows,
        budget_rows: row.budget_rows,
        distribution_rows: row.distribution_rows,
        asset_rows: row.asset_rows,
        asset_snapshot_rows: row.asset_snapshot_rows,
        goal_rows: row.goal_rows,
        currency_rate_rows: row.currency_rate_rows,
        checksum: row.checksum,
        synced_devices: 0,
    }
}

fn asset_to_dto(row: AssetPayload) -> AssetDto {
    AssetDto {
        id: row.id,
        name: row.name,
        category: row.category,
        current_value: minor_money(row.current_value_minor, &row.currency),
        currency: row.currency,
        is_active: row.is_active,
        created_at: row.created_at,
        note: row.note,
        current_snapshot_date: row.current_snapshot_date,
    }
}

fn goal_money(money: GoalMoneyDto) -> GoalMoney {
    GoalMoney {
        wallet_ids: money.wallet_ids,
        asset_ids: money.asset_ids,
    }
}

fn goal_draft<'a>(request: &'a GoalRequestDto, money: Option<&'a GoalMoney>) -> GoalDraft<'a> {
    GoalDraft {
        title: &request.title,
        target_amount: &request.target_amount,
        currency: &request.currency,
        target_date: request.target_date.as_deref(),
        note: &request.note,
        money,
    }
}

fn goal_to_dto(row: GoalPayload) -> GoalDto {
    GoalDto {
        money: row.money.map(|money| GoalMoneyDto {
            wallet_ids: money.wallet_ids,
            asset_ids: money.asset_ids,
        }),
        id: row.id,
        title: row.title,
        target_amount: minor_money(row.target_amount_minor, &row.currency),
        current_amount: minor_money(row.current_amount_minor, &row.currency),
        asset_ids: row.asset_ids,
        currency: row.currency,
        target_date: row.target_date,
        is_completed: row.is_completed,
        created_at: row.created_at,
        note: row.note,
    }
}

fn current_balances_to_dto(
    db_path: &str,
    rows: Vec<WalletCurrentBalanceRow>,
) -> Result<Vec<WalletBalanceDto>, String> {
    let styles = wallet_list_rows(db_path)?
        .into_iter()
        .map(|wallet| (wallet.id, (wallet.color, wallet.icon)))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(rows
        .into_iter()
        .map(|row| WalletBalanceDto {
            missing_rates: row.missing_rates,
            own_balance: row
                .own_balance
                .map(|(currency, minor)| minor_money(minor, &currency)),
            ..wallet_balance_to_dto(
                (row.wallet_id, row.name, row.currency, row.balance, 0),
                &styles,
            )
        })
        .collect())
}

fn dashboard_to_dto(row: DashboardPayload, wallets: Vec<WalletBalanceDto>) -> DashboardDto {
    DashboardDto {
        wallets,
        missing_rates: row.missing_rates,
        net_worth: minor_money(row.net_worth_base, &row.base_currency),
        total_assets: minor_money(row.total_assets_base, &row.base_currency),
        active_asset_count: row.active_asset_count,
        total_asset_count: row.total_asset_count,
        completed_goal_count: row.completed_goal_count,
        total_goal_count: row.total_goal_count,
        capital: row
            .capital
            .into_iter()
            .map(|point| CapitalPointDto {
                month: point.month,
                balance_base: minor_money(point.balance_base, &row.base_currency),
            })
            .collect(),
        asset_breakdown: row
            .asset_breakdown
            .into_iter()
            .map(|item| AssetBreakdownDto {
                label: item.label,
                amount_base: minor_money(item.amount_base, &row.base_currency),
                asset_count: item.asset_count,
                color: item.color,
            })
            .collect(),
        assets: row.assets.into_iter().map(asset_to_dto).collect(),
        goals: row.goals.into_iter().map(goal_to_dto).collect(),
        base_currency: row.base_currency,
    }
}

fn distribution_month_bounds(month: &str) -> Result<(String, String), LedgeraEngineError> {
    let parts: Vec<&str> = month.split('-').collect();
    if parts.len() != 2 || parts[0].len() != 4 || parts[1].len() != 2 {
        return Err(validation_error("Distribution month must use YYYY-MM"));
    }
    let year = parts[0]
        .parse::<i32>()
        .map_err(|_| validation_error("Distribution month must use YYYY-MM"))?;
    let month_number = parts[1]
        .parse::<u32>()
        .map_err(|_| validation_error("Distribution month must use YYYY-MM"))?;
    if !(1..=12).contains(&month_number) {
        return Err(validation_error("Distribution month must use YYYY-MM"));
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    Ok((
        format!("{year:04}-{month_number:02}-01"),
        format!(
            "{year:04}-{month_number:02}-{:02}",
            days[(month_number - 1) as usize]
        ),
    ))
}

fn distribution_subitem_to_dto(
    row: DistributionSubitemPayload,
    base: &str,
) -> DistributionSubitemDto {
    DistributionSubitemDto {
        id: row.id,
        item_id: row.item_id,
        name: row.name,
        sort_order: row.sort_order,
        pct: row.pct,
        pct_minor: row.pct_minor,
        is_active: row.is_active,
        amount_base: minor_money(row.amount_minor, base),
    }
}

fn distribution_item_to_dto(row: DistributionItemPayload, base: &str) -> DistributionItemDto {
    DistributionItemDto {
        id: row.id,
        name: row.name,
        group_name: row.group_name,
        sort_order: row.sort_order,
        pct: row.pct,
        pct_minor: row.pct_minor,
        is_active: row.is_active,
        amount_base: minor_money(row.amount_minor, base),
        subitems: row
            .subitems
            .into_iter()
            .map(|subitem| distribution_subitem_to_dto(subitem, base))
            .collect(),
    }
}

fn distribution_monthly_to_dto(
    row: DistributionMonthlyPayload,
    base: &str,
) -> DistributionMonthlyDto {
    DistributionMonthlyDto {
        month: row.month,
        net_income_base: minor_money(row.net_income_minor, base),
        is_negative: row.is_negative,
        items: row
            .items
            .into_iter()
            .map(|item| distribution_item_to_dto(item, base))
            .collect(),
    }
}

fn distribution_frozen_to_dto(row: FrozenDistributionPayload) -> DistributionFrozenRowDto {
    let labels = row
        .headings_by_column
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    let values = row
        .values_by_column
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    DistributionFrozenRowDto {
        month: row.month,
        columns: row
            .column_order
            .into_iter()
            .map(|key| DistributionColumnDto {
                label: labels.get(&key).cloned().unwrap_or_else(|| key.clone()),
                value: values.get(&key).cloned().unwrap_or_else(|| "-".to_owned()),
                key,
            })
            .collect(),
        is_negative: row.is_negative,
        auto_fixed: row.auto_fixed,
    }
}

fn debt_to_dto(row: DebtPayload) -> DebtDto {
    DebtDto {
        id: row.id,
        contact_name: row.contact_name,
        kind: row.kind,
        total_amount: minor_money(row.total_amount_minor, &row.currency),
        remaining_amount: minor_money(row.remaining_amount_minor, &row.currency),
        currency: row.currency,
        interest_rate: format_rate(row.interest_rate),
        status: row.status,
        created_at: row.created_at,
        closed_at: row.closed_at,
        overpaid_amount: None,
        key: None,
    }
}

/// A debt's payments are in the debt's currency; an unknown debt has no payments to label.
fn debt_currency(db_path: &str, debt_id: i64) -> Result<String, LedgeraEngineError> {
    Ok(debt_rows(db_path)
        .map_err(storage_error)?
        .into_iter()
        .find(|debt| debt.id == debt_id)
        .map(|debt| debt.currency)
        .unwrap_or_default())
}

fn debt_payment_to_dto(row: DebtPaymentPayload, currency: &str) -> DebtPaymentDto {
    DebtPaymentDto {
        id: row.id,
        debt_id: row.debt_id,
        record_id: row.record_id,
        operation_type: row.operation_type,
        principal_paid: minor_money(row.principal_paid_minor, currency),
        is_write_off: row.is_write_off,
        payment_date: row.payment_date,
        record_key: None,
    }
}

fn debt_payment_request_payload(request: RegisterDebtPaymentRequest) -> DebtPaymentRequestPayload {
    DebtPaymentRequestPayload {
        debt_id: request.debt_id,
        wallet_id: request.wallet_id,
        amount: request.amount,
        payment_date: request.payment_date,
        note: request.note,
    }
}

fn budget_limit_values(text: &str) -> Result<(f64, i64), LedgeraEngineError> {
    let minor = to_minor_units(text).map_err(|error| validation_error(&error))?;
    Ok((minor_to_money_value(minor), minor))
}

fn format_money_minor(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let abs = value.abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// Money for the bridge from a storage amount in minor units.
fn minor_money(minor: i64, currency: &str) -> MoneyDto {
    MoneyDto {
        minor,
        currency: currency.to_owned(),
    }
}

fn format_rate(value: f64) -> String {
    format!("{value:.6}")
}

fn current_local_date_text() -> String {
    let (year, month, day) = current_local_date();
    format!("{year:04}-{month:02}-{day:02}")
}

fn storage_error(message: String) -> LedgeraEngineError {
    LedgeraEngineError::Storage { message }
}

fn validation_error(message: &str) -> LedgeraEngineError {
    LedgeraEngineError::Validation {
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl LedgeraEngine {
        fn new(db_path: String) -> Self {
            Self::open(db_path).unwrap()
        }
    }
    use rusqlite::Connection;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// A number no other test of this run gets. The clock alone is not enough: on
    /// Windows two tests that start together read the same time.
    fn unique_number() -> String {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("{nanos}_{next}")
    }

    fn money_text(value: &MoneyDto) -> String {
        format_money_minor(value.minor)
    }

    fn money_of(minor: i64, currency: &str) -> MoneyDto {
        MoneyDto {
            minor,
            currency: currency.to_owned(),
        }
    }

    fn fixture_db() -> String {
        let unique = unique_number();
        let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_{unique}.db"));
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE wallets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                currency TEXT NOT NULL,
                initial_balance REAL NOT NULL DEFAULT 0,
                initial_balance_minor INTEGER DEFAULT NULL,
                system INTEGER NOT NULL DEFAULT 0,
                allow_negative INTEGER NOT NULL DEFAULT 0,
                is_active INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE records (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                type TEXT NOT NULL,
                date TEXT NOT NULL,
                wallet_id INTEGER NOT NULL,
                transfer_id INTEGER,
                related_debt_id INTEGER DEFAULT NULL,
                amount_original REAL NOT NULL,
                amount_original_minor INTEGER DEFAULT NULL,
                currency TEXT NOT NULL,
                rate_at_operation REAL NOT NULL,
                rate_at_operation_text TEXT DEFAULT NULL,
                amount_base REAL NOT NULL,
                amount_base_minor INTEGER DEFAULT NULL,
                category TEXT NOT NULL,
                note TEXT NOT NULL DEFAULT '',
                period TEXT,
                FOREIGN KEY(wallet_id) REFERENCES wallets(id)
            );
            CREATE TABLE transfers (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                from_wallet_id INTEGER NOT NULL,
                to_wallet_id INTEGER NOT NULL,
                date TEXT NOT NULL,
                amount_original REAL NOT NULL,
                amount_original_minor INTEGER DEFAULT NULL,
                currency TEXT NOT NULL,
                rate_at_operation REAL NOT NULL,
                rate_at_operation_text TEXT DEFAULT NULL,
                amount_base REAL NOT NULL,
                amount_base_minor INTEGER DEFAULT NULL,
                note TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE mandatory_expenses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                wallet_id INTEGER NOT NULL,
                amount_original REAL NOT NULL,
                amount_original_minor INTEGER DEFAULT NULL,
                currency TEXT NOT NULL,
                rate_at_operation REAL NOT NULL,
                rate_at_operation_text TEXT DEFAULT NULL,
                amount_base REAL NOT NULL,
                amount_base_minor INTEGER DEFAULT NULL,
                category TEXT NOT NULL,
                note TEXT NOT NULL DEFAULT '',
                period TEXT DEFAULT NULL,
                date TEXT DEFAULT NULL,
                auto_pay INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE tags (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                color TEXT NOT NULL DEFAULT '',
                usage_count INTEGER NOT NULL DEFAULT 0,
                last_used_at TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE record_tags (
                record_id INTEGER NOT NULL,
                tag_id INTEGER NOT NULL,
                PRIMARY KEY(record_id, tag_id)
            );
            CREATE TABLE debts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                contact_name TEXT NOT NULL,
                kind TEXT NOT NULL,
                total_amount_minor INTEGER NOT NULL,
                remaining_amount_minor INTEGER NOT NULL,
                currency TEXT NOT NULL,
                interest_rate REAL NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL,
                closed_at TEXT
            );
            CREATE TABLE debt_payments (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                debt_id INTEGER NOT NULL,
                record_id INTEGER,
                operation_type TEXT NOT NULL,
                principal_paid_minor INTEGER NOT NULL,
                is_write_off INTEGER NOT NULL DEFAULT 0,
                payment_date TEXT NOT NULL
            );
            CREATE TABLE budgets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                category TEXT NOT NULL,
                start_date TEXT NOT NULL,
                end_date TEXT NOT NULL,
                limit_base REAL NOT NULL,
                limit_base_minor INTEGER NOT NULL,
                include_mandatory INTEGER NOT NULL DEFAULT 0,
                scope_type TEXT NOT NULL DEFAULT 'category',
                scope_value TEXT NOT NULL DEFAULT ''
            );
            INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, is_active)
            VALUES (1, 'Main', 'KZT', 100.0, 10000, 1);
            INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, is_active)
            VALUES (2, 'Savings', 'KZT', 0.0, 0, 1);
            ",
        )
        .unwrap();
        path.to_string_lossy().to_string()
    }

    fn audit_fixture_db() -> String {
        let unique = unique_number();
        let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_audit_{unique}.db"));
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE wallets (id INTEGER PRIMARY KEY, system INTEGER NOT NULL, is_active INTEGER NOT NULL DEFAULT 1);
            CREATE TABLE transfers (
                id INTEGER PRIMARY KEY, from_wallet_id INTEGER, to_wallet_id INTEGER, date TEXT,
                amount_original REAL, currency TEXT, rate_at_operation REAL, amount_base REAL
            );
            CREATE TABLE records (
                id INTEGER PRIMARY KEY, type TEXT, date TEXT, wallet_id INTEGER, transfer_id INTEGER,
                related_debt_id INTEGER, amount_original REAL, currency TEXT,
                rate_at_operation REAL, amount_base REAL, category TEXT
            );
            CREATE TABLE mandatory_expenses (
                id INTEGER PRIMARY KEY, amount_original REAL, amount_base REAL, date TEXT, auto_pay INTEGER
            );
            CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT, usage_count INTEGER);
            CREATE TABLE record_tags (record_id INTEGER, tag_id INTEGER);
            CREATE TABLE debts (
                id INTEGER PRIMARY KEY, total_amount_minor INTEGER, remaining_amount_minor INTEGER, status TEXT
            );
            CREATE TABLE debt_payments (
                id INTEGER PRIMARY KEY, debt_id INTEGER, record_id INTEGER, operation_type TEXT,
                principal_paid_minor INTEGER, is_write_off INTEGER
            );
            CREATE TABLE assets (
                id INTEGER PRIMARY KEY, name TEXT, category TEXT, currency TEXT, is_active INTEGER, created_at TEXT
            );
            CREATE TABLE asset_snapshots (
                id INTEGER PRIMARY KEY, asset_id INTEGER, snapshot_date TEXT, value_minor INTEGER, currency TEXT
            );
            CREATE TABLE goals (
                id INTEGER PRIMARY KEY, title TEXT, target_amount_minor INTEGER, currency TEXT,
                target_date TEXT, is_completed INTEGER, created_at TEXT
            );
            INSERT INTO wallets (id, system) VALUES (1, 1), (2, 0);
            INSERT INTO transfers VALUES (1, 1, 2, '2026-03-04', 100.0, 'KZT', 1.0, 100.0);
            INSERT INTO records VALUES
                (1, 'income', '2026-03-02', 1, NULL, NULL, 200.0, 'KZT', 1.0, 200.0, 'Salary'),
                (2, 'expense', '2026-03-03', 1, NULL, NULL, 50.0, 'KZT', 1.0, 50.0, 'Food'),
                (3, 'expense', '2026-03-04', 1, 1, NULL, 100.0, 'KZT', 1.0, 100.0, 'Transfer'),
                (4, 'income', '2026-03-04', 2, 1, NULL, 100.0, 'KZT', 1.0, 100.0, 'Transfer');
            INSERT INTO mandatory_expenses VALUES (1, 75.0, 75.0, NULL, 0);
            INSERT INTO assets VALUES (1, 'Broker', 'bank', 'KZT', 1, '2026-03-01');
            INSERT INTO asset_snapshots VALUES (1, 1, '2026-03-05', 150000, 'KZT');
            INSERT INTO goals VALUES (1, 'Emergency Fund', 500000, 'KZT', '2026-12-31', 0, '2026-03-02');
            ",
        )
        .unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn engine_creates_missing_database_with_system_wallet() {
        let unique = unique_number();
        let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_missing_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        fs::remove_file(&path).ok();

        let engine = LedgeraEngine::new(db_path.clone());
        let status = engine.engine_status();
        assert!(status.ok);
        assert_eq!(engine.list_wallets().unwrap().len(), 1);
        assert_eq!(engine.list_wallets().unwrap()[0].name, "Main Wallet");
        assert_eq!(
            engine
                .set_system_wallet_details("Personal wallet".to_owned(), "123.45".to_owned())
                .unwrap()
                .name,
            "Personal wallet"
        );
        assert!(
            engine
                .set_system_wallet_details("x".repeat(101), "123.45".to_owned())
                .is_err()
        );
        assert_eq!(
            engine
                .set_system_wallet_initial_balance("123.45".to_owned())
                .unwrap()
                .initial_balance,
            money_of(12345, "KZT")
        );

        fs::remove_file(path).ok();
    }

    #[test]
    fn wallet_balance_series_change_is_last_minus_first() {
        let row = |first: i64, last: i64| ledgera_engine_storage::WalletBalanceSeriesRow {
            wallet_id: 1,
            currency: "KZT".to_owned(),
            points: vec![
                ("2026-01-01".to_owned(), first),
                ("2026-01-31".to_owned(), last),
            ],
        };
        assert_eq!(
            wallet_balance_series_to_dto(row(30, 30)).change,
            Some(money_of(0, "KZT"))
        );
        assert_eq!(
            wallet_balance_series_to_dto(row(1000, 995)).change,
            Some(money_of(-5, "KZT"))
        );
        let dto = wallet_balance_series_to_dto(row(110, 220));
        assert_eq!(dto.change, Some(money_of(110, "KZT")));
        assert_eq!(dto.balances, vec![1.1, 2.2]);
    }

    /// As a sync brings it to a device that never had the currency.
    #[test]
    fn a_wallet_without_a_rate_does_not_stop_the_screens() {
        let path = std::env::temp_dir()
            .join(format!("ledgera_kotlin_ffi_no_rate_{}.db", unique_number()));
        let db_path = path.to_string_lossy().into_owned();
        let engine = LedgeraEngine::new(db_path.clone());
        engine.list_wallets().unwrap();
        ledgera_engine_storage::open_ledger(&db_path)
            .unwrap()
            .execute(
                "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor)
                 VALUES ('Travel', 'USD', 50, 5000)",
                [],
            )
            .unwrap();
        ledgera_engine_storage::open_ledger(&db_path)
            .unwrap()
            .execute(
                "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor)
                 VALUES ('Empty', 'EUR', 0, 0)",
                [],
            )
            .unwrap();
        let missing = |balances: &[WalletBalanceDto]| {
            balances.iter().map(|row| row.missing_rates.join(",")).collect::<Vec<_>>()
        };
        let operations = engine
            .operations_snapshot(RecordFilterDto::default(), 30)
            .unwrap();
        assert_eq!(missing(&operations.wallet_balances), ["", "USD", ""]);
        assert_eq!(operations.wallet_balances[1].balance.minor, 0);
        let drawn = |id| operations.wallet_series.iter().any(|row| row.wallet_id == id && !row.balances.is_empty());
        assert_eq!([1, 2, 3].map(drawn), [true, false, true]);
        let settings = engine.settings_snapshot().unwrap();
        assert_eq!(missing(&settings.wallet_balances.unwrap()), ["", "USD", ""]);
        assert_eq!(engine.dashboard_snapshot().unwrap().missing_rates, ["USD"]);
        fs::remove_file(&path).ok();
    }

    #[test]
    fn screen_snapshots_match_the_single_calls() {
        let unique = unique_number();
        let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_snapshot_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        fs::remove_file(&path).ok();

        let engine = LedgeraEngine::new(db_path);
        engine
            .set_system_wallet_initial_balance("150.25".to_owned())
            .unwrap();

        let filter = RecordFilterDto::default();
        let operations = engine.operations_snapshot(filter.clone(), 30).unwrap();
        assert_eq!(operations.base_currency, engine.base_currency().unwrap());
        assert_eq!(operations.records, engine.list_records(filter).unwrap());
        assert_eq!(operations.wallets, engine.list_wallets().unwrap());
        assert_eq!(
            operations.wallet_balances,
            engine.wallet_current_balances().unwrap()
        );
        assert_eq!(
            operations.wallet_series,
            engine.wallet_balance_series(30).unwrap()
        );
        assert_eq!(
            operations.suggestions,
            Some(engine.operation_suggestions().unwrap())
        );
        assert_eq!(
            operations.tag_colors,
            Some(engine.list_tag_colors().unwrap())
        );
        assert_eq!(operations.tag_palette, engine.tag_color_palette());
        // A bad sparkline length only drops the sparklines, not the screen.
        assert!(
            engine
                .operations_snapshot(RecordFilterDto::default(), 0)
                .unwrap()
                .wallet_series
                .is_empty()
        );

        let settings = engine.settings_snapshot().unwrap();
        assert_eq!(settings.base_currency, engine.base_currency().unwrap());
        assert_eq!(settings.wallets, engine.list_wallets().unwrap());
        assert_eq!(
            settings.wallet_balances,
            Some(engine.wallet_current_balances().unwrap())
        );
        assert_eq!(
            settings.supported_currencies,
            engine.supported_currencies().unwrap()
        );
        assert_eq!(settings.currency_rates, engine.currency_rates().unwrap());
        assert_eq!(
            settings.currency_provider_definitions,
            engine.currency_provider_definitions().unwrap()
        );
        assert_eq!(
            settings.currency_provider_settings,
            engine.currency_provider_settings().unwrap()
        );
        assert_eq!(settings.wallet_color_palette, engine.wallet_color_palette());
        assert_eq!(settings.wallet_icon_catalog, engine.wallet_icon_catalog());

        fs::remove_file(path).ok();
    }

    /// The app reloads a screen when the revision moves, so a read that moved
    /// it would reload that screen forever.
    #[test]
    fn reading_the_screens_leaves_the_ledger_revision_alone() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let read_every_screen = || {
            engine
                .operations_snapshot(RecordFilterDto::default(), 30)
                .unwrap();
            engine.settings_snapshot().unwrap();
            engine.dashboard_snapshot().unwrap();
            engine.list_debts().unwrap();
            engine.list_mandatory_templates().unwrap();
            engine
                .pending_mandatory_payments("2026-06-15".to_owned())
                .unwrap();
            engine.list_budgets().unwrap();
            engine.list_budget_results(None).unwrap();
            engine
                .distribution_freeze_closed_months("2026-02".to_owned())
                .unwrap();
            engine.distribution_items(true).unwrap();
            engine
                .distribution_history("2026-01".to_owned(), "2026-06".to_owned())
                .unwrap();
            engine.distribution_frozen_rows(None, None).unwrap();
            engine.distribution_validate().unwrap();
            engine
                .generate_report(ReportFiltersDto {
                    wallet_id: None,
                    period_start: None,
                    period_end: None,
                    category: String::new(),
                    tag: String::new(),
                    tag_mode: "or".to_owned(),
                    totals_mode: "fixed".to_owned(),
                    group_by_category: false,
                    language: "en".to_owned(),
                    region: "KZ".to_owned(),
                })
                .unwrap();
            engine
                .generate_analytics_snapshot(AnalyticsFiltersDto {
                    period_start: "2026-01-01".to_owned(),
                    period_end: "2026-06-15".to_owned(),
                    wallet_id: None,
                    category: String::new(),
                    tag: String::new(),
                    tag_mode: "or".to_owned(),
                    totals_mode: "fixed".to_owned(),
                    group_by_category: false,
                    breakdown_mode: "category".to_owned(),
                    pie_period: "all_time".to_owned(),
                    daily_month: "2026-06".to_owned(),
                    monthly_year: "2026".to_owned(),
                })
                .unwrap();
        };
        // The first pass may still upgrade the schema or freeze closed months.
        read_every_screen();
        let settled = engine.ledger_revision();
        read_every_screen();
        assert_eq!(engine.ledger_revision(), settled);

        engine.create_wallet(CreateWalletRequest {
            name: "Card".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        }).unwrap();
        assert!(engine.ledger_revision() > settled);
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_returns_wallet_balance_series_matching_current_balance() {
        let unique = unique_number();
        let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_series_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        fs::remove_file(&path).ok();

        let engine = LedgeraEngine::new(db_path.clone());
        engine
            .set_system_wallet_initial_balance("150.25".to_owned())
            .unwrap();
        let series = engine.wallet_balance_series(30).unwrap();
        assert_eq!(series.len(), 1);
        let wallet = &series[0];
        assert_eq!(wallet.balances.len(), 30);
        assert_eq!(wallet.end_date, current_local_date_text());
        assert_eq!(wallet.change.as_ref().map(|change| change.minor), Some(0));
        let current = engine.wallet_current_balances().unwrap();
        assert_eq!(*wallet.balances.last().unwrap(), 150.25);
        assert_eq!(money_text(&current[0].balance), "150.25");
        assert_eq!(wallet.currency, current[0].currency);
        assert!(engine.wallet_balance_series(0).is_err());
        assert!(engine.wallet_balance_series(367).is_err());

        fs::remove_file(path).ok();
    }

    #[test]
    fn engine_audit_run_returns_ok_findings_for_clean_fixture() {
        let db_path = audit_fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let findings = engine.audit_run().unwrap();

        assert_eq!(findings.len(), 15);
        assert!(findings.iter().all(|finding| finding.severity == "ok"));
        assert!(findings.iter().any(|finding| {
            finding.check == "transfer_pair_integrity"
                && finding.message == "All transfer pairs valid."
        }));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_audit_run_maps_error_finding_fields() {
        let db_path = audit_fixture_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records VALUES (5, 'income', '2999-01-01', 1, NULL, NULL, 1.0, 'KZT', 1.0, 1.0, 'Future')",
            [],
        )
        .unwrap();
        let engine = LedgeraEngine::new(db_path.clone());

        let findings = engine.audit_run().unwrap();

        assert!(findings.iter().any(|finding| {
            finding.check == "date_validity"
                && finding.severity == "error"
                && finding.message == "Record id=5 has invalid date."
                && finding.entity == "2999-01-01: Date cannot be in the future"
        }));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn current_local_date_text_uses_storage_local_date() {
        let (year, month, day) = current_local_date();

        assert_eq!(
            current_local_date_text(),
            format!("{year:04}-{month:02}-{day:02}")
        );
    }

    #[test]
    fn engine_creates_and_lists_standalone_record() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        assert_eq!(
            money_text(&engine.wallet_current_balances().unwrap()[0].balance),
            "100.00"
        );

        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10.005".to_owned(),
                currency: "kzt".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10.005".to_owned(),
                category: "Salary".to_owned(),
                note: "Alpha".to_owned(),
                tags: vec!["Work".to_owned(), "123tag".to_owned()],
            })
            .unwrap();
        assert_eq!(money_text(&created.amount_base), "10.01");
        assert_eq!(created.tags, vec!["123tag", "work"]);

        let rows = engine
            .list_records(RecordFilterDto {
                start_date: None,
                end_date: None,
                wallet_id: Some(1),
                record_type: Some("income".to_owned()),
                category: Some("Salary".to_owned()),
                tag: Some("work".to_owned()),
                ..RecordFilterDto::default()
            })
            .unwrap();
        assert_eq!(rows[0].key.as_deref(), Some("#1"), "no uuid before syncing");
        let listed = RecordDto {
            key: rows[0].key.clone(),
            ..created
        };
        assert_eq!(rows, vec![listed]);
        let snapshot = engine
            .operations_snapshot(RecordFilterDto::default(), 30)
            .unwrap();
        assert_eq!(snapshot.records.len() as i64, snapshot.totals.count);
        assert_eq!(money_text(&snapshot.totals.income_base), "10.01");
        assert_eq!(money_text(&snapshot.totals.net_base), "10.01");
        assert_eq!(
            snapshot.filter_categories.unwrap().income,
            vec!["Salary".to_owned()]
        );
        assert_eq!(
            money_text(&engine.wallet_balance(1).unwrap().unwrap().balance),
            "110.01"
        );
        assert!(engine.wallet_balance(3).unwrap().is_none());
        assert!(engine.wallet_balance(99).unwrap().is_none());
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_manages_budget_results() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let created = engine
            .create_budget(CreateBudgetRequest {
                category: " Food ".to_owned(),
                scope_type: "CATEGORY".to_owned(),
                scope_value: " Food ".to_owned(),
                start_date: "2026-01-01".to_owned(),
                end_date: "2026-01-31".to_owned(),
                limit_base: "50".to_owned(),
                include_mandatory: false,
            })
            .unwrap();
        assert_eq!(created.scope_type, "category");
        assert_eq!(created.scope_value, "Food");

        engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-02".to_owned(),
                wallet_id: 1,
                amount_original: "20".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "20".to_owned(),
                category: "Food".to_owned(),
                note: "Lunch".to_owned(),
                tags: Vec::new(),
            })
            .unwrap();
        let results = engine
            .list_budget_results(Some("2026-01-05".to_owned()))
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(money_text(&results[0].spent_base), "20.00");
        assert_eq!(results[0].status, "active");
        assert_eq!(results[0].pace_status, "overpace");

        let backup_path = std::env::temp_dir().join(format!(
            "ledgera_kotlin_budget_backup_{}.json",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backup_path = backup_path.to_string_lossy().into_owned();
        let exported = engine.export_backup(backup_path.clone(), false, None).unwrap();
        assert_eq!(exported.budget_rows, 1);
        assert_eq!(
            engine
                .preview_backup(backup_path.clone(), None)
                .unwrap()
                .budget_rows,
            1
        );

        let updated = engine
            .update_budget_limit(created.id, "100".to_owned())
            .unwrap();
        assert_eq!(money_text(&updated.limit_base), "100.00");
        let precise = engine
            .update_budget_limit(created.id, "100000000000000.01".to_owned())
            .unwrap();
        assert_eq!(precise.limit_base.minor, 10_000_000_000_000_001_i64);
        assert!(engine.delete_budget(created.id).unwrap());
        assert!(engine.list_budgets().unwrap().is_empty());
        std::fs::remove_file(backup_path).ok();
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_updates_and_deletes_standalone_record() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "25".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "25".to_owned(),
                category: "Food".to_owned(),
                note: "Lunch".to_owned(),
                tags: vec!["food".to_owned()],
            })
            .unwrap();

        let updated = engine
            .update_record(
                created.id,
                UpdateRecordRequest {
                    record_type: "income".to_owned(),
                    date: "2026-01-02".to_owned(),
                    wallet_id: 1,
                    amount_original: "30.125".to_owned(),
                    currency: "kzt".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "30.125".to_owned(),
                    category: "Bonus".to_owned(),
                    note: "Updated".to_owned(),
                    tags: vec!["Work".to_owned(), "food".to_owned()],
                },
            )
            .unwrap();
        assert_eq!(money_text(&updated.amount_base), "30.13");
        assert_eq!(money_text(&updated.amount_original), "30.13");
        assert_eq!(updated.category, "Bonus");
        assert_eq!(updated.tags, vec!["food", "work"]);
        assert_eq!(engine.get_record(created.id).unwrap(), Some(updated));
        assert_eq!(engine.list_tags().unwrap(), vec!["food", "work"]);
        assert_eq!(
            engine.list_categories("income".to_owned()).unwrap(),
            vec!["Bonus"]
        );
        assert_eq!(engine.list_record_notes(None).unwrap(), vec!["Updated"]);
        assert_eq!(
            engine.list_record_notes(Some("income".to_owned())).unwrap(),
            vec!["Updated"]
        );
        assert!(
            engine
                .list_record_notes(Some("transfer".to_owned()))
                .is_err()
        );
        let suggestions = engine.operation_suggestions().unwrap();
        assert_eq!(suggestions.tags, vec!["food", "work"]);
        assert_eq!(suggestions.income_categories, vec!["Bonus"]);
        assert_eq!(suggestions.notes, vec!["Updated"]);
        assert_eq!(suggestions.income_notes, vec!["Updated"]);
        assert!(suggestions.expense_categories.is_empty());
        assert!(suggestions.expense_notes.is_empty());

        assert!(engine.delete_record(created.id).unwrap());
        assert_eq!(engine.get_record(created.id).unwrap(), None);
        assert!(
            engine
                .list_records(RecordFilterDto::default())
                .unwrap()
                .is_empty()
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_maps_tag_palette_and_assignments() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let created = engine
            .create_record_with_tag_colors(
                CreateRecordRequest {
                    record_type: "expense".to_owned(),
                    date: "2026-01-01".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Food".to_owned(),
                    note: "Colored".to_owned(),
                    tags: vec!["colored".to_owned()],
                },
                vec![TagColorAssignment {
                    name: "colored".to_owned(),
                    color: "#ea3b5a".to_owned(),
                }],
            )
            .unwrap();
        assert_eq!(created.tags, vec!["colored"]);
        assert_eq!(engine.tag_color_palette().len(), 32);
        assert_eq!(
            engine
                .list_tag_colors()
                .unwrap()
                .into_iter()
                .find(|tag| tag.name == "colored")
                .unwrap()
                .color,
            "#ea3b5a"
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_invalid_record_dates() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let create_error = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-13-32".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap_err();
        assert!(
            create_error
                .to_string()
                .contains("Date month must be between 01 and 12")
        );

        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap();
        let update_error = engine
            .update_record(
                created.id,
                UpdateRecordRequest {
                    record_type: "expense".to_owned(),
                    date: "2026-02-30".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Food".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err();
        assert!(
            update_error
                .to_string()
                .contains("Date day must be between 01 and 28")
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_future_record_dates() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let create_error = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2999-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap_err();
        assert!(
            create_error
                .to_string()
                .contains("Date cannot be in the future")
        );

        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap();
        let update_error = engine
            .update_record(
                created.id,
                UpdateRecordRequest {
                    record_type: "expense".to_owned(),
                    date: "2999-01-01".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Food".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err();
        assert!(
            update_error
                .to_string()
                .contains("Date cannot be in the future")
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_invalid_currency_codes() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let create_error = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "K1T".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap_err();
        assert!(
            create_error
                .to_string()
                .contains("Currency code must contain 3 letters")
        );

        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap();
        let update_error = engine
            .update_record(
                created.id,
                UpdateRecordRequest {
                    record_type: "expense".to_owned(),
                    date: "2026-01-01".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "US1".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Food".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err();
        assert!(
            update_error
                .to_string()
                .contains("Currency code must contain 3 letters")
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_creates_base_currency_transfer() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let result = engine
            .create_transfer(CreateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-01".to_owned(),
                amount: "20".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            })
            .unwrap();

        assert_eq!(result.transfer_id, 1);
        assert_eq!(
            money_text(&engine.wallet_balance(1).unwrap().unwrap().balance),
            "80.00"
        );
        let records = engine.list_records(RecordFilterDto::default()).unwrap();
        assert_eq!(records.len(), 2);
        assert!(records.iter().any(|record| {
            record.record_type == "expense" && record.transfer_id == Some(result.transfer_id)
        }));
        assert!(records.iter().any(|record| {
            record.record_type == "income" && record.transfer_id == Some(result.transfer_id)
        }));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_gets_and_updates_transfer() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let result = engine
            .create_transfer(CreateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-01".to_owned(),
                amount: "20".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            })
            .unwrap();

        let transfer = engine.get_transfer(result.transfer_id).unwrap().unwrap();
        assert_eq!(transfer.from_wallet_id, 1);
        assert_eq!(transfer.to_wallet_id, 2);
        assert_eq!(money_text(&transfer.amount_original), "20.00");

        let updated = engine
            .update_transfer(
                result.transfer_id,
                UpdateTransferRequest {
                    from_wallet_id: 1,
                    to_wallet_id: 2,
                    date: "2026-01-02".to_owned(),
                    amount: "5.25".to_owned(),
                    currency: "KZT".to_owned(),
                    note: "Return".to_owned(),
                },
            )
            .unwrap();
        assert_eq!(updated.transfer_id, result.transfer_id);

        let transfer = engine.get_transfer(result.transfer_id).unwrap().unwrap();
        assert_eq!(transfer.from_wallet_id, 1);
        assert_eq!(transfer.to_wallet_id, 2);
        assert_eq!(money_text(&transfer.amount_original), "5.25");
        assert_eq!(transfer.note, "Return");
        let records = engine.list_records(RecordFilterDto::default()).unwrap();
        assert!(records.iter().any(|record| {
            record.record_type == "expense"
                && record.transfer_id == Some(result.transfer_id)
                && record.wallet_id == 1
        }));
        assert!(records.iter().any(|record| {
            record.record_type == "income"
                && record.transfer_id == Some(result.transfer_id)
                && record.wallet_id == 2
        }));

        let error = engine
            .update_transfer(
                result.transfer_id,
                UpdateTransferRequest {
                    from_wallet_id: 1,
                    to_wallet_id: 1,
                    date: "2026-01-02".to_owned(),
                    amount: "5.25".to_owned(),
                    currency: "KZT".to_owned(),
                    note: "Invalid".to_owned(),
                },
            )
            .unwrap_err();
        assert!(error.to_string().contains("must be different"));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_deletes_transfer() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let result = engine
            .create_transfer(CreateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-01".to_owned(),
                amount: "20".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            })
            .unwrap();

        assert!(engine.delete_transfer(result.transfer_id).unwrap());
        assert!(engine.get_transfer(result.transfer_id).unwrap().is_none());
        assert!(
            engine
                .list_records(RecordFilterDto::default())
                .unwrap()
                .iter()
                .all(|record| record.transfer_id != Some(result.transfer_id))
        );

        let error = engine.delete_transfer(result.transfer_id).unwrap_err();
        assert!(error.to_string().contains("Transfer not found"));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_bulk_deletes_operations() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let record = engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "Lunch".to_owned(),
                tags: vec!["food".to_owned()],
            })
            .unwrap();
        let transfer = engine
            .create_transfer(CreateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-02".to_owned(),
                amount: "20".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            })
            .unwrap();

        let selected = engine
            .delete_operations_selection(vec![record.id], vec![transfer.transfer_id])
            .unwrap();

        assert_eq!(
            selected,
            OperationDeleteResultDto {
                deleted_records: 1,
                deleted_transfers: 1,
                deleted_debt_linked_records: 0,
                skipped_records: 0,
            }
        );
        assert!(
            engine
                .list_records(RecordFilterDto::default())
                .unwrap()
                .is_empty()
        );

        engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-03".to_owned(),
                wallet_id: 1,
                amount_original: "5".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "5".to_owned(),
                category: "Bonus".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap();
        let all = engine.delete_all_operations().unwrap();
        assert_eq!(
            all,
            OperationDeleteResultDto {
                deleted_records: 1,
                deleted_transfers: 0,
                deleted_debt_linked_records: 0,
                skipped_records: 0,
            }
        );
        assert!(
            engine
                .list_records(RecordFilterDto::default())
                .unwrap()
                .is_empty()
        );
        for copy in engine.automatic_backups().unwrap() {
            fs::remove_file(copy.path).unwrap();
        }
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_imports_and_exports_operations_csv() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let import_path = std::env::temp_dir().join(format!(
            "ledgera_kotlin_ffi_import_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let export_path = std::env::temp_dir().join(format!(
            "ledgera_kotlin_ffi_export_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &import_path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-01-01,income,1,Salary,10.00,KZT,1,10.00,Pay,work,,,,,\n\
             2026-01-02,transfer,,Transfer,5.00,KZT,1,5.00,Move,,,1,1,2\n",
        )
        .unwrap();

        let preview = engine
            .preview_import_records_csv(import_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);

        let imported = engine
            .import_records_csv(import_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(imported.imported, 2);
        assert!(!imported.dry_run);

        let exported = engine
            .export_records_csv(export_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(exported.exported_rows, 2);
        let csv = fs::read_to_string(&export_path).unwrap();
        assert!(csv.contains(",transfer,"));
        assert!(csv.contains("Salary"));

        fs::remove_file(import_path).ok();
        fs::remove_file(export_path).ok();
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_imports_and_exports_operations_xlsx() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let import_path = std::env::temp_dir().join(format!(
            "ledgera_kotlin_ffi_import_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let export_path = std::env::temp_dir().join(format!(
            "ledgera_kotlin_ffi_export_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10.00".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10.00".to_owned(),
                category: "Salary".to_owned(),
                note: "Pay".to_owned(),
                tags: vec!["work".to_owned()],
            })
            .unwrap();
        engine
            .create_transfer(CreateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-02".to_owned(),
                amount: "5.00".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            })
            .unwrap();
        export_records_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();

        let preview = engine
            .preview_import_records_xlsx(import_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);

        let imported = engine
            .import_records_xlsx(import_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(imported.imported, 2);
        assert!(!imported.dry_run);

        let exported = engine
            .export_records_xlsx(export_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(exported.exported_rows, 2);
        assert!(export_path.exists());

        fs::remove_file(import_path).ok();
        fs::remove_file(export_path).ok();
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_creates_wallet() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let wallet = engine
            .create_wallet(CreateWalletRequest {
                name: "Emergency".to_owned(),
                currency: "kzt".to_owned(),
                initial_balance: "12.345".to_owned(),
                allow_negative: true,
            })
            .unwrap();

        assert_eq!(wallet.id, 3);
        assert_eq!(wallet.name, "Emergency");
        assert_eq!(wallet.currency, "KZT");
        assert_eq!(money_text(&wallet.initial_balance), "12.35");
        assert!(!wallet.system);
        assert!(wallet.allow_negative);
        assert!(wallet.is_active);
        assert_eq!(engine.list_wallets().unwrap().len(), 3);
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_creates_and_lists_debts() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let debt = engine
            .create_debt(CreateDebtRequest {
                kind: "debt".to_owned(),
                contact_name: "Alice".to_owned(),
                wallet_id: 1,
                amount: "25.50".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "".to_owned(),
            })
            .expect("create debt");
        assert_eq!(debt.id, 1);
        assert_eq!(debt.contact_name, "Alice");
        assert_eq!(debt.kind, "debt");
        assert_eq!(money_text(&debt.total_amount), "25.50");
        assert_eq!(money_text(&debt.remaining_amount), "25.50");
        assert_eq!(debt.status, "open");

        let debts = engine.list_debts().expect("list debts");
        let listed = DebtDto {
            key: debts[0].key.clone(),
            ..debt.clone()
        };
        assert_eq!(debts, vec![listed]);
        let records = engine.list_records(RecordFilterDto::default()).unwrap();
        let linked_record = records
            .iter()
            .find(|record| record.related_debt_id == Some(debt.id))
            .expect("debt-linked record is visible to Operations");
        assert_eq!(linked_record.record_type, "income");
        assert_eq!(linked_record.category, "Debt");
        assert_eq!(linked_record.debt_key, debts[0].key);
        let linked_record_id = linked_record.id;
        let conn = Connection::open(&db_path).expect("open");
        let linked_type: String = conn
            .query_row(
                "SELECT type FROM records WHERE related_debt_id = ?1",
                [debt.id],
                |row| row.get(0),
            )
            .expect("linked debt record");
        assert_eq!(linked_type, "income");
        drop(conn);

        assert!(
            engine
                .delete_record(linked_record_id)
                .expect("delete debt-linked record")
        );
        assert!(engine.get_record(linked_record_id).unwrap().is_none());
        assert!(
            engine
                .list_debt_payments(debt.id)
                .expect("list debt payments")
                .is_empty()
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_creates_loan_and_rejects_invalid_debt_requests() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let loan = engine
            .create_debt(CreateDebtRequest {
                kind: "loan".to_owned(),
                contact_name: "Bob".to_owned(),
                wallet_id: 1,
                amount: "10.00".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "Loan to Bob".to_owned(),
            })
            .expect("create loan");
        assert_eq!(loan.kind, "loan");
        let conn = Connection::open(&db_path).expect("open");
        let linked_type: String = conn
            .query_row(
                "SELECT type FROM records WHERE related_debt_id = ?1",
                [loan.id],
                |row| row.get(0),
            )
            .expect("linked loan record");
        assert_eq!(linked_type, "expense");
        drop(conn);

        let error = engine
            .create_debt(CreateDebtRequest {
                kind: "loan".to_owned(),
                contact_name: "Too much".to_owned(),
                wallet_id: 1,
                amount: "999.00".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "".to_owned(),
            })
            .expect_err("insufficient funds");
        assert!(error.to_string().contains("Insufficient funds"));

        let foreign = || {
            engine.create_debt(CreateDebtRequest {
                kind: "debt".to_owned(),
                contact_name: "USD".to_owned(),
                wallet_id: 1,
                amount: "1.00".to_owned(),
                currency: "USD".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "".to_owned(),
            })
        };
        assert!(
            foreign()
                .expect_err("no USD rate")
                .to_string()
                .contains("No currency rate for USD")
        );
        engine
            .upsert_currency_rate(CurrencyRateRequest {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-03-01".to_owned(),
                source: "manual".to_owned(),
            })
            .expect("USD rate");
        let foreign_debt = foreign().expect("foreign-currency debt");
        assert_eq!(foreign_debt.currency, "USD");
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_registers_debt_actions() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let debt = engine
            .create_debt(CreateDebtRequest {
                kind: "debt".to_owned(),
                contact_name: "Alice".to_owned(),
                wallet_id: 1,
                amount: "50.00".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "".to_owned(),
            })
            .expect("create debt");

        let payment = engine
            .register_debt_payment(RegisterDebtPaymentRequest {
                debt_id: debt.id,
                wallet_id: Some(1),
                amount: "20.00".to_owned(),
                payment_date: "2026-03-05".to_owned(),
                note: "cash".to_owned(),
            })
            .expect("payment");
        assert_eq!(payment.debt_id, debt.id);
        assert_eq!(payment.operation_type, "debt_repay");
        assert_eq!(money_text(&payment.principal_paid), "20.00");
        assert!(payment.record_id.is_some());
        assert!(
            engine
                .register_debt_payment(RegisterDebtPaymentRequest {
                    debt_id: debt.id,
                    wallet_id: Some(1),
                    amount: "40.00".to_owned(),
                    payment_date: "2026-03-06".to_owned(),
                    note: "too much".to_owned(),
                })
                .expect_err("overpayment")
                .to_string()
                .contains("exceeds")
        );

        let write_off = engine
            .register_debt_write_off(RegisterDebtPaymentRequest {
                debt_id: debt.id,
                wallet_id: None,
                amount: "30.00".to_owned(),
                payment_date: "2026-03-06".to_owned(),
                note: "".to_owned(),
            })
            .expect("write off");
        assert_eq!(write_off.operation_type, "debt_forgive");
        assert!(write_off.is_write_off);
        assert!(write_off.record_id.is_none());
        let updated = engine.list_debts().expect("debts").remove(0);
        assert_eq!(updated.status, "closed");
        assert_eq!(updated.closed_at.as_deref(), Some("2026-03-06"));

        let loan = engine
            .create_debt(CreateDebtRequest {
                kind: "loan".to_owned(),
                contact_name: "Bob".to_owned(),
                wallet_id: 1,
                amount: "10.00".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "".to_owned(),
            })
            .expect("create loan");
        let closed_loan = engine
            .close_debt(RegisterDebtPaymentRequest {
                debt_id: loan.id,
                wallet_id: Some(1),
                amount: "0.01".to_owned(),
                payment_date: "2026-03-07".to_owned(),
                note: "close".to_owned(),
            })
            .expect("close loan");
        assert_eq!(closed_loan.status, "closed");
        assert_eq!(
            engine
                .list_debt_payments(loan.id)
                .expect("loan history")
                .first()
                .expect("loan payment")
                .operation_type,
            "loan_collect"
        );

        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_deletes_debt_and_debt_payments() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let debt = engine
            .create_debt(CreateDebtRequest {
                kind: "debt".to_owned(),
                contact_name: "Alice".to_owned(),
                wallet_id: 1,
                amount: "50.00".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-03-01".to_owned(),
                note: "".to_owned(),
            })
            .expect("create debt");
        let payment = engine
            .register_debt_payment(RegisterDebtPaymentRequest {
                debt_id: debt.id,
                wallet_id: Some(1),
                amount: "20.00".to_owned(),
                payment_date: "2026-03-05".to_owned(),
                note: "cash".to_owned(),
            })
            .expect("payment");
        let record_id = payment.record_id.expect("linked payment record");

        let reopened = engine
            .delete_debt_payment(payment.id, true)
            .expect("delete payment");
        assert_eq!(reopened.id, debt.id);
        assert_eq!(reopened.status, "open");
        assert_eq!(money_text(&reopened.remaining_amount), "50.00");
        let conn = Connection::open(&db_path).expect("open");
        let linked_record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM records WHERE id = ?",
                [record_id],
                |row| row.get(0),
            )
            .expect("record count");
        assert_eq!(linked_record_count, 0);
        drop(conn);

        assert!(engine.delete_debt(debt.id).expect("delete debt"));
        assert!(engine.list_debts().expect("debts").is_empty());
        let conn = Connection::open(&db_path).expect("open");
        let preserved_records: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM records WHERE related_debt_id IS NULL",
                [],
                |row| row.get(0),
            )
            .expect("preserved records");
        assert!(preserved_records > 0);
        let missing = engine
            .delete_debt(999)
            .expect_err("missing debt should fail");
        assert!(missing.to_string().contains("Debt not found: 999"));

        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_lists_debt_payment_history() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let conn = Connection::open(&db_path).expect("open");
        conn.execute(
            "INSERT INTO debts (
                id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at, closed_at
             ) VALUES (1, 'Alice', 'debt', 5000, 3000, 'KZT', 0, 'open', '2026-03-01', NULL)",
            [],
        )
        .expect("debt");
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type, principal_paid_minor, is_write_off, payment_date
             ) VALUES (1, 1, NULL, 'debt_repay', 2000, 0, '2026-03-05')",
            [],
        )
        .expect("payment");
        drop(conn);

        let payments = engine.list_debt_payments(1).expect("payments");
        assert_eq!(payments.len(), 1);
        assert_eq!(payments[0].debt_id, 1);
        assert_eq!(money_text(&payments[0].principal_paid), "20.00");
        assert_eq!(payments[0].operation_type, "debt_repay");
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_manages_mandatory_templates_and_records() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let created = engine
            .create_mandatory_template(CreateMandatoryTemplateRequest {
                wallet_id: 1,
                amount_original: "25.25".to_owned(),
                currency: "KZT".to_owned(),
                category: "Rent".to_owned(),
                note: "Monthly rent".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-02-01".to_owned(),
            })
            .unwrap();
        assert_eq!(created.id, 1);
        assert!(created.auto_pay);
        assert_eq!(engine.list_mandatory_templates().unwrap().len(), 1);

        let updated = engine
            .update_mandatory_template(
                created.id,
                UpdateMandatoryTemplateRequest {
                    wallet_id: 1,
                    amount_original: None,
                    amount_base: "20".to_owned(),
                    period: "weekly".to_owned(),
                    date: "".to_owned(),
                },
            )
            .unwrap();
        assert_eq!(updated.wallet_id, 1);
        assert_eq!(updated.period, "weekly");
        assert!(!updated.auto_pay);
        assert_eq!(money_text(&updated.amount_original), "20.00");
        assert_eq!(money_text(&updated.amount_base), "20.00");

        let record = engine
            .add_mandatory_to_records(AddMandatoryToRecordsRequest {
                template_id: updated.id,
                date: "2026-02-03".to_owned(),
                wallet_id: 1,
            })
            .unwrap();
        assert_eq!(record.record_type, "mandatory_expense");
        assert_eq!(record.category, "Rent");

        assert!(engine.delete_mandatory_template(updated.id).unwrap());
        assert!(engine.list_mandatory_templates().unwrap().is_empty());
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_imports_and_exports_mandatory_templates() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let unique = unique_number();
        let import_path = std::env::temp_dir().join(format!("ledgera_mandatory_{unique}.csv"));
        let export_path = std::env::temp_dir().join(format!("ledgera_mandatory_{unique}.xlsx"));
        fs::write(
            &import_path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-03-01,1,Rent,100,KZT,1,100,Rent,monthly\n\
mandatory_expense,,2,Phone,25,KZT,1,25,Mobile,weekly\n",
        )
        .unwrap();

        let preview = engine
            .preview_import_mandatory_csv(import_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);
        assert!(preview.errors.is_empty());

        let imported = engine
            .import_mandatory_csv(import_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(imported.imported, 2);
        assert_eq!(engine.list_mandatory_templates().unwrap().len(), 2);

        let export = engine
            .export_mandatory_xlsx(export_path.to_string_lossy().to_string())
            .unwrap();
        assert_eq!(export.exported_rows, 2);
        assert_eq!(export.path, export_path.to_string_lossy());

        fs::write(
            &import_path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
expense,,1,Wrong,10,KZT,1,10,Wrong,monthly\n",
        )
        .unwrap();
        let invalid_preview = engine
            .preview_import_mandatory_csv(import_path.to_string_lossy().to_string())
            .unwrap();
        assert!(invalid_preview.blocking_errors);
        assert!(
            engine
                .import_mandatory_csv(import_path.to_string_lossy().to_string())
                .unwrap_err()
                .to_string()
                .contains("Mandatory import contains validation errors")
        );

        fs::remove_file(import_path).ok();
        fs::remove_file(export_path).ok();
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_books_auto_payments_only_when_confirmed() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let (year, month, day) = ledgera_engine_storage::current_local_date();
        let today = format!("{year:04}-{month:02}-{day:02}");
        let template = engine
            .create_mandatory_template(CreateMandatoryTemplateRequest {
                wallet_id: 1,
                amount_original: "5".to_owned(),
                currency: "KZT".to_owned(),
                category: "Daily".to_owned(),
                note: "Coffee".to_owned(),
                period: "daily".to_owned(),
                date: "2026-02-01".to_owned(),
            })
            .unwrap();
        let waiting = || engine.pending_mandatory_payments(today.clone()).unwrap();
        let list = waiting();
        assert_eq!(list.payments.len(), 1);
        assert_eq!(list.payments[0].planned_date, today);
        assert_eq!(list.reminded_on, "");
        engine.mark_mandatory_reminded(today.clone()).unwrap();
        assert_eq!(waiting().reminded_on, today);

        let request = ConfirmMandatoryPaymentRequest {
            template_id: template.id,
            planned_date: today.clone(),
            date: today.clone(),
            wallet_id: 1,
            amount_original: "6".to_owned(),
        };
        let preview = engine
            .preview_mandatory_payments(vec![request.clone()])
            .unwrap();
        assert_eq!(preview[0].state, MandatoryConfirmStateDto::Ready);
        assert_eq!(preview[0].amount_base.minor, 600);
        assert_eq!(waiting().payments.len(), 1);

        let result = engine.confirm_mandatory_payments(vec![request]).unwrap();
        assert_eq!(result.created_records.len(), 1);
        assert_eq!(result.created_records[0].date, today);
        assert_eq!(result.created_records[0].record_type, "mandatory_expense");
        assert!(waiting().payments.is_empty());
        let skipped = engine
            .skip_mandatory_payments(vec![SkipMandatoryPaymentRequest {
                template_id: template.id,
                planned_date: today.clone(),
            }])
            .unwrap();
        assert_eq!(skipped, 0, "a booked payment is not skipped");
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_duplicate_wallet_names() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        engine
            .create_wallet(CreateWalletRequest {
                name: "Emergency".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap();
        let error = engine
            .create_wallet(CreateWalletRequest {
                name: " emergency ".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap_err();

        assert!(matches!(error, LedgeraEngineError::Storage { .. }));
        assert!(
            error
                .to_string()
                .contains("Wallet name already exists: emergency")
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_marks_first_created_wallet_as_system() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("DELETE FROM wallets", []).unwrap();
        conn.execute("DELETE FROM sqlite_sequence WHERE name = 'wallets'", [])
            .unwrap();
        drop(conn);

        let first = engine
            .create_wallet(CreateWalletRequest {
                name: "Main".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap();
        let second = engine
            .create_wallet(CreateWalletRequest {
                name: "Savings".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap();

        assert_eq!(first.id, 1);
        assert!(first.system);
        assert_eq!(second.id, 2);
        assert!(!second.system);
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_deletes_wallet_with_hard_and_soft_actions() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        let empty_wallet = engine
            .create_wallet(CreateWalletRequest {
                name: "Empty".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap();
        let result = engine.delete_wallet(empty_wallet.id).unwrap();
        assert_eq!(result.wallet_id, empty_wallet.id);
        assert_eq!(result.action, "hard_deleted");
        assert!(
            engine
                .list_wallets()
                .unwrap()
                .iter()
                .all(|wallet| wallet.id != empty_wallet.id)
        );
        let replacement = engine
            .create_wallet(CreateWalletRequest {
                name: "Replacement".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap();
        assert_eq!(replacement.id, empty_wallet.id);
        assert!(engine.delete_wallet(replacement.id).is_ok());

        let archived_wallet = engine
            .create_wallet(CreateWalletRequest {
                name: "Archive".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category, note)
             VALUES ('income', '2026-01-01', ?1, 1.0, 100, 'KZT', 1.0, '1.000000', 1.0, 100, 'Test', 'In')",
            [archived_wallet.id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category, note)
             VALUES ('expense', '2026-01-01', ?1, 1.0, 100, 'KZT', 1.0, '1.000000', 1.0, 100, 'Test', 'Out')",
            [archived_wallet.id],
        )
        .unwrap();
        drop(conn);

        let result = engine.delete_wallet(archived_wallet.id).unwrap();
        assert_eq!(result.action, "soft_deleted");
        assert!(
            !engine
                .list_wallets()
                .unwrap()
                .into_iter()
                .find(|wallet| wallet.id == archived_wallet.id)
                .unwrap()
                .is_active
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_surfaces_wallet_storage_errors() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let error = engine
            .create_wallet(CreateWalletRequest {
                name: " ".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            })
            .unwrap_err();

        assert!(error.to_string().contains("Wallet name is required"));
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("UPDATE wallets SET system = 1 WHERE id = 1", [])
            .unwrap();
        drop(conn);
        let error = engine.delete_wallet(1).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("System wallet cannot be deleted")
        );
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_surfaces_transfer_storage_errors() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let error = engine
            .create_transfer(CreateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 1,
                date: "2026-01-01".to_owned(),
                amount: "20".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            })
            .unwrap_err();

        assert!(error.to_string().contains("must be different"));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_unsupported_currency_codes() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());

        let create_error = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "US".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap_err();
        assert!(create_error.to_string().contains("3 letters"));

        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap();
        let update_error = engine
            .update_record(
                created.id,
                UpdateRecordRequest {
                    record_type: "expense".to_owned(),
                    date: "2026-01-01".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "US".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Food".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err();
        assert!(update_error.to_string().contains("3 letters"));
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_non_base_currency_records() {
        let db_path = fixture_db();
        let engine = LedgeraEngine::new(db_path.clone());
        assert_eq!(engine.base_currency().unwrap(), "KZT");

        let create_error = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "USD".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .expect_err("missing foreign-currency rate");
        assert!(
            create_error
                .to_string()
                .contains("No currency rate for USD")
        );

        let created = engine
            .create_record(CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            })
            .unwrap();
        let update_error = engine
            .update_record(
                created.id,
                UpdateRecordRequest {
                    record_type: "income".to_owned(),
                    date: "2026-01-01".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "USD".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Salary".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err();
        assert!(
            update_error
                .to_string()
                .contains("No currency rate for USD")
        );
        fs::remove_file(db_path).ok();
    }

    /// Windows refuses to move or delete a file that is still open somewhere.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_released_ledger_is_open_nowhere() {
        let db_path = fixture_db();
        let open_files = || {
            fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(|entry| fs::read_link(entry.unwrap().path()).ok())
                .filter(|file| file.to_string_lossy().starts_with(&db_path))
                .count()
        };
        let engine = LedgeraEngine::new(db_path.clone());
        let (done, finished) = std::sync::mpsc::channel();
        let (leave, wait) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let engine = &engine;
            // The app calls from threads that outlive the ledger.
            scope.spawn(move || {
                engine.dashboard_snapshot().unwrap();
                engine.settings_snapshot().unwrap();
                done.send(()).unwrap();
                wait.recv().ok();
            });
            finished.recv().unwrap();
            // Tests running beside this one can push its connection out of the small pool.
            let kept = (0..100).any(|_| engine.settings_snapshot().is_ok() && open_files() > 0);
            assert!(kept, "the ledger stays open between calls");
            engine.release_file();
            assert_eq!(open_files(), 0);
            drop(leave);
        });
        assert!(engine.settings_snapshot().is_ok(), "a later call opens it again");
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn engine_rejects_linked_record_update_and_delete() {
        let db_path = fixture_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO transfers (
                id, from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor,
                currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, note
             ) VALUES (1, 1, 1, '2026-01-01', 10.0, 1000, 'KZT', 1.0, '1.000000', 10.0, 1000, '')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor,
                currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
                category, note
             ) VALUES (1, 'expense', '2026-01-01', 1, 1, 10.0, 1000, 'KZT', 1.0, '1.000000', 10.0, 1000, 'Transfer', '')",
            [],
        )
        .unwrap();
        let engine = LedgeraEngine::new(db_path.clone());
        let request = UpdateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Transfer".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        };

        assert!(engine.update_record(1, request).is_err());
        assert!(engine.delete_record(1).is_err());
        assert!(engine.get_record(1).is_err());
        fs::remove_file(db_path).ok();
    }

    #[test]
    fn every_provider_has_its_own_answer() {
        let run = |selected: &str, status: &str, diagnostic: &str| CurrencyRefreshStatusRow {
            refresh_id: "1".to_owned(),
            backend: "rust".to_owned(),
            requested_provider: "nbk".to_owned(),
            selected_provider: selected.to_owned(),
            status: status.to_owned(),
            effective_date: "2026-12-30".to_owned(),
            fetched_at: String::new(),
            fallback_chain: "nbk,exchange_rate".to_owned(),
            diagnostic: diagnostic.to_owned(),
        };
        let answer = |run: &CurrencyRefreshStatusRow, name| answer_of_provider(Some(run), name).0;
        let failed = run("", "error", "nbk: timed out; exchange_rate: a key is required");
        assert_eq!(
            answer_of_provider(Some(&failed), "exchange_rate"),
            ("error".to_owned(), "a key is required".to_owned())
        );
        assert_eq!(answer(&failed, "nbk"), "error");
        assert_eq!(answer(&failed, "cbr"), "never");
        let first = run("nbk", "success", "");
        assert_eq!(answer(&first, "nbk"), "success");
        assert_eq!(answer(&first, "exchange_rate"), "never");
        let spare = run("exchange_rate", "success", "");
        assert_eq!(answer(&spare, "nbk"), "error");
        assert_eq!(answer_of_provider(None, "nbk").0, "never");
    }
}
