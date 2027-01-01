mod backup;
mod carry_over;
mod connection_pool;
mod csv;
mod current_rates;
mod currency_refresh;
mod dashboard;
mod data_version;
mod excel;
pub mod https;
mod id_moves;
mod ledger_access;
mod ledger_before;
mod ledger_encryption;
mod ledger_identity;
mod ledger_revision;
pub mod sync_metadata;
mod view_only;
mod tag_palette;
mod wallet_profile;
mod write_unit;
mod wallet_funds;
mod wallets;
mod transfers;
mod operations;
mod tabular_io;
mod mandatory;
mod mandatory_confirm;
mod records;
mod currency;
mod tags;
mod tkinter_backup;
mod protected_backup;
mod refusal;
mod renumber;
mod dates;
mod money;

pub use wallets::*;
pub use transfers::*;
pub use operations::*;
pub use tabular_io::*;
pub use mandatory::*;
pub use mandatory_confirm::*;
pub use records::*;
pub use currency::*;
pub use tags::*;
use renumber::*;
pub use ledger_before::{LedgerBefore, forget_ledger_before};
pub use write_unit::{HeldWrites, hold_ledger_writes};
pub use data_version::{LedgerCompatibility, copy_ledger, ledger_compatibility};
pub use dates::*;
pub use carry_over::{
    CarriedRate, CarriedWallet, CarryOver, MissingRate, WalletOffer, begin_with_carry_over,
    missing_rates, wallet_offers,
};
pub use ledger_identity::{
    DeviceIdentity, describe_new_ledger, device_identity, ledger_name, ledger_number,
    renew_ledger_number, set_ledger_name, set_ledger_number,
};
pub use ledger_access::{
    LedgerFileState, VIEW_ONLY, is_view_only, ledger_file_state, lock_ledger, open_ledger,
    unlock_ledger,
};
pub use view_only::view_ledger;
pub use ledger_encryption::{remove_unfinished_copies, replace_locked_ledger};
#[cfg(feature = "encryption")]
pub use ledger_encryption::{change_ledger_key, decrypt_ledger, encrypt_ledger};
pub use id_moves::{KeyedRow, current_row_key};
pub use ledger_revision::{advance_ledger_revision, ledger_revision};

use write_unit::{IdSequence, Setup};

pub use backup::{
    FullBackupResult, export_full_backup_json, import_full_backup_json, preview_full_backup_json,
};
pub use protected_backup::{
    AUTOMATIC_PREFIX, AutomaticBackup, BackupError, automatic_backup_folder, automatic_backups,
    back_up_before_deletion,
    has_deletion_backup,
    export_automatic_backup, export_protected_backup, import_backup,
    import_backup_of, preview_backup,
    protect_automatic_backups, save_automatic_backup,
};
#[cfg(test)]
use calamine::open_workbook_auto;
use calamine::{Data, Reader};
use csv::{normalize_tabular_key, read_csv_rows, write_csv_rows};
pub use currency_refresh::{
    CurrencyProviderDefinitionPayload, CurrencyProviderDefinitionRow,
    CurrencyProviderSettingPayload, CurrencyProviderSettingRow, CurrencyProviderTestResultRow,
    CurrencyRateSnapshotPayload, CurrencyRateSnapshotRow, CurrencyRefreshRequestPayload,
    CurrencyRefreshResultRow, CurrencyRefreshRunPayload, CurrencyRefreshStatusRow, ProviderRate,
    SUPPORTED_CURRENCY_PROVIDER_NAMES, activate_currency_provider_definition,
    currency_provider_definition_rows, currency_provider_setting_rows, currency_rate_snapshot_rows,
    currency_provider_definition_problems, delete_currency_provider_definition,
    ensure_currency_refresh_schema,
    latest_currency_refresh_status, normalize_rate_text, parse_cbr_xml, parse_exchange_rate_json,
    parse_nbk_xml, provider_order, record_currency_refresh, refresh_currency_rates,
    static_provider_rates, test_currency_provider_definition, upsert_currency_provider_definition,
    upsert_currency_provider_setting, upsert_currency_rate_snapshot,
};
use excel::StyledWorksheet;
use ledgera_engine_core::{
    convert_minor_units_by_rate_ratio, minor_to_money_value, quantize_money_text,
    quantize_rate_text, rate_float_from_text, to_minor_units,
};
use rusqlite::{Connection, OptionalExtension};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
pub use tag_palette::{NO_COLOR, TAG_PALETTE, is_valid_tag_color};
pub use wallet_profile::{WALLET_ICON_KEYS, is_valid_wallet_icon};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
#[cfg(windows)]
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

pub type StorageResult<T> = Result<T, String>;
/// `(wallet id, name, currency, initial balance, change)`, amounts in minor units of
/// `currency`; the balance is their sum.
pub type WalletBalanceRow = (i64, String, String, i64, i64);

/// An active wallet's balance in the base currency at today's rates.
#[derive(Debug, Clone, PartialEq)]
pub struct WalletCurrentBalanceRow {
    pub wallet_id: i64,
    pub name: String,
    /// The base currency.
    pub currency: String,
    /// Minor units; without the amounts in [`Self::missing_rates`].
    pub balance: i64,
    /// Currencies this wallet needs and this device has no rate for. The balance is then not
    /// the wallet's balance and must not be shown as one.
    pub missing_rates: Vec<String>,
    /// The wallet's own currency and its balance there, in minor units. None for a wallet in
    /// the base currency, and when a record in another currency has no rate.
    pub own_balance: Option<(String, i64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WalletRow {
    pub id: i64,
    pub name: String,
    pub currency: String,
    pub initial_balance: i64,
    pub system: bool,
    pub allow_negative: bool,
    pub is_active: bool,
    pub color: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WalletDeleteResult {
    pub wallet_id: i64,
    pub action: String,
}

/// A wallet that may not go below zero but would, and the balance it would have.
#[derive(Debug, Clone, PartialEq)]
pub struct WalletOverdraft {
    pub wallet_name: String,
    pub currency: String,
    pub balance_after_minor: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OperationDeleteResult {
    pub deleted_records: i64,
    pub deleted_transfers: i64,
    pub deleted_debt_linked_records: i64,
    pub skipped_records: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OperationImportResult {
    pub imported: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
    pub dry_run: bool,
    pub blocking_errors: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OperationExportResult {
    pub exported_rows: i64,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MandatoryImportResult {
    pub imported: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
    pub dry_run: bool,
    pub blocking_errors: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MandatoryExportResult {
    pub exported_rows: i64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransferRow {
    pub id: i64,
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount_original: i64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub amount_base: i64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryExpenseRow {
    pub id: i64,
    pub wallet_id: i64,
    pub amount_original: i64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub amount_base: i64,
    pub category: String,
    pub note: String,
    pub period: String,
    pub date: String,
    pub auto_pay: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryTemplateCreatePayload {
    pub wallet_id: i64,
    pub amount_original: String,
    pub currency: String,
    pub category: String,
    pub note: String,
    pub period: String,
    pub date: String,
}

/// What a new mandatory template costs in the base currency. Storage resolves the
/// rate on the template's date (today when it has none), as it does for records.
#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryTemplateQuotePayload {
    pub amount_original: String,
    pub currency: String,
    pub date: String,
    /// The rate to use instead: an existing template keeps its own when its amount changes.
    pub rate: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryTemplateQuoteRow {
    pub rate_at_operation: String,
    pub amount_base: String,
    pub amount_base_minor: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryTemplateUpdatePayload {
    pub wallet_id: i64,
    /// In the template's currency; `None` leaves it. In the base currency `amount_base` is both.
    pub amount_original: Option<String>,
    pub amount_base: String,
    pub period: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryAddToRecordsPayload {
    pub template_id: i64,
    pub date: String,
    pub wallet_id: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordRow {
    pub id: i64,
    pub record_type: String,
    pub date: String,
    pub wallet_id: i64,
    pub transfer_id: Option<i64>,
    pub related_debt_id: Option<i64>,
    pub amount_original: i64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub amount_base: i64,
    pub category: String,
    pub note: String,
    pub period: Option<String>,
    pub tags: Vec<String>,
}

/// What a list of records adds up to in the base currency, from the stored amounts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordTotals {
    /// Operations, with both legs of a transfer counted as one.
    pub count: i64,
    /// Transfers move money between wallets, so neither sum includes them.
    pub income_base: i64,
    pub expense_base: i64,
}

/// The categories a record filter can offer, by the type of their records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordFilterCategories {
    pub income: Vec<String>,
    pub expense: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagColorAssignment {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagColorRow {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StandaloneRecordCreatePayload {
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

#[derive(Debug, Clone, PartialEq)]
pub struct StandaloneRecordUpdatePayload {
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

#[derive(Debug, Clone, PartialEq)]
pub struct TransferCreatePayload {
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount: String,
    pub currency: String,
    pub note: String,
    pub commission_amount: String,
    pub commission_currency: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransferUpdatePayload {
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount: String,
    pub currency: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WalletCreatePayload {
    pub name: String,
    pub currency: String,
    pub initial_balance: String,
    pub allow_negative: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WalletProfileUpdatePayload {
    pub wallet_id: i64,
    pub name: String,
    pub color: String,
    pub icon: String,
    /// Turning it off leaves a balance below zero as it is; only further spending is refused.
    pub allow_negative: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurrencyTransferCreatePayload {
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub amount: String,
    pub amount_currency: String,
    pub note: String,
    pub commission_amount: String,
    pub commission_currency: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurrencyTransferRow {
    pub id: i64,
    pub from_wallet_id: i64,
    pub to_wallet_id: i64,
    pub date: String,
    pub source_amount: i64,
    pub source_currency: String,
    pub target_amount: i64,
    pub target_currency: String,
    pub conversion_rate: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurrencyRatePayload {
    pub base_currency: String,
    pub currency: String,
    pub rate: String,
    pub effective_date: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurrencyRateRow {
    pub id: i64,
    pub base_currency: String,
    pub currency: String,
    pub rate: f64,
    pub rate_text: String,
    pub effective_date: String,
    pub source: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurrencyTransferQuoteRow {
    pub source_amount: i64,
    pub source_currency: String,
    pub target_amount: i64,
    pub target_currency: String,
    pub conversion_rate: String,
    pub source_rate: String,
    pub target_rate: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CategoryMetricRow {
    pub category: String,
    pub total_base: f64,
    pub record_count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TagMetricRow {
    pub tag: String,
    pub color: String,
    pub total_base: f64,
    pub record_count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TagCoverageRow {
    pub tagged_count: i64,
    pub total_count: i64,
    pub coverage_pct: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthlySummaryRow {
    pub month: String,
    pub income: f64,
    pub expenses: f64,
    pub cashflow: f64,
    pub savings_rate: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthlyCashflowRow {
    pub month: String,
    pub income: f64,
    pub expenses: f64,
    pub cashflow: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthlyCumulativeRow {
    pub month: String,
    pub cumulative_income: f64,
    pub cumulative_expenses: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetWorthDeltaRow {
    pub month: String,
    pub running_delta: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricsPeriodSnapshot {
    pub savings_rate: f64,
    pub burn_rate: f64,
    pub spending_by_category: Vec<CategoryMetricRow>,
    pub income_by_category: Vec<CategoryMetricRow>,
    pub spending_by_tag: Vec<TagMetricRow>,
    pub tag_coverage: TagCoverageRow,
    pub monthly_summary: Vec<MonthlySummaryRow>,
    pub monthly_cashflow: Vec<MonthlyCashflowRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricsRefreshSnapshot {
    pub savings_rate: f64,
    pub burn_rate: f64,
    pub spending_by_category: Vec<CategoryMetricRow>,
    pub income_by_category: Vec<CategoryMetricRow>,
    pub spending_by_tag: Vec<TagMetricRow>,
    pub monthly_summary: Vec<MonthlySummaryRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsFilters {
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

/// Analytics money fields are base-currency minor units; `burn_rate` is minor units per day.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsSummary {
    pub net_worth_base: i64,
    pub savings_rate: f64,
    pub burn_rate: i64,
    pub average_monthly_income: i64,
    pub average_monthly_expenses: i64,
    pub year_income: i64,
    pub year_expense: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsCapitalPoint {
    pub month: String,
    pub balance_base: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsBreakdownRow {
    pub label: String,
    pub amount_base: i64,
    pub record_count: i64,
    /// The records this figure adds up, as in every `*filter` below. `None` when no filter
    /// gives exactly this sum (zero, "Other", current rates), so there is nothing to open.
    pub filter: Option<RecordFilterPayload>,
    pub color: String,
    pub is_other: bool,
    pub details: Vec<AnalyticsBreakdownDetail>,
    /// An amount without a rate is missing from `amount_base`.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsBreakdownDetail {
    pub label: String,
    pub amount_base: i64,
    pub record_count: i64,
    pub filter: Option<RecordFilterPayload>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsMonthlyRow {
    pub month: String,
    pub income_base: i64,
    pub expenses_base: i64,
    pub cashflow_base: i64,
    pub savings_rate: f64,
    pub income_filter: Option<RecordFilterPayload>,
    pub expenses_filter: Option<RecordFilterPayload>,
    pub cashflow_filter: Option<RecordFilterPayload>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsDailyRow {
    pub day: String,
    pub income_base: i64,
    pub expenses_base: i64,
    pub income_filter: Option<RecordFilterPayload>,
    pub expenses_filter: Option<RecordFilterPayload>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsSnapshot {
    /// Currencies without a rate whose amounts the figures of the records leave out.
    pub missing_rates: Vec<String>,
    /// The same for `capital` and the net worth. They count every wallet and record whatever
    /// the filters are, and opening balances at today's rate even in the fixed mode.
    pub capital_missing_rates: Vec<String>,
    pub summary: AnalyticsSummary,
    pub capital: Vec<AnalyticsCapitalPoint>,
    pub categories: Vec<AnalyticsBreakdownRow>,
    pub grouped_categories: Vec<AnalyticsBreakdownRow>,
    pub tags: Vec<AnalyticsBreakdownRow>,
    pub infographic_categories: Vec<AnalyticsBreakdownRow>,
    pub monthly: Vec<AnalyticsMonthlyRow>,
    pub daily: Vec<AnalyticsDailyRow>,
    pub infographic_monthly: Vec<AnalyticsMonthlyRow>,
    pub infographic_daily: Vec<AnalyticsDailyRow>,
    pub suggested_categories: Vec<String>,
    pub suggested_tags: Vec<String>,
    pub infographic_months: Vec<String>,
    pub infographic_years: Vec<String>,
}

mod analytics;
mod audit;
mod metrics;
mod planning;
mod record_filter;
mod record_links;
mod reporting;
mod timeline;

pub use analytics::{
    analytics_generate, analytics_list_categories, analytics_list_months, analytics_list_tags,
    analytics_list_years,
};
pub use record_filter::RecordFilterPayload;
pub use record_links::{
    RecordLinks, debt_keys, debt_payment_record_keys, record_links, template_name,
    template_keys, template_payment_filters,
};
pub use audit::{AuditFindingRow, audit_run, audit_run_for_date};
pub use dashboard::{
    AssetBreakdownPayload, AssetPayload, AssetSnapshotUpdatePayload, CapitalPointPayload,
    DashboardPayload, GoalAmount, GoalDraft, GoalMoney, GoalPayload, ensure_goal_sources_schema,
    goal_add, goal_amount, goal_update, asset_add_snapshot, asset_activate, asset_add_snapshots_bulk,
    asset_create, asset_deactivate, asset_delete, asset_erase, asset_rows, asset_update, dashboard_payload, goal_create, goal_delete,
    goal_rows, goal_set_completed,
};
pub use metrics::{
    metrics_burn_rate, metrics_income_by_category, metrics_monthly_summary,
    metrics_period_snapshot, metrics_refresh_snapshot, metrics_savings_rate,
    metrics_spending_by_category, metrics_spending_by_tag, metrics_tag_coverage,
};
pub use planning::{
    BudgetCreatePayload, BudgetPayload, BudgetResultPayload, DebtCreatePayload, DebtPayload,
    DebtPaymentPayload, DebtPaymentRequestPayload, DebtRecalculatePayload, DebtRecordPayload, DebtUpdatePayload,
    DistributionItemPayload, DistributionMonthlyPayload, DistributionSubitemPayload,
    DistributionValidationRow, FrozenDistributionPayload, budget_batch_spent_minor, budget_create,
    budget_delete, budget_overlap_exists, budget_replace_rows, budget_results, budget_rows,
    budget_spent_minor, budget_update_limit, debt_close_validated, debt_create,
    debt_create_obligation, debt_delete, debt_delete_payment, debt_overpaid_minor, debt_payment_rows,
    debt_payment_total_minor, debt_recalculate_payload, debt_register_payment,
    debt_register_payment_validated, debt_register_write_off_validated, debt_replace_rows,
    debt_rows, debt_update, debt_validate_payment_amount, distribution_available_months,
    distribution_create_item, distribution_create_subitem, distribution_delete_item,
    distribution_delete_subitem, distribution_freeze_closed_months, distribution_frozen_rows,
    distribution_history_months, distribution_is_month_auto_fixed, distribution_is_month_fixed,
    distribution_item_rows, distribution_monthly_payload, distribution_net_income_for_period,
    distribution_replace_frozen_rows, distribution_replace_structure, distribution_subitem_rows,
    distribution_unfreeze_month, distribution_update_item, distribution_update_item_name,
    distribution_update_item_order, distribution_update_item_pct, distribution_update_subitem,
    distribution_update_subitem_name, distribution_update_subitem_order,
    distribution_update_subitem_pct, distribution_validate_structure,
    distribution_write_frozen_row,
};
pub use reporting::{
    ReportCategoryRow, ReportDebtRow, ReportExportResult, ReportFilters, ReportMonthlyRow,
    ReportOperationRow, ReportPdfTheme, ReportResult, ReportSummary, ReportTagRow,
    ReportTransferRow, report_export_csv, report_export_pdf, report_export_pdf_themed,
    report_export_xlsx, report_generate,
};
pub use timeline::{
    timeline_cumulative_income_expense, timeline_monthly_cashflow,
    timeline_net_worth_monthly_deltas,
};

use connection_pool::StorageConnection;
pub use connection_pool::{
    storage_close_idle_connections, storage_release_ledger, storage_set_connection_pooling,
};

pub(crate) fn sqlite_err(err: rusqlite::Error) -> String {
    format!("sqlite error: {err}")
}

fn open_sqlite_connection(db_path: &str) -> StorageResult<StorageConnection> {
    connection_pool::connect(db_path, |conn| {
        // Write transactions take the write lock up front, so a concurrent writer
        // (the LAN sync server applying or journaling changes) makes them wait
        // for the busy timeout instead of failing with "database is locked" when
        // a read lock cannot be upgraded.
        conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    })
}

const INITIAL_SCHEMA: &str = include_str!("../../../../db/schema.sql");

/// Create a missing database and initialize the current base schema.
pub fn initialize_database(db_path: &str) -> StorageResult<()> {
    if let Some(parent) = Path::new(db_path)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create database directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let created = !Path::new(db_path).exists();
    let conn = open_sqlite_connection(db_path)?;
    data_version::refuse_newer(&conn)?;
    bring_up_to_date(&conn, created)
}

/// The base schema of this build and the rows no ledger is without.
fn bring_up_to_date(conn: &Connection, created: bool) -> StorageResult<()> {
    conn.execute_batch(INITIAL_SCHEMA).map_err(sqlite_err)?;
    ensure_currency_refresh_schema(conn)?;
    ensure_transfer_currency_columns_on_conn(conn)?;
    ensure_wallet_profile_schema(conn)?;
    ensure_mandatory_confirm_schema(conn)?;
    dashboard::ensure_asset_history_schema(conn)?;
    ensure_goal_sources_schema(conn)?;
    link_earlier_payments_once(conn)?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_meta (key, value) VALUES ('base_currency', 'KZT')",
        [],
    )
    .map_err(sqlite_err)?;
    let has_system_wallet: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM wallets WHERE system = 1 OR id = 1)",
            [],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    if !has_system_wallet {
        conn.execute(
            "INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active)
             VALUES (1, 'Main Wallet', 'KZT', 0, 0, 1, 0, 1)",
            [],
        )
        .map_err(sqlite_err)?;
    }
    if created {
        mark_initial_setup_pending(conn)?;
    }
    data_version::mark_current(conn)
}

thread_local! {
    static READ_CONNECTIONS: RefCell<HashMap<String, StorageConnection>> = RefCell::new(HashMap::new());
}

pub(crate) fn with_cached_read_connection<T>(
    db_path: &str,
    callback: impl FnOnce(&Connection) -> StorageResult<T>,
) -> StorageResult<T> {
    // The pool already spares the reopening, and it can close what it holds; a connection kept
    // by a thread would hold the file open for as long as the thread lives.
    if connection_pool::pooling() {
        let conn = open_sqlite_connection(db_path)?;
        return callback(&conn);
    }
    READ_CONNECTIONS.with(|connections| {
        let mut connections = connections.borrow_mut();
        if !connections.contains_key(db_path) {
            connections.insert(db_path.to_owned(), open_sqlite_connection(db_path)?);
        }
        let conn = connections
            .get(db_path)
            .ok_or_else(|| "sqlite connection cache miss".to_owned())?;
        callback(conn)
    })
}

pub fn storage_clear_read_connection_cache() {
    READ_CONNECTIONS.with(|connections| {
        connections.borrow_mut().clear();
    });
}

pub(crate) fn minor_amount_expr(column: &str) -> String {
    format!(
        "CASE \
         WHEN {column}_minor IS NOT NULL \
         AND ({column}_minor != 0 OR ROUND({column}, 2) = 0) \
         THEN {column}_minor \
         ELSE CAST(ROUND({column} * 100.0) AS INTEGER) \
         END"
    )
}

pub(crate) fn signed_minor_amount_expr(column: &str, type_column: &str) -> String {
    let amount_expr = minor_amount_expr(column);
    format!("CASE WHEN {type_column} = 'income' THEN {amount_expr} ELSE -{amount_expr} END")
}

pub(crate) fn round_money(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub(crate) fn limit_clause(limit: Option<i64>) -> String {
    match limit {
        Some(value) if value >= 0 => format!(" LIMIT {value}"),
        _ => String::new(),
    }
}

pub(crate) fn table_has_column(
    conn: &Connection,
    table: &str,
    column: &str,
) -> StorageResult<bool> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_err)?;
    for row in rows {
        if row.map_err(sqlite_err)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A stored amount in minor units: the `_minor` column when it is set, otherwise the
/// stored two-decimal value.
fn money_minor_from_sql_row(
    row: &rusqlite::Row<'_>,
    real_index: usize,
    minor_index: usize,
) -> rusqlite::Result<i64> {
    let minor_value: Option<i64> = row.get(minor_index)?;
    match minor_value {
        Some(minor) => Ok(minor),
        None => row.get::<_, f64>(real_index).map(money::to_minor),
    }
}

fn rate_value_from_sql_row(
    row: &rusqlite::Row<'_>,
    real_index: usize,
    text_index: usize,
) -> rusqlite::Result<f64> {
    let rate_text = row.get::<_, Option<String>>(text_index)?;
    if let Some(text) = rate_text {
        if text.trim().is_empty() {
            row.get::<_, f64>(real_index)
        } else {
            rate_float_from_text(text.trim()).map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    text_index,
                    rusqlite::types::Type::Text,
                    Box::new(std::io::Error::other(err)),
                )
            })
        }
    } else {
        row.get::<_, f64>(real_index)
    }
}

/// The first columns are those of the Tkinter build. The `target_*` and `conversion_rate` columns are
/// filled only for a transfer whose two sides differ (another currency on the receiving side).
const OPERATION_TABULAR_HEADERS: [&str; 21] = [
    "date",
    "type",
    "wallet_id",
    "category",
    "amount_original",
    "currency",
    "rate_at_operation",
    "amount_base",
    "description",
    "tags",
    "period",
    "record_id",
    "related_debt_id",
    "transfer_id",
    "from_wallet_id",
    "to_wallet_id",
    "target_amount",
    "target_currency",
    "target_rate",
    "target_amount_base",
    "conversion_rate",
];
const OPERATION_XLSX_AMOUNT_COLUMNS: [usize; 6] = [4, 6, 7, 16, 18, 19];
const OPERATION_XLSX_INTEGER_COLUMNS: [usize; 6] = [2, 11, 12, 13, 14, 15];
const MAX_OPERATION_CSV_FILE_SIZE: u64 = 10 * 1024 * 1024;
const MAX_OPERATION_CSV_ROWS: usize = 200_000;
const MANDATORY_TABULAR_HEADERS: [&str; 10] = [
    "type",
    "date",
    "wallet_id",
    "category",
    "amount_original",
    "currency",
    "rate_at_operation",
    "amount_base",
    "description",
    "period",
];
const MANDATORY_XLSX_AMOUNT_COLUMNS: [usize; 3] = [4, 6, 7];
const MANDATORY_XLSX_INTEGER_COLUMNS: [usize; 1] = [2];
const MAX_MANDATORY_IMPORT_FILE_SIZE: u64 = 10 * 1024 * 1024;
const MAX_MANDATORY_IMPORT_ROWS: usize = 200_000;

#[derive(Debug, Clone)]
struct ParsedOperationCsvRecord {
    source_record_id: Option<i64>,
    related_debt_id: Option<i64>,
    debt_link: Option<DebtLinkImport>,
    record_type: String,
    date: String,
    wallet_id: i64,
    amount_original: f64,
    amount_original_minor: i64,
    currency: String,
    rate_text: String,
    rate: f64,
    amount_base: f64,
    amount_base_minor: i64,
    category: String,
    note: String,
    period: Option<String>,
    tags: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedOperationCsvTransfer {
    logical_id: i64,
    from_wallet_id: i64,
    to_wallet_id: i64,
    date: String,
    amount: f64,
    amount_minor: i64,
    currency: String,
    rate_text: String,
    rate: f64,
    amount_base_minor: i64,
    /// The receiving side of a transfer between currencies; `None` when both sides are equal.
    target: Option<ParsedTransferTarget>,
    note: String,
}

#[derive(Debug, Clone)]
struct ParsedTransferTarget {
    amount: f64,
    amount_minor: i64,
    currency: String,
    rate_text: String,
    rate: f64,
    amount_base_minor: i64,
    conversion_rate_text: String,
}

#[derive(Debug, Clone, Default)]
struct OperationCsvPlan {
    rows: Vec<ParsedOperationCsvRow>,
    imported: i64,
    skipped: i64,
    errors: Vec<String>,
    has_blocking_errors: bool,
}

#[derive(Debug, Clone)]
struct ParsedMandatoryTemplate {
    wallet_id: i64,
    amount_original: f64,
    amount_original_minor: i64,
    currency: String,
    rate_text: String,
    rate: f64,
    amount_base: f64,
    amount_base_minor: i64,
    category: String,
    note: String,
    period: String,
    date: String,
}

#[derive(Debug, Clone, Default)]
struct MandatoryImportPlan {
    templates: Vec<ParsedMandatoryTemplate>,
    imported: i64,
    skipped: i64,
    errors: Vec<String>,
    has_blocking_errors: bool,
}

#[derive(Debug, Clone)]
enum ParsedOperationCsvRow {
    Record(ParsedOperationCsvRecord),
    Transfer(ParsedOperationCsvTransfer),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DebtLinkImportKind {
    Opening,
    RemapPayment {
        payment_id: i64,
        previous_record_id: Option<i64>,
    },
    RecreateDeletedPayment {
        operation_type: String,
    },
}

/// What a debt-linked row is in this ledger.
#[derive(Debug, Clone)]
struct DebtLinkImport {
    kind: DebtLinkImportKind,
    /// The record the row takes the place of. The row's own `record_id` may be out of date:
    /// records are renumbered by date, so an earlier-dated operation moves every later one.
    replaced_record_id: Option<i64>,
}

struct DebtRecordRemap {
    old_record_id: Option<i64>,
    new_record_id: i64,
    debt_id: i64,
    kind: DebtLinkImportKind,
    principal_paid_minor: i64,
    payment_date: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DebtPaymentImportMatch {
    payment_id: i64,
    previous_record_id: Option<i64>,
}

/// `debt_payments` row: id, operation type, principal paid (minor), write-off flag, payment date.
type DebtPaymentRow = (i64, String, i64, i64, String);

const RECORD_SELECT: &str = "SELECT
    id,
    type,
    date,
    wallet_id,
    transfer_id,
    related_debt_id,
    amount_original,
    amount_original_minor,
    currency,
    rate_at_operation,
    rate_at_operation_text,
    amount_base,
    amount_base_minor,
    category,
    note,
    period
 FROM records";

/// Daily balance series of one active wallet, in the base currency at current rates.
///
/// `points` holds one `(YYYY-MM-DD, balance)` pair per day of the window, oldest first.
/// The last point always equals the wallet's current balance from
/// [`wallet_current_balance_rows`] (records dated after `end_date` are folded into it).
/// `points` is empty when a current rate needed by this wallet is missing; the wallet's
/// [`WalletCurrentBalanceRow`] says which.
#[derive(Debug, Clone, PartialEq)]
pub struct WalletBalanceSeriesRow {
    pub wallet_id: i64,
    pub currency: String,
    /// Daily balances in minor units of `currency`.
    pub points: Vec<(String, i64)>,
}

struct ResolvedCurrencyTransfer {
    source_amount_minor: i64,
    target_amount_minor: i64,
    source_currency: String,
    target_currency: String,
    source_rate: String,
    target_rate: String,
    conversion_rate: String,
}

struct CurrencyTransferValidation {
    commission_minor: i64,
    commission_currency: String,
    commission_base_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationSuggestions {
    pub tags: Vec<String>,
    pub income_categories: Vec<String>,
    pub expense_categories: Vec<String>,
    pub notes: Vec<String>,
    pub income_notes: Vec<String>,
    pub expense_notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct TransferLinkedRecordIds {
    expense_record_id: i64,
    income_record_id: i64,
}

struct TransferCommissionMarker {
    record_type: String,
    date: String,
    wallet_id: i64,
    category: String,
    note: String,
}

/// Ё and the Kazakh letters outside `А..=я`. Keep in sync with the Kotlin `TagValidation`
/// and Python `utils/records/tags.py` tag contracts.
const EXTRA_CYRILLIC_TAG_LETTERS: &str = "ЁёӘәҒғҚқҢңӨөҰұҮүҺһІі";

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn report_exports_keep_operation_and_transfer_sections() {
        let db_path = create_balance_test_db();
        let csv_path = temp_test_path("ledgera_report", "csv");
        let xlsx_path = temp_test_path("ledgera_report", "xlsx");
        let pdf_path = temp_test_path("ledgera_report", "pdf");
        let filters = ReportFilters {
            period_start: Some("2026-01-01".to_owned()),
            period_end: Some("2026-01-04".to_owned()),
            ..ReportFilters::default()
        };

        report_export_csv(&db_path, &filters, csv_path.to_str().unwrap()).unwrap();
        let mut reader = ::csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_path(&csv_path)
            .unwrap();
        let rows: Vec<::csv::StringRecord> = reader.records().map(Result::unwrap).collect();
        assert!(!rows.is_empty());
        let transfer_section = rows
            .iter()
            .position(|row| row.get(1) == Some("Transfers"))
            .expect("CSV transfer section");
        assert!(rows[..transfer_section].iter().all(|row| row.len() == 13));
        assert_eq!(rows[transfer_section + 1].len(), 13);
        assert_eq!(rows[1].get(4), Some("Tags"));
        // Amounts are written in major units with two decimals, not as minor units.
        // The opening balance of the deactivated wallet (999) counts, as in the Python report.
        assert_eq!(rows[3].get(3), Some("2499.00"));
        assert_eq!(rows[4].get(3), Some("-25.00"));
        assert_eq!(rows[8].get(3), Some("2624.00"));
        let transfer_row = &rows[transfer_section + 2];
        assert_eq!(transfer_row.get(3), Some("300.00 KZT"));
        assert_eq!(transfer_row.get(8), Some("300.00"));

        report_export_xlsx(&db_path, &filters, xlsx_path.to_str().unwrap()).unwrap();
        let mut workbook = open_workbook_auto(&xlsx_path).unwrap();
        assert_eq!(
            workbook.sheet_names(),
            vec!["Report", "Transfers", "By Tag", "Yearly Report"]
        );
        let report_range = workbook.worksheet_range("Report").unwrap();
        assert_eq!(
            report_range.get_value((1, 4)).map(xlsx_cell_to_string),
            Some("Tags".to_owned())
        );

        report_export_pdf(&db_path, &filters, pdf_path.to_str().unwrap()).unwrap();
        let pdf = fs::read(&pdf_path).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(String::from_utf8_lossy(&pdf).contains("/Type0"));

        // A themed export (any palette, malformed colors fall back) still yields a valid PDF.
        let themed = ReportPdfTheme {
            primary: "#5E4B8B".to_owned(),
            primary_container: "e8deff".to_owned(),
            outline: "not-a-color".to_owned(),
            ..ReportPdfTheme::default()
        };
        report_export_pdf_themed(&db_path, &filters, pdf_path.to_str().unwrap(), &themed)
            .unwrap();
        assert!(fs::read(&pdf_path).unwrap().starts_with(b"%PDF-"));

        let grouped_csv_path = temp_test_path("ledgera_grouped_report", "csv");
        let grouped_xlsx_path = temp_test_path("ledgera_grouped_report", "xlsx");
        let grouped_pdf_path = temp_test_path("ledgera_grouped_report", "pdf");
        let grouped_filters = ReportFilters {
            group_by_category: true,
            ..filters.clone()
        };
        report_export_csv(
            &db_path,
            &grouped_filters,
            grouped_csv_path.to_str().unwrap(),
        )
        .unwrap();
        let mut grouped_reader = ::csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_path(&grouped_csv_path)
            .unwrap();
        let grouped_rows: Vec<::csv::StringRecord> =
            grouped_reader.records().map(Result::unwrap).collect();
        assert!(!grouped_rows.is_empty());
        let grouped_transfer_section = grouped_rows
            .iter()
            .position(|row| row.get(1) == Some("Transfers"))
            .expect("grouped CSV transfer section");
        assert!(grouped_rows[..grouped_transfer_section]
            .iter()
            .all(|row| row.len() == 13));
        assert_eq!(grouped_rows[grouped_transfer_section + 1].len(), 13);
        report_export_xlsx(
            &db_path,
            &grouped_filters,
            grouped_xlsx_path.to_str().unwrap(),
        )
        .unwrap();
        let grouped_workbook = open_workbook_auto(&grouped_xlsx_path).unwrap();
        assert_eq!(grouped_workbook.sheet_names(), vec!["Report", "Transfers"]);
        report_export_pdf(
            &db_path,
            &grouped_filters,
            grouped_pdf_path.to_str().unwrap(),
        )
        .unwrap();

        let _ = fs::remove_file(csv_path);
        let _ = fs::remove_file(xlsx_path);
        let _ = fs::remove_file(pdf_path);
        let _ = fs::remove_file(grouped_csv_path);
        let _ = fs::remove_file(grouped_xlsx_path);
        let _ = fs::remove_file(grouped_pdf_path);
        remove_test_db(&db_path);
    }

    #[test]
    fn initialized_schema_indexes_record_transfer_links() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_schema_index_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        {
            let conn = Connection::open(&db_path).unwrap();
            let plan: String = conn
                .query_row(
                    "EXPLAIN QUERY PLAN SELECT id FROM records WHERE transfer_id = 1",
                    [],
                    |row| row.get(3),
                )
                .unwrap();
            assert!(plan.contains("idx_records_transfer_id"), "{plan}");
        }
        remove_test_db(&db_path);
    }

    #[test]
    fn metrics_helpers_match_python_semantics() {
        let db_path = create_balance_test_db();
        assert_eq!(
            metrics_savings_rate(&db_path, "2026-01-01", "2026-01-31").unwrap(),
            62.5
        );
        assert_eq!(
            metrics_burn_rate(&db_path, "2026-01-01", "2026-01-31", 31).unwrap(),
            2.42
        );
        assert_eq!(
            metrics_spending_by_category(&db_path, "2026-01-01", "2026-01-31", Some(1)).unwrap()[0],
            CategoryMetricRow {
                category: "Food".to_owned(),
                total_base: 50.0,
                record_count: 1,
            }
        );
        assert_eq!(
            metrics_income_by_category(&db_path, "2026-01-01", "2026-01-31", None).unwrap()[0]
                .category,
            "Salary"
        );
        assert_eq!(
            metrics_spending_by_tag(&db_path, "2026-01-01", "2026-01-31", None).unwrap()[0],
            TagMetricRow {
                tag: "food".to_owned(),
                color: "".to_owned(),
                total_base: 50.0,
                record_count: 1,
            }
        );
        assert_eq!(
            metrics_tag_coverage(&db_path, "2026-01-01", "2026-01-31").unwrap(),
            TagCoverageRow {
                tagged_count: 1,
                total_count: 2,
                coverage_pct: 50.0,
            }
        );
        assert_eq!(
            metrics_monthly_summary(&db_path, None, None).unwrap()[0],
            MonthlySummaryRow {
                month: "2026-01".to_owned(),
                income: 200.0,
                expenses: 75.0,
                cashflow: 125.0,
                savings_rate: 62.5,
            }
        );
        let snapshot =
            metrics_period_snapshot(&db_path, "2026-01-01", "2026-01-31", 31, Some(1), Some(1))
                .unwrap();
        assert_eq!(snapshot.savings_rate, 62.5);
        assert_eq!(snapshot.burn_rate, 2.42);
        assert_eq!(snapshot.spending_by_category.len(), 1);
        assert_eq!(snapshot.income_by_category[0].category, "Salary");
        assert_eq!(snapshot.spending_by_tag[0].tag, "food");
        assert_eq!(snapshot.tag_coverage.coverage_pct, 50.0);
        assert_eq!(snapshot.monthly_summary[0].cashflow, 125.0);
        assert_eq!(snapshot.monthly_cashflow[0].cashflow, 125.0);
        remove_test_db(&db_path);
    }

    #[test]
    fn timeline_helpers_match_python_semantics() {
        let db_path = create_balance_test_db();
        assert_eq!(
            timeline_monthly_cashflow(&db_path, None, None).unwrap()[0],
            MonthlyCashflowRow {
                month: "2026-01".to_owned(),
                income: 200.0,
                expenses: 75.0,
                cashflow: 125.0,
            }
        );
        assert_eq!(
            timeline_cumulative_income_expense(&db_path).unwrap()[0],
            MonthlyCumulativeRow {
                month: "2026-01".to_owned(),
                cumulative_income: 200.0,
                cumulative_expenses: 75.0,
            }
        );
        assert_eq!(
            timeline_net_worth_monthly_deltas(&db_path).unwrap()[0],
            NetWorthDeltaRow {
                month: "2026-01".to_owned(),
                running_delta: 125.0,
            }
        );
        remove_test_db(&db_path);
    }
}
