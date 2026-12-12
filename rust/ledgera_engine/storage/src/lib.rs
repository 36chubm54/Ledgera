mod backup;
mod csv;
mod currency_refresh;
mod dashboard;
mod excel;
pub mod sync_metadata;
mod tag_palette;
mod wallet_profile;
mod write_unit;
mod wallets;
mod transfers;
mod operations;
mod tabular_io;
mod mandatory;
mod records;
mod currency;
mod tags;
mod renumber;
mod dates;

pub use wallets::*;
pub use transfers::*;
pub use operations::*;
pub use tabular_io::*;
pub use mandatory::*;
pub use records::*;
pub use currency::*;
pub use tags::*;
use renumber::*;
pub use dates::*;

use write_unit::{IdSequence, Setup};

pub use backup::{
    FullBackupResult, export_full_backup_json, import_full_backup_json, preview_full_backup_json,
};
use calamine::{Data, Reader, open_workbook_auto};
use csv::{normalize_tabular_key, read_csv_rows, write_csv_rows};
pub use currency_refresh::{
    CurrencyProviderDefinitionPayload, CurrencyProviderDefinitionRow,
    CurrencyProviderSettingPayload, CurrencyProviderSettingRow, CurrencyProviderTestResultRow,
    CurrencyRateSnapshotPayload, CurrencyRateSnapshotRow, CurrencyRefreshRequestPayload,
    CurrencyRefreshResultRow, CurrencyRefreshRunPayload, CurrencyRefreshStatusRow, ProviderRate,
    SUPPORTED_CURRENCY_PROVIDER_NAMES, activate_currency_provider_definition,
    currency_provider_definition_rows, currency_provider_setting_rows, currency_rate_snapshot_rows,
    delete_currency_provider_definition, ensure_currency_refresh_schema,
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
pub type WalletBalanceRow = (i64, String, String, f64, f64);

#[derive(Debug, Clone, PartialEq)]
pub struct WalletRow {
    pub id: i64,
    pub name: String,
    pub currency: String,
    pub initial_balance: f64,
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
    pub amount_original: f64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub amount_base: f64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryExpenseRow {
    pub id: i64,
    pub wallet_id: i64,
    pub amount_original: f64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub amount_base: f64,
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
    pub rate_at_operation: String,
    pub amount_base: String,
    pub category: String,
    pub note: String,
    pub period: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryTemplateUpdatePayload {
    pub wallet_id: i64,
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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MandatoryAutoPayResult {
    pub created_records: Vec<RecordRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordRow {
    pub id: i64,
    pub record_type: String,
    pub date: String,
    pub wallet_id: i64,
    pub transfer_id: Option<i64>,
    pub related_debt_id: Option<i64>,
    pub amount_original: f64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub amount_base: f64,
    pub category: String,
    pub note: String,
    pub period: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordFilterPayload {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub wallet_id: Option<i64>,
    pub record_type: Option<String>,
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
    pub source_amount: f64,
    pub source_currency: String,
    pub target_amount: f64,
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
    pub source_amount: f64,
    pub source_currency: String,
    pub target_amount: f64,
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

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsSummary {
    pub net_worth_base: f64,
    pub savings_rate: f64,
    pub burn_rate: f64,
    pub average_monthly_income: f64,
    pub average_monthly_expenses: f64,
    pub year_income: f64,
    pub year_expense: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsCapitalPoint {
    pub month: String,
    pub balance_base: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsBreakdownRow {
    pub label: String,
    pub amount_base: f64,
    pub record_count: i64,
    pub color: String,
    pub is_other: bool,
    pub details: Vec<AnalyticsBreakdownDetail>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsBreakdownDetail {
    pub label: String,
    pub amount_base: f64,
    pub record_count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsMonthlyRow {
    pub month: String,
    pub income_base: f64,
    pub expenses_base: f64,
    pub cashflow_base: f64,
    pub savings_rate: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsDailyRow {
    pub day: String,
    pub income_base: f64,
    pub expenses_base: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyticsSnapshot {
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
mod reporting;
mod timeline;

pub use analytics::{
    analytics_generate, analytics_list_categories, analytics_list_months, analytics_list_tags,
    analytics_list_years,
};
pub use audit::{AuditFindingRow, audit_run, audit_run_for_date};
pub use dashboard::{
    AssetBreakdownPayload, AssetPayload, AssetSnapshotUpdatePayload, CapitalPointPayload,
    DashboardPayload, GoalPayload, asset_add_snapshot, asset_add_snapshots_bulk, asset_create,
    asset_rows, asset_set_active, asset_update, dashboard_payload, goal_create, goal_delete,
    goal_rows, goal_set_completed,
};
pub use metrics::{
    metrics_burn_rate, metrics_income_by_category, metrics_monthly_summary,
    metrics_period_snapshot, metrics_refresh_snapshot, metrics_savings_rate,
    metrics_spending_by_category, metrics_spending_by_tag, metrics_tag_coverage,
};
pub use planning::{
    BudgetCreatePayload, BudgetPayload, BudgetResultPayload, DebtCreatePayload, DebtPayload,
    DebtPaymentPayload, DebtPaymentRequestPayload, DebtRecalculatePayload, DebtRecordPayload,
    DistributionItemPayload, DistributionMonthlyPayload, DistributionSubitemPayload,
    DistributionValidationRow, FrozenDistributionPayload, budget_batch_spent_minor, budget_create,
    budget_delete, budget_overlap_exists, budget_replace_rows, budget_results, budget_rows,
    budget_spent_minor, budget_update_limit, debt_close_validated, debt_create,
    debt_create_obligation, debt_delete, debt_delete_payment, debt_payment_rows,
    debt_payment_total_minor, debt_recalculate_payload, debt_register_payment,
    debt_register_payment_validated, debt_register_write_off_validated, debt_replace_rows,
    debt_rows, debt_validate_payment_amount, distribution_available_months,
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
    ReportOperationRow, ReportResult, ReportSummary, ReportTagRow, ReportTransferRow,
    report_export_csv, report_export_pdf, report_export_xlsx, report_generate,
};
pub use timeline::{
    timeline_cumulative_income_expense, timeline_monthly_cashflow,
    timeline_net_worth_monthly_deltas,
};

pub(crate) fn sqlite_err(err: rusqlite::Error) -> String {
    format!("sqlite error: {err}")
}

fn open_sqlite_connection(db_path: &str) -> StorageResult<Connection> {
    let mut conn = Connection::open(db_path).map_err(sqlite_err)?;
    // Write transactions take the write lock up front, so a concurrent writer
    // (the LAN sync server applying or journaling changes) makes them wait
    // for the busy timeout instead of failing with "database is locked" when
    // a read lock cannot be upgraded.
    conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    Ok(conn)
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
    let conn = open_sqlite_connection(db_path)?;
    conn.execute_batch(INITIAL_SCHEMA).map_err(sqlite_err)?;
    ensure_currency_refresh_schema(&conn)?;
    ensure_transfer_currency_columns_on_conn(&conn)?;
    ensure_wallet_profile_schema(&conn)?;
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
    Ok(())
}

thread_local! {
    static READ_CONNECTIONS: RefCell<HashMap<String, Connection>> = RefCell::new(HashMap::new());
}

pub(crate) fn with_cached_read_connection<T>(
    db_path: &str,
    callback: impl FnOnce(&Connection) -> StorageResult<T>,
) -> StorageResult<T> {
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

fn money_value_from_sql_row(
    row: &rusqlite::Row<'_>,
    real_index: usize,
    minor_index: usize,
) -> rusqlite::Result<f64> {
    let minor_value: Option<i64> = row.get(minor_index)?;
    if let Some(minor) = minor_value {
        Ok(minor_to_money_value(minor))
    } else {
        row.get::<_, f64>(real_index)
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

const OPERATION_TABULAR_HEADERS: [&str; 16] = [
    "date",
    "type",
    "wallet_id",
    "category",
    "amount_original",
    "currency",
    "rate_at_operation",
    "amount_base",
    "note",
    "tags",
    "period",
    "record_id",
    "related_debt_id",
    "transfer_id",
    "from_wallet_id",
    "to_wallet_id",
];
const OPERATION_XLSX_AMOUNT_COLUMNS: [usize; 3] = [4, 6, 7];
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
    "note",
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
    debt_link_kind: Option<DebtLinkImportKind>,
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
    note: String,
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
/// `points` is empty when a current rate needed by this wallet is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct WalletBalanceSeriesRow {
    pub wallet_id: i64,
    pub currency: String,
    pub points: Vec<(String, f64)>,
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
struct TransferWallet {
    id: i64,
    allow_negative: bool,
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
mod tests {
    use super::*;

    #[test]
    fn tag_names_keep_kazakh_letters_and_yo() {
        assert_eq!(normalize_tag_name("#Қаржы"), "қаржы");
        assert_eq!(normalize_tag_name("ӘжеҒҢӨҰҮҺІ"), "әжеғңөұүһі");
        assert_eq!(normalize_tag_name("Ёлка"), "ёлка");
        assert_eq!(normalize_tag_name("12-34"), "");
        assert!(numeric_only_tag_names(&["#қ1".to_string()]).is_empty());
    }
    use rusqlite::Connection;
    use std::fs;
    use std::io::Read;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn create_balance_test_db() -> String {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_storage_test_{unique}.db"));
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
                id INTEGER PRIMARY KEY,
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
            CREATE TABLE records (
                id INTEGER PRIMARY KEY,
                type TEXT NOT NULL,
                date TEXT NOT NULL,
                wallet_id INTEGER NOT NULL,
                transfer_id INTEGER DEFAULT NULL,
                related_debt_id INTEGER DEFAULT NULL,
                amount_original REAL NOT NULL DEFAULT 0,
                amount_original_minor INTEGER DEFAULT NULL,
                currency TEXT NOT NULL DEFAULT 'KZT',
                rate_at_operation REAL NOT NULL DEFAULT 1,
                rate_at_operation_text TEXT DEFAULT NULL,
                amount_base REAL NOT NULL,
                amount_base_minor INTEGER DEFAULT NULL,
                category TEXT NOT NULL DEFAULT '',
                note TEXT NOT NULL DEFAULT '',
                period TEXT DEFAULT NULL
            );
            CREATE TABLE tags (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                color TEXT NOT NULL DEFAULT '',
                usage_count INTEGER NOT NULL DEFAULT 0,
                last_used_at TEXT DEFAULT NULL
            );
            CREATE TABLE record_tags (
                record_id INTEGER NOT NULL,
                tag_id INTEGER NOT NULL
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
            CREATE TABLE currency_rates (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                base_currency TEXT NOT NULL,
                currency TEXT NOT NULL,
                rate REAL NOT NULL,
                rate_text TEXT NOT NULL,
                effective_date TEXT NOT NULL,
                source TEXT NOT NULL DEFAULT 'manual',
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(base_currency, currency, effective_date)
            );
            ",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO wallets (
                id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
             ) VALUES (1, 'Cash', 'KZT', 1000.0, 100000, 1, 0, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO wallets (
                id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
             ) VALUES (2, 'Card', 'KZT', 500.0, 50000, 0, 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO wallets (
                id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
             ) VALUES (3, 'Inactive', 'KZT', 999.0, 99900, 0, 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO transfers (
                id, from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor,
                currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, note
             ) VALUES (
                1, 1, 2, '2026-01-04', 300.0, 30000,
                'KZT', 1.0, '1.000000', 300.0, 30000, 'Move to card'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO mandatory_expenses (
                id, wallet_id, amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
                category, note, period, date, auto_pay
             ) VALUES (
                1, 1, 40.0, 4000, 'KZT',
                1.0, '1.000000', 40.0, 4000,
                'Rent', 'Monthly rent', 'monthly', '2026-01-15', 1
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
             VALUES (1, 'income', '2026-01-01', 1, NULL, 200.0, 20000, 200.0, 20000, 'Salary', 'January')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
             VALUES (2, 'expense', '2026-01-02', 1, NULL, 50.0, 5000, 50.0, 5000, 'Food', 'Groceries')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
             VALUES (3, 'mandatory_expense', '2026-01-03', 2, NULL, 25.0, 2500, 25.0, 2500, 'Rent', 'Monthly')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor)
             VALUES (4, 'expense', '2026-01-04', 1, 1, 300.0, 30000, 300.0, 30000)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor)
             VALUES (5, 'income', '2026-01-04', 2, 1, 300.0, 30000, 300.0, 30000)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO tags (id, name) VALUES (1, 'food')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO record_tags (record_id, tag_id) VALUES (2, 1)",
            [],
        )
        .unwrap();
        path.to_string_lossy().into_owned()
    }

    fn temp_test_path(prefix: &str, extension: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("{prefix}_{unique}.{extension}"))
    }

    fn insert_test_debt(conn: &Connection, debt_id: i64, contact_name: &str) {
        conn.execute(
            "INSERT INTO debts (
                id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at
             )
             VALUES (?1, ?2, 'debt', 10000, 5000, 'KZT', 0.0, 'open', '2026-01-05')",
            (debt_id, contact_name),
        )
        .unwrap();
    }

    fn insert_test_debt_record_payment(
        conn: &Connection,
        debt_id: i64,
        record_id: i64,
        payment_id: i64,
        note: &str,
    ) {
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                ?1, 'income', '2026-01-05', 1, ?2,
                100.0, 10000, 'KZT', 1.0, '1.000000',
                100.0, 10000, 'Debt', ?3
             )",
            (record_id, debt_id, note),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (?1, ?2, ?3, 'create', 10000, 0, '2026-01-05')",
            (payment_id, debt_id, record_id),
        )
        .unwrap();
    }

    fn insert_test_debt_opening_record(
        conn: &Connection,
        debt_id: i64,
        record_id: i64,
        note: &str,
    ) {
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                ?1, 'income', '2026-01-05', 1, ?2,
                100.0, 10000, 'KZT', 1.0, '1.000000',
                100.0, 10000, 'Debt', ?3
             )",
            (record_id, debt_id, note),
        )
        .unwrap();
    }

    fn remove_test_db(path: &str) {
        let _ = fs::remove_file(PathBuf::from(path));
    }

    fn write_operation_xlsx_fixture(path: &std::path::Path, rows: &[Vec<&str>]) {
        let mut worksheet = StyledWorksheet::new_records_sheet(
            "Data",
            &OPERATION_TABULAR_HEADERS,
            &OPERATION_XLSX_AMOUNT_COLUMNS,
            &OPERATION_XLSX_INTEGER_COLUMNS,
        )
        .unwrap();
        for row in rows {
            let mut values = row
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>();
            if values.len() == 14 {
                values.insert(11, String::new());
                values.insert(12, String::new());
            }
            worksheet.append_row(&values).unwrap();
        }
        worksheet.save(path.to_str().unwrap()).unwrap();
    }

    fn write_mandatory_xlsx_fixture(path: &std::path::Path, rows: &[Vec<&str>]) {
        let mut worksheet = StyledWorksheet::new_records_sheet(
            "Mandatory",
            &MANDATORY_TABULAR_HEADERS,
            &MANDATORY_XLSX_AMOUNT_COLUMNS,
            &MANDATORY_XLSX_INTEGER_COLUMNS,
        )
        .unwrap();
        for row in rows {
            worksheet
                .append_row(
                    &row.iter()
                        .map(|value| value.to_string())
                        .collect::<Vec<_>>(),
                )
                .unwrap();
        }
        worksheet.save(path.to_str().unwrap()).unwrap();
    }

    fn xlsx_entry_text(path: &std::path::Path, entry_name: &str) -> String {
        let file = fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut entry = archive.by_name(entry_name).unwrap();
        let mut text = String::new();
        entry.read_to_string(&mut text).unwrap();
        text
    }

    #[test]
    fn balance_rows_return_active_wallets_only() {
        let db_path = create_balance_test_db();
        let rows = wallet_balance_rows(&db_path, Some("2026-01-03")).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0],
            (1, "Cash".to_owned(), "KZT".to_owned(), 1000.0, 150.0)
        );
        assert_eq!(
            rows[1],
            (2, "Card".to_owned(), "KZT".to_owned(), 500.0, -25.0)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn full_backup_round_trips_budgets_and_supports_legacy_scope_fields() {
        let db_path = create_balance_test_db();
        let backup_path = temp_test_path("ledgera_budget_backup", "json");
        update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 2,
                name: "Card profile".to_owned(),
                color: TAG_PALETTE[4].to_owned(),
                icon: "card".to_owned(),
            },
        )
        .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO budgets (
                id, category, start_date, end_date, limit_base, limit_base_minor,
                include_mandatory, scope_type, scope_value
             ) VALUES (7, 'Food', '2026-01-01', '2026-01-31', 100.0, 10000, 1, 'category', 'Food')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO mandatory_expenses (
                id, wallet_id, amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
                category, note, period, date, auto_pay
             ) VALUES (
                2, 1, 25.0, 2500, 'KZT',
                1.0, '1.000000', 25.0, 2500,
                'Food', 'Manual template', 'monthly', '', 0
             )",
            [],
        )
        .unwrap();
        drop(conn);
        let conn = Connection::open(&db_path).unwrap();
        ensure_currency_refresh_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO currency_refresh_runs (
                refresh_id, backend, requested_provider, selected_provider, status,
                effective_date, fetched_at, fallback_chain, diagnostic
             ) VALUES ('backup-refresh', 'rust', 'nbk', 'static', 'success',
                       '2026-01-01', '2026-01-01T10:00:00Z', 'nbk,static', '')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO currency_rate_snapshots (
                refresh_id, provider, base_currency, currency, rate, rate_text,
                effective_date, fetched_at, status, diagnostic
             ) VALUES ('backup-refresh', 'static', 'KZT', 'USD', 500.0, '500',
                       '2026-01-01', '2026-01-01T10:00:00Z', 'success', '')",
            [],
        )
        .unwrap();
        drop(conn);

        let exported = export_full_backup_json(&db_path, backup_path.to_str().unwrap()).unwrap();
        assert_eq!(exported.budget_rows, 1);
        assert!(exported.checksum.starts_with("sha256:"));
        let exported_text = fs::read_to_string(&backup_path).unwrap();
        let exported_json: serde_json::Value = serde_json::from_str(&exported_text).unwrap();
        for (before, after) in [
            ("\"format\"", "\"version\""),
            ("\"version\"", "\"base_currency\""),
            ("\"base_currency\"", "\"wallets\""),
            ("\"wallets\"", "\"records\""),
            ("\"records\"", "\"transfers\""),
            ("\"transfers\"", "\"currency_rates\""),
            ("\"currency_refresh_runs\"", "\"checksum\""),
        ] {
            assert!(
                exported_text.find(before).unwrap() < exported_text.find(after).unwrap(),
                "backup key {before} must precede {after}"
            );
        }
        assert_eq!(
            exported_json["currency_rate_snapshots"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            exported_json["currency_refresh_runs"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            preview_full_backup_json(&db_path, backup_path.to_str().unwrap())
                .unwrap()
                .budget_rows,
            1
        );

        budget_replace_rows(&db_path, &[]).unwrap();
        let imported = import_full_backup_json(&db_path, backup_path.to_str().unwrap()).unwrap();
        assert_eq!(imported.budget_rows, 1);
        assert_eq!(budget_rows(&db_path).unwrap()[0].id, 7);
        let restored_wallet = wallet_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|wallet| wallet.id == 2)
            .unwrap();
        assert_eq!(restored_wallet.name, "Card profile");
        assert_eq!(restored_wallet.color, TAG_PALETTE[4]);
        assert_eq!(restored_wallet.icon, "card");
        assert_eq!(currency_rate_snapshot_rows(&db_path).unwrap().len(), 1);
        assert_eq!(
            latest_currency_refresh_status(&db_path)
                .unwrap()
                .selected_provider,
            "static"
        );

        let legacy_path = temp_test_path("ledgera_legacy_budget_backup", "json");
        let mut payload: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&backup_path).unwrap()).unwrap();
        let budget = payload["budgets"][0].as_object_mut().unwrap();
        budget.remove("scope_type");
        budget.remove("scope_value");
        payload.as_object_mut().unwrap().remove("checksum");
        fs::write(&legacy_path, serde_json::to_vec(&payload).unwrap()).unwrap();
        let error = preview_full_backup_json(&db_path, legacy_path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("checksum is required"));

        let invalid_money_path = temp_test_path("ledgera_invalid_money_backup", "json");
        let mut invalid_money =
            serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&backup_path).unwrap())
                .unwrap();
        invalid_money["budgets"][0]["limit_base_minor"] = serde_json::json!(10001);
        invalid_money.as_object_mut().unwrap().remove("checksum");
        fs::write(
            &invalid_money_path,
            serde_json::to_vec(&invalid_money).unwrap(),
        )
        .unwrap();
        let error =
            preview_full_backup_json(&db_path, invalid_money_path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("checksum is required"));

        let tampered_path = temp_test_path("ledgera_tampered_backup", "json");
        let mut tampered =
            serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&backup_path).unwrap())
                .unwrap();
        tampered["budgets"][0]["limit_base"] = serde_json::json!(101.0);
        fs::write(&tampered_path, serde_json::to_vec(&tampered).unwrap()).unwrap();
        let error =
            preview_full_backup_json(&db_path, tampered_path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("checksum mismatch"));

        fs::remove_file(backup_path).ok();
        fs::remove_file(legacy_path).ok();
        fs::remove_file(invalid_money_path).ok();
        fs::remove_file(tampered_path).ok();
        remove_test_db(&db_path);
    }

    #[test]
    fn balance_row_returns_one_active_wallet() {
        let db_path = create_balance_test_db();
        assert_eq!(
            wallet_balance_row(&db_path, 1).unwrap().unwrap(),
            (1, "Cash".to_owned(), "KZT".to_owned(), 1000.0, -150.0)
        );
        assert!(wallet_balance_row(&db_path, 3).unwrap().is_none());
        assert!(wallet_balance_row(&db_path, 99).unwrap().is_none());
        assert!(wallet_balance_row(&db_path, 0).unwrap().is_none());
        remove_test_db(&db_path);
    }

    #[test]
    fn create_wallet_creates_active_non_system_wallet_with_minor_balance() {
        let db_path = create_balance_test_db();
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Savings".to_owned(),
                currency: "kzt".to_owned(),
                initial_balance: "10.005".to_owned(),
                allow_negative: true,
            },
        )
        .unwrap();

        assert_eq!(wallet.id, 4);
        assert_eq!(wallet.name, "Savings");
        assert_eq!(wallet.currency, "KZT");
        assert_eq!(wallet.initial_balance, 10.01);
        assert!(!wallet.system);
        assert!(wallet.allow_negative);
        assert!(wallet.is_active);
        assert_eq!(
            wallet_balance_rows(&db_path, None)
                .unwrap()
                .into_iter()
                .find(|row| row.0 == wallet.id)
                .unwrap(),
            (4, "Savings".to_owned(), "KZT".to_owned(), 10.01, 0.0)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn create_wallet_marks_first_wallet_as_system() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("DELETE FROM record_tags", []).unwrap();
        conn.execute("DELETE FROM records", []).unwrap();
        conn.execute("DELETE FROM mandatory_expenses", []).unwrap();
        conn.execute("DELETE FROM transfers", []).unwrap();
        conn.execute("DELETE FROM wallets", []).unwrap();
        conn.execute("DELETE FROM sqlite_sequence WHERE name = 'wallets'", [])
            .unwrap();
        drop(conn);

        let first = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Main".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let second = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Savings".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();

        assert_eq!(first.id, 1);
        assert!(first.system);
        assert_eq!(second.id, 2);
        assert!(!second.system);
        remove_test_db(&db_path);
    }

    #[test]
    fn create_wallet_rejects_duplicate_names_case_insensitively() {
        let db_path = create_balance_test_db();

        let first = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Savings".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let error = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: " savings ".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "5".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap_err();

        assert_eq!(first.name, "Savings");
        assert_eq!(error, "Wallet name already exists: savings");
        remove_test_db(&db_path);
    }

    #[test]
    fn create_wallet_rejects_invalid_inputs() {
        let db_path = create_balance_test_db();
        let request = WalletCreatePayload {
            name: "Savings".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        };

        assert!(
            create_wallet(
                &db_path,
                &WalletCreatePayload {
                    name: " ".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Wallet name is required")
        );
        assert!(
            create_wallet(
                &db_path,
                &WalletCreatePayload {
                    name: "x".repeat(101),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("100 characters or fewer")
        );
        assert!(
            create_wallet(
                &db_path,
                &WalletCreatePayload {
                    initial_balance: "-1".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Initial balance must be zero or a positive number")
        );
        assert!(
            create_wallet(
                &db_path,
                &WalletCreatePayload {
                    currency: "US".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("3 letters")
        );
        let foreign_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                currency: "USD".to_owned(),
                ..request
            },
        )
        .unwrap();
        assert_eq!(foreign_wallet.currency, "USD");
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_wallet_hard_deletes_zero_wallet_without_history() {
        let db_path = create_balance_test_db();
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Mistake".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();

        let result = delete_wallet(&db_path, wallet.id).unwrap();

        assert_eq!(result.wallet_id, wallet.id);
        assert_eq!(result.action, "hard_deleted");
        assert!(
            !wallet_list_rows(&db_path)
                .unwrap()
                .iter()
                .any(|row| row.id == wallet.id)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_wallet_hard_delete_normalizes_wallet_autoincrement_sequence() {
        let db_path = create_balance_test_db();
        let mistaken = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Mistake".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();

        assert_eq!(mistaken.id, 4);
        assert_eq!(
            delete_wallet(&db_path, mistaken.id).unwrap().action,
            "hard_deleted"
        );

        let corrected = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Corrected".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        assert_eq!(corrected.id, mistaken.id);
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_wallet_soft_deletes_zero_wallet_with_record_history() {
        let db_path = create_balance_test_db();
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Archive".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
             VALUES ('income', '2026-01-05', ?1, 10.0, 1000, 10.0, 1000, 'Test', 'In')",
            [wallet.id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
             VALUES ('expense', '2026-01-06', ?1, 10.0, 1000, 10.0, 1000, 'Test', 'Out')",
            [wallet.id],
        )
        .unwrap();
        drop(conn);

        let result = delete_wallet(&db_path, wallet.id).unwrap();

        assert_eq!(result.action, "soft_deleted");
        let wallet = wallet_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|row| row.id == wallet.id)
            .unwrap();
        assert!(!wallet.is_active);
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_wallet_rejects_missing_system_inactive_and_non_zero_wallets() {
        let db_path = create_balance_test_db();

        assert!(
            delete_wallet(&db_path, 99)
                .unwrap_err()
                .contains("Wallet not found: 99")
        );
        assert!(
            delete_wallet(&db_path, 1)
                .unwrap_err()
                .contains("System wallet cannot be deleted")
        );
        assert!(
            delete_wallet(&db_path, 3)
                .unwrap_err()
                .contains("Wallet already inactive: 3")
        );
        assert!(
            delete_wallet(&db_path, 2)
                .unwrap_err()
                .contains("Wallet with non-zero balance cannot be deleted")
        );

        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Initial".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "1".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        assert!(
            delete_wallet(&db_path, wallet.id)
                .unwrap_err()
                .contains("Wallet with non-zero balance cannot be deleted")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_wallet_treats_transfer_and_mandatory_rows_as_history() {
        let db_path = create_balance_test_db();
        let transfer_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "TransferArchive".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: true,
            },
        )
        .unwrap();
        let mandatory_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "MandatoryArchive".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO transfers (
                from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor,
                currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, note
             ) VALUES (?1, 1, '2026-01-07', 0.0, 0, 'KZT', 1.0, '1.000000', 0.0, 0, 'Zero transfer')",
            [transfer_wallet.id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO mandatory_expenses (
                wallet_id, amount_original, amount_original_minor, currency, rate_at_operation,
                rate_at_operation_text, amount_base, amount_base_minor, category, note,
                period, date, auto_pay
             ) VALUES (?1, 0.0, 0, 'KZT', 1.0, '1.000000', 0.0, 0, 'Zero', 'History', 'monthly', '2026-01-08', 0)",
            [mandatory_wallet.id],
        )
        .unwrap();
        drop(conn);

        assert_eq!(
            delete_wallet(&db_path, transfer_wallet.id).unwrap().action,
            "soft_deleted"
        );
        assert_eq!(
            delete_wallet(&db_path, mandatory_wallet.id).unwrap().action,
            "soft_deleted"
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_template_crud_add_to_records_and_id_normalization() {
        let db_path = create_balance_test_db();
        let created = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "25.255".to_owned(),
                currency: "kzt".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "25.255".to_owned(),
                category: "Utilities".to_owned(),
                note: "Internet".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-02-01".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(created.id, 2);
        assert_eq!(created.amount_base, 25.26);
        assert_eq!(created.currency, "KZT");
        assert!(created.auto_pay);

        let updated = mandatory_template_update(
            &db_path,
            created.id,
            &MandatoryTemplateUpdatePayload {
                wallet_id: 2,
                amount_base: "30".to_owned(),
                period: "weekly".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(updated.wallet_id, 2);
        assert_eq!(updated.amount_base, 30.0);
        assert_eq!(updated.period, "weekly");
        assert!(!updated.auto_pay);

        let record = mandatory_add_to_records(
            &db_path,
            &MandatoryAddToRecordsPayload {
                template_id: updated.id,
                date: "2026-02-10".to_owned(),
                wallet_id: 2,
            },
        )
        .unwrap();
        assert_eq!(record.record_type, "mandatory_expense");
        assert_eq!(record.category, "Utilities");
        assert_eq!(record.wallet_id, 2);

        assert!(mandatory_template_delete(&db_path, 1).unwrap());
        let templates = mandatory_expense_rows(&db_path).unwrap();
        assert_eq!(templates.len(), 1);
        assert_eq!(templates[0].id, 1);

        let recreated = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Mandatory".to_owned(),
                note: "Recreated".to_owned(),
                period: "daily".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(recreated.id, 2);
        assert_eq!(mandatory_template_delete_all(&db_path).unwrap(), 2);
        assert!(mandatory_expense_rows(&db_path).unwrap().is_empty());
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_template_rejects_invalid_inputs() {
        let db_path = create_balance_test_db();
        let request = MandatoryTemplateCreatePayload {
            wallet_id: 1,
            amount_original: "25".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "25".to_owned(),
            category: "Mandatory".to_owned(),
            note: "Template".to_owned(),
            period: "monthly".to_owned(),
            date: "".to_owned(),
        };
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    wallet_id: 3,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("inactive")
        );
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    amount_original: "0".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("positive")
        );
        let foreign_template = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                currency: "USD".to_owned(),
                ..request.clone()
            },
        )
        .unwrap();
        assert_eq!(foreign_template.currency, "USD");
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    period: "quarterly".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("period")
        );
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    date: "2026-02-30".to_owned(),
                    ..request
                }
            )
            .unwrap_err()
            .contains("Date day")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_add_to_records_rejects_future_date_and_insufficient_funds() {
        let db_path = create_balance_test_db();
        let template = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "2000".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "2000".to_owned(),
                category: "Rent".to_owned(),
                note: "Too much".to_owned(),
                period: "monthly".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert!(
            mandatory_add_to_records(
                &db_path,
                &MandatoryAddToRecordsPayload {
                    template_id: template.id,
                    date: "2999-01-01".to_owned(),
                    wallet_id: 1,
                }
            )
            .unwrap_err()
            .contains("future")
        );
        assert!(
            mandatory_add_to_records(
                &db_path,
                &MandatoryAddToRecordsPayload {
                    template_id: template.id,
                    date: "2026-02-01".to_owned(),
                    wallet_id: 1,
                }
            )
            .unwrap_err()
            .contains("Insufficient funds")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_creates_due_records_and_skips_duplicates() {
        let db_path = create_balance_test_db();
        let daily = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "5".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "5".to_owned(),
                category: "Daily".to_owned(),
                note: "Coffee".to_owned(),
                period: "daily".to_owned(),
                date: "2026-02-01".to_owned(),
            },
        )
        .unwrap();
        let monthly = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "7".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "7".to_owned(),
                category: "Monthly".to_owned(),
                note: "Month end".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-01-31".to_owned(),
            },
        )
        .unwrap();
        let result = mandatory_apply_auto_payments(&db_path, "2026-02-28").unwrap();
        assert_eq!(result.created_records.len(), 3);
        assert!(
            result
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-02-28")
        );
        assert!(
            result.created_records.iter().any(|record| {
                record.category == monthly.category && record.date == "2026-02-28"
            })
        );

        let duplicate = mandatory_apply_auto_payments(&db_path, "2026-02-28").unwrap();
        assert!(duplicate.created_records.is_empty());

        let future = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "9".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "9".to_owned(),
                category: "Future".to_owned(),
                note: "Not yet".to_owned(),
                period: "daily".to_owned(),
                date: "2026-03-01".to_owned(),
            },
        )
        .unwrap();
        let skipped = mandatory_apply_auto_payments(&db_path, "2026-02-28").unwrap();
        assert!(
            skipped
                .created_records
                .iter()
                .all(|record| record.category != future.category)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_skips_future_anchors_without_error() {
        let db_path = create_balance_test_db();
        let future = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "9".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "9".to_owned(),
                category: "Future".to_owned(),
                note: "Not yet".to_owned(),
                period: "daily".to_owned(),
                date: "2099-02-28".to_owned(),
            },
        )
        .unwrap();

        let result = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();

        assert!(
            result
                .created_records
                .iter()
                .all(|record| record.category != future.category)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_monthly_waits_until_anchor_day_each_month() {
        let db_path = create_balance_test_db();
        let monthly = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "11".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "11".to_owned(),
                category: "Monthly".to_owned(),
                note: "Due on 13th".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-03-13".to_owned(),
            },
        )
        .unwrap();

        let before_due = mandatory_apply_auto_payments(&db_path, "2026-06-12").unwrap();
        assert!(before_due.created_records.is_empty());

        let on_due = mandatory_apply_auto_payments(&db_path, "2026-06-13").unwrap();
        assert!(
            on_due
                .created_records
                .iter()
                .any(|record| record.category == monthly.category && record.date == "2026-06-13")
        );

        let duplicate = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();
        assert!(
            !duplicate.created_records.iter().any(|record| {
                record.category == monthly.category && record.date == "2026-06-13"
            })
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_daily_runs_each_day_after_anchor() {
        let db_path = create_balance_test_db();
        let daily = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "4".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "4".to_owned(),
                category: "Daily anchor".to_owned(),
                note: "Every day after anchor".to_owned(),
                period: "daily".to_owned(),
                date: "2026-06-20".to_owned(),
            },
        )
        .unwrap();

        let before_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-19").unwrap();
        assert!(
            !before_anchor
                .created_records
                .iter()
                .any(|record| record.category == daily.category)
        );

        let on_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-20").unwrap();
        assert!(
            on_anchor
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-06-20")
        );

        let next_day = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();
        assert!(
            next_day
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-06-21")
        );

        let duplicate = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();
        assert!(
            !duplicate
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-06-21")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_weekly_runs_on_anchor_weekday_each_week() {
        let db_path = create_balance_test_db();
        let weekly = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "6".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "6".to_owned(),
                category: "Weekly anchor".to_owned(),
                note: "Every Monday".to_owned(),
                period: "weekly".to_owned(),
                date: "2026-06-15".to_owned(),
            },
        )
        .unwrap();

        let before_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-14").unwrap();
        assert!(
            !before_anchor
                .created_records
                .iter()
                .any(|record| record.category == weekly.category)
        );

        let on_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-15").unwrap();
        assert!(
            on_anchor
                .created_records
                .iter()
                .any(|record| record.category == weekly.category && record.date == "2026-06-15")
        );

        let later_same_week = mandatory_apply_auto_payments(&db_path, "2026-06-18").unwrap();
        assert!(
            !later_same_week
                .created_records
                .iter()
                .any(|record| record.category == weekly.category && record.date == "2026-06-15")
        );

        let next_week = mandatory_apply_auto_payments(&db_path, "2026-06-22").unwrap();
        assert!(
            next_week
                .created_records
                .iter()
                .any(|record| record.category == weekly.category && record.date == "2026-06-22")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_matches_legacy_balance_behavior() {
        let db_path = create_balance_test_db();
        mandatory_template_delete_all(&db_path).unwrap();
        let template = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "5000".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "5000".to_owned(),
                category: "Large autopay".to_owned(),
                note: "Legacy batch behavior".to_owned(),
                period: "daily".to_owned(),
                date: "2026-06-01".to_owned(),
            },
        )
        .unwrap();

        let manual = mandatory_add_to_records(
            &db_path,
            &MandatoryAddToRecordsPayload {
                template_id: template.id,
                date: "2026-06-02".to_owned(),
                wallet_id: 1,
            },
        )
        .unwrap_err();
        assert!(manual.contains("Insufficient funds in wallet"));

        let result = mandatory_apply_auto_payments(&db_path, "2026-06-02").unwrap();
        assert!(
            result.created_records.iter().any(|record| {
                record.category == "Large autopay" && record.date == "2026-06-02"
            })
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_mandatory_csv_replaces_templates_and_normalizes_ids() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_mandatory_import", "csv");
        fs::write(
            &path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-03-01,1,Rent,-100,KZT,1,100,,monthly\n\
mandatory_expense,,2,Phone,25,KZT,1,25,Mobile,weekly\n",
        )
        .unwrap();

        let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.errors.is_empty());
        assert_eq!(mandatory_expense_rows(&db_path).unwrap().len(), 1);

        let result = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(result.imported, 2);
        let templates = mandatory_expense_rows(&db_path).unwrap();
        assert_eq!(
            templates.iter().map(|row| row.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(templates[0].note, "Rent");
        assert!(templates[0].auto_pay);
        assert_eq!(templates[0].amount_base, 100.0);
        assert!(!templates[1].auto_pay);

        let export_path = temp_test_path("ledgera_mandatory_export", "csv");
        let export = export_mandatory_csv(&db_path, export_path.to_str().unwrap()).unwrap();
        assert_eq!(export.exported_rows, 2);
        let exported = fs::read_to_string(&export_path).unwrap();
        assert!(exported.starts_with(
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period"
        ));
        assert!(
            exported
                .contains("mandatory_expense,2026-03-01,1,Rent,100.00,KZT,1,100.00,Rent,monthly")
        );

        let _ = fs::remove_file(path);
        let _ = fs::remove_file(export_path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_mandatory_xlsx_uses_python_style_sheet() {
        let db_path = create_balance_test_db();
        let import_path = temp_test_path("ledgera_mandatory_import", "xlsx");
        write_mandatory_xlsx_fixture(
            &import_path,
            &[
                vec![
                    "mandatory_expense",
                    "2026-04-01",
                    "1",
                    "Utilities",
                    "50",
                    "KZT",
                    "1",
                    "50",
                    "Internet",
                    "monthly",
                ],
                vec![
                    "mandatory_expense",
                    "",
                    "2",
                    "Gym",
                    "30",
                    "KZT",
                    "1",
                    "30",
                    "Membership",
                    "yearly",
                ],
            ],
        );

        let preview =
            preview_import_mandatory_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        import_mandatory_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();
        let templates = mandatory_expense_rows(&db_path).unwrap();
        assert_eq!(templates.len(), 2);
        assert_eq!(templates[0].category, "Utilities");
        assert_eq!(templates[1].period, "yearly");

        let export_path = temp_test_path("ledgera_mandatory_export", "xlsx");
        let export = export_mandatory_xlsx(&db_path, export_path.to_str().unwrap()).unwrap();
        assert_eq!(export.exported_rows, 2);
        let sheet_xml = xlsx_entry_text(&export_path, "xl/worksheets/sheet1.xml");
        assert!(sheet_xml.contains("<sheetViews><sheetView"));
        assert!(sheet_xml.contains("<pane ySplit=\"1\" topLeftCell=\"A2\""));
        assert!(sheet_xml.contains("<autoFilter ref=\"A1:J3\""));
        let styles_xml = xlsx_entry_text(&export_path, "xl/styles.xml");
        assert!(styles_xml.contains("1F4E78"));
        assert!(styles_xml.contains("#,##0.00"));

        let _ = fs::remove_file(import_path);
        let _ = fs::remove_file(export_path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_mandatory_rejects_invalid_rows_without_replacing_existing_templates() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_mandatory_invalid", "csv");
        fs::write(
            &path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-02-30,1,Rent,100,KZT,1,100,Rent,monthly\n\
mandatory_expense,,99,Phone,25,KZT,1,25,Mobile,weekly\n\
expense,,1,Food,10,KZT,1,10,Wrong,monthly\n",
        )
        .unwrap();

        let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 3);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("Date day"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("wallet not found"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("unsupported type"))
        );
        let before = mandatory_expense_rows(&db_path).unwrap();
        let error = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Mandatory import contains validation errors"));
        assert_eq!(mandatory_expense_rows(&db_path).unwrap(), before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_mandatory_rejects_empty_files_without_replacing_existing_templates() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_mandatory_empty", "csv");
        fs::write(
            &path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n",
        )
        .unwrap();

        let before = mandatory_expense_rows(&db_path).unwrap();
        let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 0);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("Mandatory import contains no templates"))
        );

        let error = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Mandatory import contains no templates"));
        assert_eq!(mandatory_expense_rows(&db_path).unwrap(), before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn cashflow_excludes_transfer_linked_records() {
        let db_path = create_balance_test_db();
        assert_eq!(
            cashflow_sum(&db_path, "income", "2026-01-01", "2026-01-31").unwrap(),
            200.0
        );
        assert_eq!(
            cashflow_sum(&db_path, "expense", "2026-01-01", "2026-01-31").unwrap(),
            75.0
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_update_replaces_tags_and_category_lookup_excludes_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "UPDATE records SET category = 'Transfer Mirror' WHERE id = 4",
            [],
        )
        .unwrap();
        drop(conn);

        let updated = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-10".to_owned(),
                wallet_id: 2,
                amount_original: "75.25".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "75.25".to_owned(),
                category: "Dining".to_owned(),
                note: "Updated dinner".to_owned(),
                tags: vec!["work".to_owned(), "dining".to_owned(), "work".to_owned()],
            },
        )
        .unwrap();

        assert_eq!(updated.date, "2026-02-10");
        assert_eq!(updated.wallet_id, 2);
        assert_eq!(updated.amount_original, 75.25);
        assert_eq!(updated.category, "Dining");
        assert_eq!(updated.note, "Updated dinner");
        assert_eq!(updated.tags, vec!["dining".to_owned(), "work".to_owned()]);
        assert_eq!(
            tag_names(&db_path).unwrap(),
            vec!["dining".to_owned(), "work".to_owned()]
        );
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records
                (type, date, wallet_id, amount_original, amount_original_minor, currency,
                 rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
                 category, note)
             VALUES
                ('expense', '2026-02-11', 1, 1, 100, 'KZT', 1, '1', 1, 100, ' Dining ', 'Updated dinner')",
            [],
        )
        .unwrap();
        drop(conn);
        assert_eq!(
            distinct_record_categories(&db_path, "expense").unwrap(),
            vec!["Dining".to_owned()]
        );
        let suggestions = operation_suggestions(&db_path).unwrap();
        assert_eq!(
            suggestions.tags,
            vec!["dining".to_owned(), "work".to_owned()]
        );
        assert_eq!(suggestions.expense_categories, vec!["Dining".to_owned()]);
        assert_eq!(
            suggestions.expense_notes,
            vec!["Monthly".to_owned(), "Updated dinner".to_owned()]
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn distinct_record_notes_excludes_linked_rows_and_markers() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "UPDATE records SET note = '' WHERE transfer_id IS NULL",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE records SET note = 'Transfer mirror' WHERE id = 4",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records
                (id, type, date, wallet_id, amount_original, amount_original_minor, currency,
                 rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
                 category, note)
             VALUES
                (100, 'income', '2026-02-01', 1, 10, 1000, 'KZT', 1, '1', 10, 1000, 'Salary', 'Payroll'),
                (101, 'expense', '2026-02-02', 1, 5, 500, 'KZT', 1, '1', 5, 500, 'Food', 'Lunch'),
                (102, 'expense', '2026-02-03', 1, 1, 100, 'KZT', 1, '1', 1, 100, 'Transfer', '[transfer:42]')",
            [],
        )
        .unwrap();
        drop(conn);

        assert_eq!(
            distinct_record_notes(&db_path, None).unwrap(),
            vec![
                "Lunch".to_owned(),
                "Move to card".to_owned(),
                "Payroll".to_owned()
            ]
        );
        assert_eq!(
            distinct_record_notes(&db_path, Some("income")).unwrap(),
            vec!["Payroll".to_owned()]
        );
        assert_eq!(
            distinct_record_notes(&db_path, Some("expense")).unwrap(),
            vec!["Lunch".to_owned()]
        );
        assert!(distinct_record_notes(&db_path, Some("transfer")).is_err());
        remove_test_db(&db_path);
    }

    #[test]
    fn operation_suggestions_do_not_hide_notes_after_alphabetical_cutoff() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        for index in 0..201 {
            conn.execute(
                "INSERT INTO records
                    (id, type, date, wallet_id, amount_original, amount_original_minor, currency,
                     rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
                     category, note)
                 VALUES (?1, 'expense', '2026-02-01', 1, 1, 100, 'KZT', 1, '1', 1, 100, 'Food', ?2)",
                rusqlite::params![1000 + index, format!("Note {index:03}")],
            )
            .unwrap();
        }
        drop(conn);

        let suggestions = operation_suggestions(&db_path).unwrap();
        assert!(
            suggestions
                .expense_notes
                .iter()
                .any(|value| value == "Note 200")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_invalid_dates() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Date month must be between 01 and 12"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("Date day must be between 01 and 28"));
        remove_test_db(&db_path);
    }

    fn standalone_payload(date: &str, wallet_id: i64, note: &str) -> StandaloneRecordUpdatePayload {
        StandaloneRecordUpdatePayload {
            record_type: "expense".to_owned(),
            date: date.to_owned(),
            wallet_id,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: note.to_owned(),
            tags: vec![],
        }
    }

    fn standalone_create_payload(
        date: &str,
        wallet_id: i64,
        note: &str,
    ) -> StandaloneRecordCreatePayload {
        let update = standalone_payload(date, wallet_id, note);
        StandaloneRecordCreatePayload {
            record_type: update.record_type,
            date: update.date,
            wallet_id: update.wallet_id,
            amount_original: update.amount_original,
            currency: update.currency,
            rate_at_operation: update.rate_at_operation,
            amount_base: update.amount_base,
            category: update.category,
            note: update.note,
            tags: update.tags,
        }
    }

    #[test]
    fn standalone_record_note_cannot_forge_a_transfer_commission_marker() {
        let db_path = create_balance_test_db();
        let create_error =
            create_standalone_record(&db_path, &standalone_create_payload("2026-01-05", 1, "[transfer:1]"))
                .unwrap_err();
        assert!(create_error.contains("transfer commission marker"));
        let update_error =
            update_standalone_record(&db_path, 2, &standalone_payload("2026-01-02", 1, " [transfer:1] "))
                .unwrap_err();
        assert!(update_error.contains("transfer commission marker"));
        // Text that merely mentions a transfer stays allowed.
        let created = create_standalone_record(
            &db_path,
            &standalone_create_payload("2026-01-05", 1, "fee for [transfer:1] to mom"),
        )
        .unwrap();
        assert_eq!(created.note, "fee for [transfer:1] to mom");
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_cannot_be_added_or_moved_to_an_archived_wallet() {
        let db_path = create_balance_test_db();
        let create_error =
            create_standalone_record(&db_path, &standalone_create_payload("2026-01-05", 3, ""))
                .unwrap_err();
        assert!(create_error.contains("Wallet is archived: 3"));
        let move_error =
            update_standalone_record(&db_path, 2, &standalone_payload("2026-01-02", 3, ""))
                .unwrap_err();
        assert!(move_error.contains("Wallet is archived: 3"));

        // A record that already lives in an archived wallet can still be edited.
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("UPDATE wallets SET is_active = 0 WHERE id = 1", [])
            .unwrap();
        drop(conn);
        let edited =
            update_standalone_record(&db_path, 2, &standalone_payload("2026-01-02", 1, "kept"))
                .unwrap();
        assert_eq!(edited.note, "kept");
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_date_change_renumbers_ids_in_date_order() {
        let db_path = create_balance_test_db();
        // Record 1 (2026-01-01) moves after the transfer rows dated 2026-01-04.
        let moved =
            update_standalone_record(&db_path, 1, &standalone_payload("2026-01-10", 1, "moved"))
                .unwrap();
        let records = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let mut ordered = records.clone();
        ordered.sort_by(|a, b| (a.date.as_str(), a.id).cmp(&(b.date.as_str(), b.id)));
        let ids: Vec<i64> = ordered.iter().map(|record| record.id).collect();
        let expected: Vec<i64> = (1..=i64::try_from(ids.len()).unwrap()).collect();
        assert_eq!(ids, expected);
        assert_eq!(moved.id, ordered.last().unwrap().id);
        assert_eq!(moved.note, "moved");
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_future_dates() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Date cannot be in the future"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("Date cannot be in the future"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_invalid_currency() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Currency code must contain 3 letters"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("Currency code must contain 3 letters"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_unsupported_currency() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("3 letters"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("3 letters"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_support_non_base_currency() {
        let db_path = create_balance_test_db();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500.123456".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let created = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
        .unwrap();
        assert_eq!(created.currency, "USD");
        assert_eq!(created.rate_at_operation, 500.123456);
        assert_eq!(created.amount_base, 5001.23);

        let updated = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "USD".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(updated.currency, "USD");
        assert_eq!(updated.amount_base, 5001.23);
        remove_test_db(&db_path);
    }

    #[test]
    fn currency_rates_are_exact_and_base_currency_locks_after_user_data() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_currency_test_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        assert_eq!(set_base_currency(&db_path, "EUR").unwrap(), "EUR");
        let rate = upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "EUR".to_owned(),
                currency: "KZT".to_owned(),
                rate: "542.123456789".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(rate.rate_text, "542.123456789");
        let replacement = upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "EUR".to_owned(),
                currency: "KZT".to_owned(),
                rate: "543.25".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(replacement.rate_text, "543.25");
        let same_date_rows = currency_rate_rows(&db_path)
            .unwrap()
            .into_iter()
            .filter(|row| {
                row.base_currency == "EUR"
                    && row.currency == "KZT"
                    && row.effective_date == "2026-01-01"
            })
            .collect::<Vec<_>>();
        assert_eq!(same_date_rows.len(), 1);
        assert_eq!(same_date_rows[0].rate_text, "543.25");
        assert!(
            supported_currencies(&db_path)
                .unwrap()
                .contains(&"KZT".to_owned())
        );
        create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Foreign wallet".to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: true,
            },
        )
        .unwrap();
        let error = set_base_currency(&db_path, "USD").unwrap_err();
        assert!(
            error.contains("before user data exists"),
            "unexpected error: {error}"
        );
        remove_test_db(&db_path);
    }

    fn wallet_series_test_db(name: &str) -> String {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_wallet_series_{name}_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        db_path
    }

    fn insert_series_wallet(db_path: &str, id: i64, currency: &str, initial: f64, active: bool) {
        Connection::open(db_path)
            .unwrap()
            .execute(
                "INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, is_active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    id,
                    format!("Series wallet {id}"),
                    currency,
                    initial,
                    (initial * 100.0).round() as i64,
                    i64::from(active),
                ),
            )
            .unwrap();
    }

    fn insert_series_record(
        db_path: &str,
        wallet_id: i64,
        record_type: &str,
        date: &str,
        amount: f64,
        currency: &str,
    ) {
        Connection::open(db_path)
            .unwrap()
            .execute(
                "INSERT INTO records (
                    type, date, wallet_id, amount_original, amount_original_minor, currency,
                    rate_at_operation, amount_base, amount_base_minor, category
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?4, ?5, 'Test')",
                (
                    record_type,
                    date,
                    wallet_id,
                    amount,
                    (amount * 100.0).round() as i64,
                    currency,
                ),
            )
            .unwrap();
    }

    fn series_for(rows: &[WalletBalanceSeriesRow], wallet_id: i64) -> &WalletBalanceSeriesRow {
        rows.iter()
            .find(|row| row.wallet_id == wallet_id)
            .expect("wallet series row")
    }

    #[test]
    fn wallet_balance_series_tracks_daily_balance_and_folds_future_records() {
        let db_path = wallet_series_test_db("daily");
        let base = base_currency_code(&db_path).unwrap();
        insert_series_wallet(&db_path, 10, &base, 1000.0, true);
        insert_series_wallet(&db_path, 11, &base, 5.0, false);
        insert_series_record(&db_path, 10, "income", "2026-01-20", 200.0, &base);
        insert_series_record(&db_path, 10, "expense", "2026-03-05", 50.0, &base);
        insert_series_record(&db_path, 10, "mandatory_expense", "2026-03-10", 25.0, &base);
        insert_series_record(&db_path, 10, "income", "2026-03-15", 30.0, &base);
        insert_series_record(&db_path, 10, "income", "2026-03-20", 70.0, &base);

        let rows = wallet_current_balance_series(&db_path, (2026, 3, 15), 30).unwrap();
        assert!(
            rows.iter().all(|row| row.wallet_id != 11),
            "inactive wallets are skipped"
        );
        let series = series_for(&rows, 10);
        assert_eq!(series.currency, base);
        assert_eq!(series.points.len(), 30);
        assert_eq!(series.points[0], ("2026-02-14".to_owned(), 1200.0));
        let at = |date: &str| {
            series
                .points
                .iter()
                .find(|point| point.0 == date)
                .map(|point| point.1)
                .unwrap()
        };
        assert_eq!(at("2026-03-04"), 1200.0);
        assert_eq!(at("2026-03-05"), 1150.0);
        assert_eq!(at("2026-03-14"), 1125.0);
        assert_eq!(
            series.points.last().unwrap(),
            &("2026-03-15".to_owned(), 1225.0)
        );

        let current = wallet_current_balance_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|row| row.0 == 10)
            .unwrap();
        assert_eq!(series.points.last().unwrap().1, current.3 + current.4);
        remove_test_db(&db_path);
    }

    #[test]
    fn wallet_balance_series_is_flat_without_records_in_window() {
        let db_path = wallet_series_test_db("flat");
        let base = base_currency_code(&db_path).unwrap();
        insert_series_wallet(&db_path, 10, &base, 300.0, true);

        let rows = wallet_current_balance_series(&db_path, (2026, 1, 1), 30).unwrap();
        let series = series_for(&rows, 10);
        assert_eq!(series.points.first().unwrap().0, "2025-12-03");
        assert!(series.points.iter().all(|point| point.1 == 300.0));
        remove_test_db(&db_path);
    }

    #[test]
    fn wallet_balance_series_converts_at_current_rates_and_skips_missing_rates() {
        let db_path = wallet_series_test_db("rates");
        let base = base_currency_code(&db_path).unwrap();
        let foreign = if base == "USD" { "EUR" } else { "USD" };
        let missing = if base == "CHF" { "GBP" } else { "CHF" };
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: base.clone(),
                currency: foreign.to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        insert_series_wallet(&db_path, 10, foreign, 10.0, true);
        insert_series_record(&db_path, 10, "income", "2026-03-01", 2.0, foreign);
        insert_series_wallet(&db_path, 11, missing, 10.0, true);
        insert_series_wallet(&db_path, 12, &base, 100.0, true);
        insert_series_record(&db_path, 12, "income", "2026-03-01", 1.0, missing);

        let rows = wallet_current_balance_series(&db_path, (2026, 3, 1), 2).unwrap();
        assert_eq!(
            series_for(&rows, 10).points,
            vec![
                ("2026-02-28".to_owned(), 5000.0),
                ("2026-03-01".to_owned(), 6000.0),
            ]
        );
        assert!(
            series_for(&rows, 11).points.is_empty(),
            "wallet rate is missing"
        );
        assert!(
            series_for(&rows, 12).points.is_empty(),
            "record rate is missing"
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn current_currency_rates_ignore_future_dated_rows() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ledgera_currency_current_rate_test_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO currency_rates (base_currency, currency, rate, rate_text, effective_date, source)
             VALUES ('KZT', 'USD', 999, '999', '2999-01-01', 'legacy')",
            [],
        )
        .unwrap();

        assert_eq!(
            current_currency_rates(&db_path).unwrap().get("USD"),
            Some(&500.0)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn foreign_wallet_can_start_before_rate_exists_and_provider_is_validated() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ledgera_foreign_wallet_without_rate_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "USD wallet".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "10".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        assert_eq!(wallet.currency, "USD");
        let provider_error = upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "bad/provider".to_owned(),
            },
        )
        .unwrap_err();
        assert!(
            provider_error.contains("Provider"),
            "unexpected error: {provider_error}"
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn base_currency_cannot_change_after_rate_configuration() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ledgera_currency_rate_base_test_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500.25".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();

        let error = set_base_currency(&db_path, "EUR").unwrap_err();

        assert!(
            error.contains("before user data exists"),
            "unexpected error: {error}"
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_non_positive_amounts() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "0".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "0".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Record amount must be positive"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "-1".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "-1".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
        assert!(update_error.contains("Record amount must be positive"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_delete_removes_tags_and_rejects_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id, amount_original,
                amount_original_minor, amount_base, amount_base_minor, category
             ) VALUES (6, 'expense', '2026-01-05', 1, 10, 20.0, 2000, 20.0, 2000, 'Debt')",
            [],
        )
        .unwrap();
        drop(conn);

        assert!(
            update_standalone_record(
                &db_path,
                4,
                &StandaloneRecordUpdatePayload {
                    record_type: "expense".to_owned(),
                    date: "2026-01-10".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Blocked".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err()
            .contains("Only standalone records")
        );
        assert!(delete_standalone_record(&db_path, 2).unwrap());
        assert!(standalone_record_get_row(&db_path, 2).unwrap().is_none());
        assert!(tag_names(&db_path).unwrap().is_empty());
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_debt_linked_record_removes_payment_and_restores_debt() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        drop(conn);

        assert!(delete_standalone_record(&db_path, 6).unwrap());

        let conn = Connection::open(&db_path).unwrap();
        let record_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM records WHERE id = 6", [], |row| {
                row.get(0)
            })
            .unwrap();
        let payment_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let debt_state: (i64, String, Option<String>) = conn
            .query_row(
                "SELECT remaining_amount_minor, status, closed_at FROM debts WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(record_count, 0);
        assert_eq!(payment_count, 0);
        assert_eq!(debt_state, (10000, "open".to_owned(), None));
        remove_test_db(&db_path);
    }

    #[test]
    fn create_transfer_creates_transfer_and_linked_records() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "125.505".to_owned(),
                currency: "kzt".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "".to_owned(),
                commission_currency: "".to_owned(),
            },
        )
        .unwrap();

        assert_eq!(created.id, 2);
        assert_eq!(created.from_wallet_id, 1);
        assert_eq!(created.to_wallet_id, 2);
        assert_eq!(created.amount_original, 125.51);
        assert_eq!(created.currency, "KZT");
        assert_eq!(created.note, "Move funds");

        let linked: Vec<RecordRow> =
            filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
                .unwrap()
                .into_iter()
                .filter(|record| record.transfer_id == Some(created.id))
                .collect();
        assert_eq!(linked.len(), 2);
        assert!(
            linked
                .iter()
                .any(|record| record.record_type == "expense" && record.wallet_id == 1)
        );
        assert!(
            linked
                .iter()
                .any(|record| record.record_type == "income" && record.wallet_id == 2)
        );
        assert_eq!(
            wallet_balance_rows(&db_path, None).unwrap()[0],
            (1, "Cash".to_owned(), "KZT".to_owned(), 1000.0, -275.51)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn create_transfer_with_commission_creates_standalone_marker_record() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "kzt".to_owned(),
            },
        )
        .unwrap();

        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let commission = rows
            .iter()
            .find(|record| {
                record.transfer_id.is_none()
                    && record.note == format!("[transfer:{}]", created.id)
            })
            .unwrap();
        assert_eq!(commission.record_type, "expense");
        assert_eq!(commission.wallet_id, 1);
        assert_eq!(commission.amount_base, 3.5);
        assert_eq!(commission.category, "Commission");
        remove_test_db(&db_path);
    }

    #[test]
    fn create_currency_transfer_preserves_both_amounts_and_rate() {
        let db_path = create_balance_test_db();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let usd_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "USD wallet".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "1".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let transfer = create_currency_transfer(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: 2,
                to_wallet_id: usd_wallet.id,
                date: "2026-01-10".to_owned(),
                amount: "100".to_owned(),
                amount_currency: "KZT".to_owned(),
                note: "FX transfer".to_owned(),
                commission_amount: "".to_owned(),
                commission_currency: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(transfer.source_amount, 100.0);
        assert_eq!(transfer.target_amount, 0.2);
        assert_eq!(transfer.source_currency, "KZT");
        assert_eq!(transfer.target_currency, "USD");
        assert_eq!(transfer.conversion_rate, "0.002");
        let reverse_quote = currency_transfer_quote(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: usd_wallet.id,
                to_wallet_id: 2,
                date: "2026-01-10".to_owned(),
                amount: "0.1".to_owned(),
                amount_currency: "USD".to_owned(),
                note: "Reverse quote".to_owned(),
                commission_amount: "".to_owned(),
                commission_currency: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(reverse_quote.source_amount, 0.1);
        assert_eq!(reverse_quote.target_amount, 50.0);
        assert_eq!(reverse_quote.conversion_rate, "500");
        let insufficient_quote = currency_transfer_quote(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: usd_wallet.id,
                to_wallet_id: 2,
                date: "2026-01-10".to_owned(),
                amount: "2".to_owned(),
                amount_currency: "USD".to_owned(),
                note: "Insufficient funds".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap_err();
        assert!(insufficient_quote.contains("Insufficient funds"));
        let invalid_commission = currency_transfer_quote(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: 2,
                to_wallet_id: usd_wallet.id,
                date: "2026-01-10".to_owned(),
                amount: "100".to_owned(),
                amount_currency: "KZT".to_owned(),
                note: "Invalid commission currency".to_owned(),
                commission_amount: "1".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap_err();
        assert!(invalid_commission.contains("Commission currency must match"));
        remove_test_db(&db_path);
    }

    #[test]
    fn currency_transfer_rejects_insufficient_funds_after_foreign_currency_record() {
        let db_path = create_balance_test_db();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let usd_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "USD wallet".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();

        // Simulate a legacy record written with the wrong operation currency.
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records (
                type, date, wallet_id, amount_original, amount_original_minor,
                currency, rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             ) VALUES ('income', '2026-01-05', ?1, 10000, 1000000,
                       'KZT', 1, '1', 10000, 1000000, 'Legacy', 'Legacy record')",
            [usd_wallet.id],
        )
        .unwrap();
        drop(conn);

        let error = currency_transfer_quote(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: usd_wallet.id,
                to_wallet_id: 1,
                date: "2026-01-10".to_owned(),
                amount: "1000".to_owned(),
                amount_currency: "USD".to_owned(),
                note: "Should be rejected".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap_err();

        assert!(
            error.contains("Insufficient funds"),
            "unexpected error: {error}"
        );
        remove_test_db(&db_path);
    }

    fn usd_wallets_test_db(initial_usd: &str) -> (String, i64, i64) {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_usd_wallets_test_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let mut ids = Vec::new();
        for name in ["USD one", "USD two"] {
            let wallet = create_wallet(
                &db_path,
                &WalletCreatePayload {
                    name: name.to_owned(),
                    currency: "USD".to_owned(),
                    initial_balance: initial_usd.to_owned(),
                    allow_negative: false,
                },
            )
            .unwrap();
            ids.push(wallet.id);
        }
        (db_path, ids[0], ids[1])
    }

    fn transfer_record_base_minors(db_path: &str, transfer_id: i64) -> Vec<(String, i64, String)> {
        let conn = Connection::open(db_path).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT type, amount_base_minor, rate_at_operation_text
                 FROM records WHERE transfer_id = ?1 ORDER BY type",
            )
            .unwrap();
        stmt.query_map([transfer_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    }

    #[test]
    fn currency_transfer_checks_funds_in_source_wallet_currency() {
        let (db_path, usd_wallet, _) = usd_wallets_test_db("1000");
        let system_wallet = wallet_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|wallet| wallet.system)
            .unwrap();

        // 10 USD out of a wallet holding 1000 USD must pass.
        let row = create_currency_transfer(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: usd_wallet,
                to_wallet_id: system_wallet.id,
                date: "2026-01-10".to_owned(),
                amount: "10".to_owned(),
                amount_currency: "USD".to_owned(),
                note: String::new(),
                commission_amount: "1".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap();
        let bases = transfer_record_base_minors(&db_path, row.id);
        assert_eq!(bases[0].1, 500_000, "expense side: 10 USD at 500");

        // 989 USD left; 989.5 plus 1 commission must fail.
        let error = currency_transfer_quote(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: usd_wallet,
                to_wallet_id: system_wallet.id,
                date: "2026-01-11".to_owned(),
                amount: "989.5".to_owned(),
                amount_currency: "USD".to_owned(),
                note: String::new(),
                commission_amount: "1".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap_err();
        assert!(error.contains("Insufficient funds"), "unexpected error: {error}");
        remove_test_db(&db_path);
    }

    #[test]
    fn same_currency_transfer_between_non_base_wallets_converts_base_amount() {
        let (db_path, first, second) = usd_wallets_test_db("1000");
        let transfer = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: first,
                to_wallet_id: second,
                date: "2026-01-10".to_owned(),
                amount: "100".to_owned(),
                currency: "USD".to_owned(),
                note: String::new(),
                commission_amount: "2".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(transfer.amount_base, 50_000.0);
        assert_eq!(transfer.rate_at_operation, 500.0);
        let bases = transfer_record_base_minors(&db_path, transfer.id);
        assert_eq!(bases.len(), 2);
        assert!(bases.iter().all(|(_, minor, _)| *minor == 5_000_000));
        let conn = Connection::open(&db_path).unwrap();
        let commission_base: i64 = conn
            .query_row(
                "SELECT amount_base_minor FROM records WHERE note = ?1",
                [format!("[transfer:{}]", transfer.id)],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(commission_base, 100_000);
        drop(conn);

        // Editing keeps the conversion and checks funds in USD: 1000 - 2 left for 998.
        let updated = update_transfer(
            &db_path,
            transfer.id,
            &TransferUpdatePayload {
                from_wallet_id: first,
                to_wallet_id: second,
                date: "2026-01-12".to_owned(),
                amount: "998".to_owned(),
                currency: "USD".to_owned(),
                note: "edited".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(updated.amount_base, 499_000.0);
        let error = update_transfer(
            &db_path,
            transfer.id,
            &TransferUpdatePayload {
                from_wallet_id: first,
                to_wallet_id: second,
                date: "2026-01-12".to_owned(),
                amount: "998.01".to_owned(),
                currency: "USD".to_owned(),
                note: "edited".to_owned(),
            },
        )
        .unwrap_err();
        assert!(error.contains("Insufficient funds"), "unexpected error: {error}");
        remove_test_db(&db_path);
    }

    #[test]
    fn update_transfer_refreshes_currency_transfer_columns() {
        let (db_path, first, second) = usd_wallets_test_db("1000");
        let created = create_currency_transfer(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: first,
                to_wallet_id: second,
                date: "2026-01-10".to_owned(),
                amount: "10".to_owned(),
                amount_currency: "USD".to_owned(),
                note: String::new(),
                commission_amount: "0".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap();
        update_transfer(
            &db_path,
            created.id,
            &TransferUpdatePayload {
                from_wallet_id: first,
                to_wallet_id: second,
                date: "2026-01-10".to_owned(),
                amount: "20".to_owned(),
                currency: "USD".to_owned(),
                note: String::new(),
            },
        )
        .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        let (source_minor, target_minor, base_minor): (i64, i64, i64) = conn
            .query_row(
                "SELECT source_amount_original_minor, target_amount_original_minor, amount_base_minor
                 FROM transfers WHERE id = ?1",
                [created.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((source_minor, target_minor), (2_000, 2_000));
        assert_eq!(base_minor, 1_000_000);
        drop(conn);
        remove_test_db(&db_path);
    }

    #[test]
    fn set_base_currency_moves_fresh_system_wallet_to_new_currency() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_base_switch_test_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();

        set_base_currency(&db_path, "USD").unwrap();

        let system_wallet = wallet_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|wallet| wallet.system)
            .unwrap();
        assert_eq!(system_wallet.currency, "USD");
        assert_eq!(wallet_current_balance_rows(&db_path).unwrap().len(), 1);
        remove_test_db(&db_path);
    }

    #[test]
    fn currency_transfer_returns_row_without_reassigning_transfer_id() {
        let db_path = create_balance_test_db();
        create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-05".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Existing transfer".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        delete_transfer(&db_path, 1).unwrap();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let usd_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "USD wallet".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: true,
            },
        )
        .unwrap();

        let transfer = create_currency_transfer(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: 2,
                to_wallet_id: usd_wallet.id,
                date: "2026-01-10".to_owned(),
                amount: "100".to_owned(),
                amount_currency: "KZT".to_owned(),
                note: "Normalized result".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();

        assert_eq!(transfer.id, 3);
        assert_eq!(transfer.target_amount, 0.2);
        remove_test_db(&db_path);
    }

    #[test]
    fn currency_transfer_reuses_id_of_deleted_tail_transfer() {
        let db_path = create_balance_test_db();
        let tail = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-05".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Tail transfer".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(tail.id, 2);
        delete_transfer(&db_path, tail.id).unwrap();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let usd_wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "USD wallet".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: true,
            },
        )
        .unwrap();

        let transfer = create_currency_transfer(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: 2,
                to_wallet_id: usd_wallet.id,
                date: "2026-01-10".to_owned(),
                amount: "100".to_owned(),
                amount_currency: "KZT".to_owned(),
                note: "Replacement transfer".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();

        assert_eq!(transfer.id, tail.id);
        remove_test_db(&db_path);
    }

    #[test]
    fn create_transfer_preserves_transfer_ids_after_gaps() {
        let db_path = create_balance_test_db();
        let second = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Second".to_owned(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(second.id, 2);
        assert!(delete_transfer(&db_path, 1).unwrap());

        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-02".to_owned(),
                amount: "50".to_owned(),
                currency: "KZT".to_owned(),
                note: "Third".to_owned(),
                commission_amount: "1".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();

        assert_eq!(created.id, 3);
        let transfers = transfer_list_rows(&db_path).unwrap();
        assert_eq!(
            transfers
                .iter()
                .map(|transfer| transfer.id)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
        let rows = record_list_rows(&db_path).unwrap();
        assert!(rows.iter().any(|record| record.transfer_id == Some(2)));
        assert!(rows.iter().any(|record| record.transfer_id == Some(3)));
        assert!(
            rows.iter()
                .any(|record| record.note == "[transfer:3]")
        );
        assert!(
            !rows
                .iter()
                .any(|record| record.note == "[transfer:2]")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn transfer_commission_marker_survives_standalone_amount_edit_and_transfer_delete() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        let marker = format!("[transfer:{}]", created.id);
        let commission = filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
            .unwrap()
            .into_iter()
            .find(|record| record.transfer_id.is_none() && record.note == marker)
            .unwrap();

        let updated = update_standalone_record(
            &db_path,
            commission.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: commission.date,
                wallet_id: commission.wallet_id,
                amount_original: "7.25".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "7.25".to_owned(),
                category: "Commission".to_owned(),
                note: marker.clone(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(updated.amount_base, 7.25);
        assert_eq!(updated.note, marker);

        assert!(delete_transfer(&db_path, created.id).unwrap());
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        assert!(!rows.iter().any(|record| record.note == marker));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_crud_rejects_transfer_commission_marker_detach() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        let marker = format!("[transfer:{}]", created.id);
        let commission = filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
            .unwrap()
            .into_iter()
            .find(|record| record.transfer_id.is_none() && record.note == marker)
            .unwrap();

        let update_error = update_standalone_record(
            &db_path,
            commission.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: commission.date,
                wallet_id: commission.wallet_id,
                amount_original: "7.25".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "7.25".to_owned(),
                category: "Fee".to_owned(),
                note: "edited".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
        assert!(update_error.contains("controlled by the transfer"));

        let delete_error = delete_standalone_record(&db_path, commission.id).unwrap_err();
        assert!(delete_error.contains("deleted with its transfer"));
        remove_test_db(&db_path);
    }

    #[test]
    fn update_transfer_updates_transfer_and_linked_records() {
        let db_path = create_balance_test_db();
        let updated = update_transfer(
            &db_path,
            1,
            &TransferUpdatePayload {
                from_wallet_id: 2,
                to_wallet_id: 1,
                date: "2026-02-10".to_owned(),
                amount: "80.255".to_owned(),
                currency: "kzt".to_owned(),
                note: "Back to cash".to_owned(),
            },
        )
        .unwrap();

        assert_eq!(updated.from_wallet_id, 2);
        assert_eq!(updated.to_wallet_id, 1);
        assert_eq!(updated.date, "2026-02-10");
        assert_eq!(updated.amount_original, 80.26);
        assert_eq!(updated.currency, "KZT");
        assert_eq!(updated.note, "Back to cash");

        let linked: Vec<RecordRow> =
            filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
                .unwrap()
                .into_iter()
                .filter(|record| record.transfer_id == Some(1))
                .collect();
        assert_eq!(linked.len(), 2);
        let expense = linked
            .iter()
            .find(|record| record.record_type == "expense")
            .unwrap();
        let income = linked
            .iter()
            .find(|record| record.record_type == "income")
            .unwrap();
        assert_eq!(expense.wallet_id, 2);
        assert_eq!(income.wallet_id, 1);
        assert_eq!(expense.date, "2026-02-10");
        assert_eq!(income.amount_base, 80.26);
        assert_eq!(expense.note, "Back to cash");
        remove_test_db(&db_path);
    }

    #[test]
    fn update_transfer_moves_existing_commission_marker_without_changing_amount() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();

        update_transfer(
            &db_path,
            created.id,
            &TransferUpdatePayload {
                from_wallet_id: 2,
                to_wallet_id: 1,
                date: "2026-02-09".to_owned(),
                amount: "50".to_owned(),
                currency: "KZT".to_owned(),
                note: "Return funds".to_owned(),
            },
        )
        .unwrap();

        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let commission = rows
            .iter()
            .find(|record| {
                record.transfer_id.is_none()
                    && record.note == format!("[transfer:{}]", created.id)
            })
            .unwrap();
        assert_eq!(commission.wallet_id, 2);
        assert_eq!(commission.date, "2026-02-09");
        assert_eq!(commission.amount_base, 3.5);
        remove_test_db(&db_path);
    }

    #[test]
    fn create_transfer_rejects_invalid_inputs() {
        let db_path = create_balance_test_db();
        let request = TransferCreatePayload {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-02-01".to_owned(),
            amount: "100".to_owned(),
            currency: "KZT".to_owned(),
            note: "".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        };

        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    to_wallet_id: 1,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("must be different")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    to_wallet_id: 3,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("target wallet is inactive")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    to_wallet_id: 99,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("target wallet not found")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    date: "2026-02-30".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Date day must be between")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    date: "2999-01-01".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Date cannot be in the future")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    amount: "0".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Transfer amount must be positive")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    commission_amount: "-1".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Commission amount must be non-negative")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    currency: "USD".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Transfer currency must match both wallet currencies")
        );
        assert!(
            create_transfer(
                &db_path,
                &TransferCreatePayload {
                    amount: "2000".to_owned(),
                    ..request
                }
            )
            .unwrap_err()
            .contains("Insufficient funds")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn update_transfer_rejects_invalid_inputs_and_corrupted_integrity() {
        let db_path = create_balance_test_db();
        let request = TransferUpdatePayload {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-02-01".to_owned(),
            amount: "100".to_owned(),
            currency: "KZT".to_owned(),
            note: "".to_owned(),
        };

        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    to_wallet_id: 1,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("must be different")
        );
        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    to_wallet_id: 3,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("target wallet is inactive")
        );
        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    date: "2026-02-30".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Date day must be between")
        );
        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    date: "2999-01-01".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Date cannot be in the future")
        );
        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    amount: "0".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Transfer amount must be positive")
        );
        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    currency: "USD".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Transfer currency must match both wallet currencies")
        );
        assert!(
            update_transfer(
                &db_path,
                1,
                &TransferUpdatePayload {
                    amount: "2000".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("Insufficient funds")
        );

        let conn = Connection::open(&db_path).unwrap();
        conn.execute("DELETE FROM records WHERE id = 5", [])
            .unwrap();
        drop(conn);
        assert!(
            update_transfer(&db_path, 1, &request)
                .unwrap_err()
                .contains("expected 2 linked records")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_transfer_removes_transfer_linked_records_and_commission_marker() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();

        assert!(delete_transfer(&db_path, created.id).unwrap());

        assert!(transfer_get_row(&db_path, created.id).unwrap().is_none());
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        assert!(
            !rows
                .iter()
                .any(|record| record.transfer_id == Some(created.id))
        );
        assert!(!rows.iter().any(|record| {
            record.transfer_id.is_none()
                && record.note == format!("[transfer:{}]", created.id)
        }));
        assert_eq!(
            wallet_balance_rows(&db_path, None)
                .unwrap()
                .into_iter()
                .find(|row| row.0 == 1)
                .unwrap(),
            (1, "Cash".to_owned(), "KZT".to_owned(), 1000.0, -150.0)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_transfer_cleans_tags_without_deleting_unowned_marker_rows() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        let marker = format!("[transfer:{}]", created.id);
        let conn = Connection::open(&db_path).unwrap();
        let commission_id: i64 = conn
            .query_row(
                "SELECT id FROM records
                 WHERE transfer_id IS NULL
                   AND category = 'Commission'
                   AND note = ?1",
                [marker.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, transfer_id, related_debt_id,
                amount_original, amount_original_minor, amount_base, amount_base_minor,
                category, note
             ) VALUES (
                99, 'expense', '2026-02-01', 1, NULL, NULL,
                1.0, 100, 1.0, 100, 'General', ?1
             )",
            [marker.as_str()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags (id, name) VALUES (10, 'transfer-tag')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags (id, name) VALUES (11, 'protected-tag')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO record_tags (record_id, tag_id) VALUES (?1, 10)",
            [commission_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO record_tags (record_id, tag_id) VALUES (99, 11)",
            [],
        )
        .unwrap();
        drop(conn);

        assert!(delete_transfer(&db_path, created.id).unwrap());

        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let protected_record_id = rows
            .iter()
            .find_map(|record| (record.note == marker).then_some(record.id))
            .expect("protected marker record");
        let conn = Connection::open(&db_path).unwrap();
        let record_tags: Vec<(i64, i64)> = {
            let mut stmt = conn
                .prepare("SELECT record_id, tag_id FROM record_tags ORDER BY record_id, tag_id")
                .unwrap();
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert!(record_tags.contains(&(protected_record_id, 11)));
        assert!(
            !record_tags
                .iter()
                .any(|(record_id, _tag_id)| *record_id == commission_id)
        );
        let tags: Vec<String> = {
            let mut stmt = conn.prepare("SELECT name FROM tags ORDER BY id").unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert!(tags.contains(&"food".to_owned()));
        assert!(tags.contains(&"protected-tag".to_owned()));
        assert!(!tags.contains(&"transfer-tag".to_owned()));
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_transfer_rejects_missing_and_corrupted_integrity() {
        let db_path = create_balance_test_db();

        assert!(
            delete_transfer(&db_path, 99)
                .unwrap_err()
                .contains("Transfer not found: 99")
        );

        let conn = Connection::open(&db_path).unwrap();
        conn.execute("DELETE FROM records WHERE id = 5", [])
            .unwrap();
        drop(conn);

        assert!(
            delete_transfer(&db_path, 1)
                .unwrap_err()
                .contains("expected 2 linked records")
        );
        assert!(transfer_get_row(&db_path, 1).unwrap().is_some());
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_all_operations_removes_owned_records_and_skips_unsupported_rows() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 60, 1, "Debt payment");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, amount_base, amount_base_minor, category
             ) VALUES (61, 'expense', '2026-01-06', 1, 1, 10.0, 1000, 10.0, 1000, 'Detached debt row')",
            [],
        )
        .unwrap();
        drop(conn);

        let result = delete_all_operations(&db_path).unwrap();

        assert_eq!(
            result,
            OperationDeleteResult {
                deleted_records: 3,
                deleted_transfers: 2,
                deleted_debt_linked_records: 2,
                skipped_records: 0,
            }
        );
        assert!(transfer_get_row(&db_path, created.id).unwrap().is_none());
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        assert!(rows.is_empty());
        let conn = Connection::open(&db_path).unwrap();
        let payment_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        let remaining: i64 = conn
            .query_row(
                "SELECT remaining_amount_minor FROM debts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let tag_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tags", [], |row| row.get(0))
            .unwrap();
        assert_eq!(payment_count, 0);
        assert_eq!(remaining, 10000);
        assert_eq!(tag_count, 0);
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_operations_selection_removes_selected_records_and_transfers_only() {
        let db_path = create_balance_test_db();

        let result = delete_operations_selection(&db_path, &[2], &[1]).unwrap();

        assert_eq!(
            result,
            OperationDeleteResult {
                deleted_records: 1,
                deleted_transfers: 1,
                deleted_debt_linked_records: 0,
                skipped_records: 0,
            }
        );
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let mut ids: Vec<i64> = rows.iter().map(|record| record.id).collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2]);
        let created = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-02-10".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Next".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(created.id, 3);
        assert!(transfer_get_row(&db_path, 1).unwrap().is_none());
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_operations_selection_removes_debt_linked_record_and_payment() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        drop(conn);

        let result = delete_operations_selection(&db_path, &[6], &[]).unwrap();

        assert_eq!(
            result,
            OperationDeleteResult {
                deleted_records: 0,
                deleted_transfers: 0,
                deleted_debt_linked_records: 1,
                skipped_records: 0,
            }
        );
        let conn = Connection::open(&db_path).unwrap();
        let payment_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        let remaining: i64 = conn
            .query_row(
                "SELECT remaining_amount_minor FROM debts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_count, 0);
        assert_eq!(remaining, 10000);
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_operations_selection_removes_mandatory_expense_record() {
        let db_path = create_balance_test_db();

        let result = delete_operations_selection(&db_path, &[3], &[]).unwrap();

        assert_eq!(
            result,
            OperationDeleteResult {
                deleted_records: 1,
                deleted_transfers: 0,
                deleted_debt_linked_records: 0,
                skipped_records: 0,
            }
        );
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        assert!(
            !rows
                .iter()
                .any(|record| record.record_type == "mandatory_expense")
        );
        let created = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-02-10".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Next".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(created.id, 5);
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_operations_selection_rejects_linked_rows_without_partial_delete() {
        let db_path = create_balance_test_db();

        let error = delete_operations_selection(&db_path, &[4], &[]).unwrap_err();

        assert!(error.contains("Select transfer #1 instead of linked record #4"));
        assert_eq!(
            filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
                .unwrap()
                .len(),
            5
        );
        assert!(transfer_get_row(&db_path, 1).unwrap().is_some());
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_writes_operations_owned_rows_and_aggregate_transfer() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_export_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&path, "stale export").unwrap();

        let result = export_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.exported_rows, 4);
        let contents = fs::read_to_string(&path).unwrap();
        assert!(!contents.contains("stale export"));
        assert!(contents.contains("date,type,wallet_id,category"));
        assert_eq!(contents.matches(",transfer,").count(), 1);
        assert!(contents.contains("Move to card"));
        assert!(contents.contains("mandatory_expense"));
        assert!(contents.contains("2026-01-03,mandatory_expense,2,Rent"));
        assert!(contents.contains("Monthly,,monthly,3"));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_round_trips_debt_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
        drop(conn);

        let path = temp_test_path("ledgera_ops_export_debt", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("record_id,related_debt_id,transfer_id"));
        assert!(contents.contains("Debt opening"));
        assert!(contents.contains(",6,1,,,"));

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 5);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let debt_records: Vec<_> = records
            .iter()
            .filter(|record| record.related_debt_id == Some(1))
            .collect();
        assert_eq!(debt_records.len(), 1);
        assert_eq!(debt_records[0].note, "Debt opening");
        let payment_record_id: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, debt_records[0].id);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_remaps_debt_payment_by_semantics_when_record_id_drifted() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                8, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Repay Alex'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (1, 1, 99, 'debt_repay', 5000, 0, '2026-01-06')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_drifted_debt_payment", "csv");
        fs::write(
            &path,
            concat!(
                "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
                "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Repay Alex,,,8,1,,,\n"
            ),
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.skipped, 0);
        assert!(!preview.blocking_errors);
        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 1);
        let conn = Connection::open(&db_path).unwrap();
        let payment_record_id: i64 = conn
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let linked_record: (String, i64) = conn
            .query_row(
                "SELECT note, related_debt_id FROM records WHERE id = ?1",
                [payment_record_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(linked_record, ("Repay Alex".to_owned(), 1));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_semantic_remap_from_existing_other_record() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                7, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Existing repay'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                8, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Imported repay'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (1, 1, 7, 'debt_repay', 5000, 0, '2026-01-06')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_existing_other_debt_payment", "csv");
        fs::write(
            &path,
            concat!(
                "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
                "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Imported repay,,,8,1,,,\n"
            ),
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| { error.contains("is already linked to existing record 7") })
        );
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));
        let payment_record_id: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, 7);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_existing_payment_like_orphan_debt_record() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                8, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Orphan repay'
             )",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_orphan_debt_payment", "csv");
        fs::write(
            &path,
            concat!(
                "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
                "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Orphan repay,,,8,1,,,\n"
            ),
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| { error.contains("is not linked to payment history") })
        );
        let payment_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(payment_count, 0);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_round_trips_debt_opening_rows_without_history() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
        drop(conn);

        let path = temp_test_path("ledgera_ops_export_debt_opening", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("Debt opening"));
        assert!(contents.contains(",6,1,,,"));

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 5);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let debt_records: Vec<_> = records
            .iter()
            .filter(|record| record.related_debt_id == Some(1))
            .collect();
        assert_eq!(debt_records.len(), 1);
        assert_eq!(debt_records[0].note, "Debt opening");
        let payment_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(payment_count, 0);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_round_trips_mandatory_expense_rows() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_export_mandatory", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("mandatory_expense"));
        assert!(contents.contains(",mandatory_expense,2,Rent"));
        assert!(contents.contains("Monthly,,monthly,3"));

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 4);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let mandatory_rows: Vec<_> = records
            .iter()
            .filter(|record| record.record_type == "mandatory_expense")
            .collect();
        assert_eq!(mandatory_rows.len(), 1);
        assert_eq!(mandatory_rows[0].period.as_deref(), Some("monthly"));
        assert_eq!(mandatory_rows[0].category, "Rent");

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_invalid_mandatory_expense_rows() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_invalid_mandatory", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[
                vec![
                    "2026-01-05".to_owned(),
                    "mandatory_expense".to_owned(),
                    "1".to_owned(),
                    "Rent".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Rent".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                vec![
                    "2026-01-05".to_owned(),
                    "mandatory_expense".to_owned(),
                    "1".to_owned(),
                    "Rent".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Rent".to_owned(),
                    String::new(),
                    "quarterly".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                vec![
                    "2026-01-05".to_owned(),
                    "mandatory_expense".to_owned(),
                    "1".to_owned(),
                    "Rent".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Rent".to_owned(),
                    String::new(),
                    "monthly".to_owned(),
                    String::new(),
                    "1".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                vec![
                    "2026-01-05".to_owned(),
                    "income".to_owned(),
                    "1".to_owned(),
                    "Salary".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Salary".to_owned(),
                    String::new(),
                    "monthly".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
            ],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 4);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("mandatory_expense requires period"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("Invalid mandatory period"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("mandatory_expense rows cannot be debt-linked"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("period is only supported for mandatory_expense rows"))
        );
        let before = record_list_rows(&db_path).unwrap();
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));
        assert_eq!(record_list_rows(&db_path).unwrap(), before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_linked_row_without_record_id() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_missing_record", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Debt opening".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("debt-linked rows require record_id"))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_linked_row_for_missing_debt() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_debt_missing_debt", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Missing debt".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "99".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("debt not found"))
        );
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_duplicate_debt_linked_record_id() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_duplicate_record", "csv");
        let row = vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "100.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "100.00".to_owned(),
            "Debt opening".to_owned(),
            String::new(),
            String::new(),
            "6".to_owned(),
            "1".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ];
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[row.clone(), row],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 1);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("duplicate debt-linked record_id 6"))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_payment_remap_to_wrong_debt() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt(&conn, 2, "Blair");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_wrong_remap", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Wrong debt".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "2".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();

        assert!(error.contains("does not belong to debt 2"));
        let conn = Connection::open(&db_path).unwrap();
        let payment_record_id: i64 = conn
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, 6);
        let wrong_record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM records WHERE note = 'Wrong debt'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(wrong_record_count, 0);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_payment_history_mismatch() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_history_mismatch", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "101.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "101.00".to_owned(),
                "Changed payment".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("does not match payment history"))
        );
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));
        let unchanged_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM records WHERE note = 'Debt payment'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(unchanged_count, 1);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_multiple_debt_payment_backlinks() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (2, 1, 6, 'debt_repay', 10000, 0, '2026-01-05')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_duplicate_payment", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS,
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Debt payment".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("multiple matching debt payments"))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_xlsx_round_trips_debt_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
        drop(conn);

        let path = temp_test_path("ledgera_ops_export_debt", "xlsx");
        export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
        let mut workbook = open_workbook_auto(&path).unwrap();
        let range = workbook.worksheet_range("Data").unwrap();
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(xlsx_cell_to_string).collect())
            .collect();
        assert_eq!(
            rows[0],
            OPERATION_TABULAR_HEADERS
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        );
        assert!(rows.iter().any(|row| {
            row.get(8).map(String::as_str) == Some("Debt opening")
                && row.get(11).map(String::as_str) == Some("6")
                && row.get(12).map(String::as_str) == Some("1")
        }));

        let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 5);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let debt_records: Vec<_> = records
            .iter()
            .filter(|record| record.related_debt_id == Some(1))
            .collect();
        assert_eq!(debt_records.len(), 1);
        assert_eq!(debt_records[0].note, "Debt opening");
        let payment_record_id: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, debt_records[0].id);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_recreates_debt_payment_after_delete_all() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO debts (
                id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at
             )
             VALUES (1, 'Alex', 'debt', 10000, 5000, 'KZT', 0.0, 'open', '2026-01-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                6, 'expense', '2026-01-05', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Repay Alex'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (1, 1, 6, 'debt_repay', 5000, 0, '2026-01-05')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_reimport_debt_payment", "xlsx");
        export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        delete_all_operations(&db_path).unwrap();
        let conn = Connection::open(&db_path).unwrap();
        let payment_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        let restored_remaining: i64 = conn
            .query_row(
                "SELECT remaining_amount_minor FROM debts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_count, 0);
        assert_eq!(restored_remaining, 10000);
        drop(conn);

        let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.skipped, 0);
        assert!(!preview.blocking_errors);
        let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert!(result.imported >= 1);
        let conn = Connection::open(&db_path).unwrap();
        let recreated_payment: (i64, i64, i64) = conn
            .query_row(
                "SELECT debt_id, record_id, principal_paid_minor FROM debt_payments",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(recreated_payment.0, 1);
        assert_eq!(recreated_payment.2, 5000);
        let linked_record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM records WHERE id = ?1 AND related_debt_id = 1",
                [recreated_payment.1],
                |row| row.get(0),
            )
            .unwrap();
        let remaining: i64 = conn
            .query_row(
                "SELECT remaining_amount_minor FROM debts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(linked_record_count, 1);
        assert_eq!(remaining, 5000);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_rejects_debt_linked_row_for_missing_debt() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_debt_missing_debt", "xlsx");
        write_operation_xlsx_fixture(
            &path,
            &[vec![
                "2026-01-05",
                "income",
                "1",
                "Debt",
                "100.00",
                "KZT",
                "1",
                "100.00",
                "Missing debt",
                "",
                "",
                "6",
                "99",
                "",
                "",
                "",
            ]],
        );

        let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("debt not found"))
        );
        let error = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn export_records_xlsx_writes_python_style_data_sheet() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_export_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let result = export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.exported_rows, 4);
        let mut workbook = open_workbook_auto(&path).unwrap();
        assert_eq!(workbook.sheet_names()[0], "Data");
        let range = workbook.worksheet_range("Data").unwrap();
        let raw_rows: Vec<Vec<Data>> = range.rows().map(|row| row.to_vec()).collect();
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(xlsx_cell_to_string).collect())
            .collect();
        assert_eq!(
            rows[0],
            OPERATION_TABULAR_HEADERS
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            rows.iter()
                .any(|row| row.get(1).map(String::as_str) == Some("transfer"))
        );
        assert!(
            rows.iter()
                .any(|row| row.iter().any(|cell| cell == "Move to card"))
        );
        let mandatory_row = rows
            .iter()
            .find(|row| row.get(1).map(String::as_str) == Some("mandatory_expense"))
            .unwrap();
        assert_eq!(mandatory_row.get(10).map(String::as_str), Some("monthly"));
        let transfer_row = raw_rows
            .iter()
            .find(|row| row.get(1).map(xlsx_cell_to_string).as_deref() == Some("transfer"))
            .unwrap();
        assert!(matches!(
            transfer_row.get(13),
            Some(Data::Int(1)) | Some(Data::Float(1.0))
        ));
        assert!(matches!(
            transfer_row.get(14),
            Some(Data::Int(1)) | Some(Data::Float(1.0))
        ));
        assert!(matches!(
            transfer_row.get(15),
            Some(Data::Int(2)) | Some(Data::Float(2.0))
        ));
        let standalone_row = raw_rows
            .iter()
            .find(|row| row.iter().any(|cell| xlsx_cell_to_string(cell) == "Food"))
            .unwrap();
        assert!(matches!(
            standalone_row.get(2),
            Some(Data::Int(1)) | Some(Data::Float(1.0))
        ));

        let sheet_xml = xlsx_entry_text(&path, "xl/worksheets/sheet1.xml");
        assert!(sheet_xml.contains("<pane ySplit=\"1\" topLeftCell=\"A2\""));
        assert!(sheet_xml.contains("<autoFilter ref=\"A1:P5\""));
        assert!(sheet_xml.contains("<c r=\"C2\" s=\""));
        assert!(sheet_xml.contains("<c r=\"E2\" s=\""));
        assert!(sheet_xml.contains("<c r=\"N2\" s=\""));
        let styles_xml = xlsx_entry_text(&path, "xl/styles.xml");
        assert!(styles_xml.contains("<fgColor rgb=\"FF1F4E78\""));
        assert!(styles_xml.contains("<color rgb=\"FFFFFFFF\""));
        assert!(styles_xml.contains("formatCode=\"#,##0.00\""));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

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
    fn import_records_csv_preview_then_commit_replaces_operations_owned_rows() {
        let db_path = create_balance_test_db();
        create_standalone_record_with_tag_colors(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "1".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "1".to_owned(),
                category: "Existing".to_owned(),
                note: "Existing tag owner".to_owned(),
                tags: vec!["work".to_owned()],
            },
            &[TagColorAssignment {
                name: "work".to_owned(),
                color: TAG_PALETTE[10].to_owned(),
            }],
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,income,1,Salary,100.00,KZT,1,100.00,Imported salary,\"work, main\",,,,,\n\
             2026-02-02,transfer,,Transfer,25.00,KZT,1,25.00,Imported transfer,,,7,1,2\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 6);

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 2);
        assert!(!result.dry_run);
        let records = record_list_rows(&db_path).unwrap();
        assert!(
            !records
                .iter()
                .any(|record| record.record_type == "mandatory_expense")
        );
        assert!(records.iter().any(|record| {
            record.transfer_id.is_none()
                && record.record_type == "income"
                && record.category == "Salary"
                && record.tags == vec!["main".to_owned(), "work".to_owned()]
        }));
        let imported_tag_colors = tag_color_rows(&db_path).unwrap();
        assert_eq!(
            imported_tag_colors
                .iter()
                .find(|row| row.name == "work")
                .unwrap()
                .color,
            TAG_PALETTE[10]
        );
        let transfer_rows: Vec<_> = records
            .iter()
            .filter(|record| record.transfer_id.is_some())
            .collect();
        assert_eq!(transfer_rows.len(), 2);
        let transfers = transfer_list_rows(&db_path).unwrap();
        assert_eq!(transfers.len(), 1);
        assert_eq!(transfers[0].id, 1);
        assert!(
            transfer_rows
                .iter()
                .all(|record| record.transfer_id == Some(1))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_preview_then_commit_replaces_operations_owned_rows() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_operation_xlsx_fixture(
            &path,
            &[
                vec![
                    "2026-02-01",
                    "income",
                    "1",
                    "Salary",
                    "100.00",
                    "KZT",
                    "1",
                    "100.00",
                    "Imported salary",
                    "work, main",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-02",
                    "transfer",
                    "",
                    "Transfer",
                    "25.00",
                    "KZT",
                    "1",
                    "25.00",
                    "Imported transfer",
                    "",
                    "",
                    "7",
                    "1",
                    "2",
                ],
            ],
        );

        let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 2);
        assert!(!result.dry_run);
        let records = record_list_rows(&db_path).unwrap();
        assert!(
            !records
                .iter()
                .any(|record| record.record_type == "mandatory_expense")
        );
        assert!(records.iter().any(|record| {
            record.transfer_id.is_none()
                && record.record_type == "income"
                && record.category == "Salary"
                && record.tags == vec!["main".to_owned(), "work".to_owned()]
        }));
        let transfer_rows: Vec<_> = records
            .iter()
            .filter(|record| record.transfer_id.is_some())
            .collect();
        assert_eq!(transfer_rows.len(), 2);
        assert!(
            transfer_rows
                .iter()
                .all(|record| record.transfer_id == Some(1))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_preserves_file_order_for_journal_sorting() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_order_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,income,1,Salary,100.00,KZT,1,100.00,Oldest,,,,,\n\
             2026-02-02,expense,1,Food,10.00,KZT,1,10.00,Same day first,,,,,\n\
             2026-02-02,expense,1,Food,20.00,KZT,1,20.00,Same day second,,,,,\n\
             2026-02-03,transfer,,Transfer,25.00,KZT,1,25.00,Newest transfer,,,9,1,2\n",
        )
        .unwrap();

        import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        let imported_rows: Vec<_> = record_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .filter(|record| {
                record.note == "Oldest"
                    || record.note == "Same day first"
                    || record.note == "Same day second"
                    || record.note == "Newest transfer"
            })
            .collect();
        let oldest_id = imported_rows
            .iter()
            .find(|record| record.note == "Oldest")
            .unwrap()
            .id;
        let same_day_first_id = imported_rows
            .iter()
            .find(|record| record.note == "Same day first")
            .unwrap()
            .id;
        let same_day_second_id = imported_rows
            .iter()
            .find(|record| record.note == "Same day second")
            .unwrap()
            .id;
        assert!(oldest_id < same_day_first_id);
        assert!(same_day_first_id < same_day_second_id);

        let journal_rows =
            filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let notes: Vec<_> = journal_rows
            .iter()
            .map(|record| record.note.as_str())
            .collect();
        let newest_transfer_position = notes
            .iter()
            .position(|note| *note == "Newest transfer")
            .unwrap();
        let same_day_second_position = notes
            .iter()
            .position(|note| *note == "Same day second")
            .unwrap();
        let same_day_first_position = notes
            .iter()
            .position(|note| *note == "Same day first")
            .unwrap();
        let oldest_position = notes
            .iter()
            .position(|note| *note == "Oldest")
            .unwrap();
        assert!(newest_transfer_position < same_day_second_position);
        assert!(same_day_second_position < same_day_first_position);
        assert!(same_day_first_position < oldest_position);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_preserves_file_order_for_journal_sorting() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_order_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_operation_xlsx_fixture(
            &path,
            &[
                vec![
                    "2026-02-01",
                    "income",
                    "1",
                    "Salary",
                    "100.00",
                    "KZT",
                    "1",
                    "100.00",
                    "Oldest",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-02",
                    "expense",
                    "1",
                    "Food",
                    "10.00",
                    "KZT",
                    "1",
                    "10.00",
                    "Same day first",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-02",
                    "expense",
                    "1",
                    "Food",
                    "20.00",
                    "KZT",
                    "1",
                    "20.00",
                    "Same day second",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-03",
                    "transfer",
                    "",
                    "Transfer",
                    "25.00",
                    "KZT",
                    "1",
                    "25.00",
                    "Newest transfer",
                    "",
                    "",
                    "9",
                    "1",
                    "2",
                ],
            ],
        );

        import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        let journal_rows =
            filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let notes: Vec<_> = journal_rows
            .iter()
            .map(|record| record.note.as_str())
            .collect();
        let newest_transfer_position = notes
            .iter()
            .position(|note| *note == "Newest transfer")
            .unwrap();
        let same_day_second_position = notes
            .iter()
            .position(|note| *note == "Same day second")
            .unwrap();
        let same_day_first_position = notes
            .iter()
            .position(|note| *note == "Same day first")
            .unwrap();
        let oldest_position = notes
            .iter()
            .position(|note| *note == "Oldest")
            .unwrap();
        assert!(newest_transfer_position < same_day_second_position);
        assert!(same_day_second_position < same_day_first_position);
        assert!(same_day_first_position < oldest_position);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_skips_invalid_rows_without_mutating_on_preview() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_invalid_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2999-01-01,income,1,Future,10.00,KZT,1,10.00,,,,,,\n\
             2026-02-02,transfer,,Transfer,25.00,KZT,1,25.00,Bad transfer,,,1,1,1\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 2);
        assert!(preview.errors.iter().any(|error| error.contains("future")));
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("different"))
        );
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_orphan_transfer_commission_marker() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_orphan_marker_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,expense,1,Commission,5.00,KZT,1,5.00,[transfer:99],,,,,\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.errors.iter().any(|error| {
            error.contains(
                "transfer commission marker [transfer:99] requires an aggregate transfer row",
            )
        }));
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(result.imported, 0);
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn parse_csv_tags_preserves_whitespace_separated_hash_tags() {
        assert_eq!(
            parse_csv_tags("#курсач #лабсапр"),
            vec!["#курсач".to_owned(), "#лабсапр".to_owned()]
        );
        assert_eq!(
            parse_csv_tags("#one, #two; #three"),
            vec!["#one".to_owned(), "#two".to_owned(), "#three".to_owned()]
        );
    }

    #[test]
    fn validators_reject_pre_epoch_dates_and_numeric_only_tags() {
        assert!(parse_ymd_parts("1969-12-31").is_err());
        assert_eq!(normalize_tag_name("#123"), "");
        assert_eq!(numeric_only_tag_names(&["#123".to_owned()]), vec!["123"]);
        assert!(numeric_only_tag_names(&["123abc".to_owned()]).is_empty());
    }

    #[test]
    fn import_records_csv_accepts_commission_marker_before_aggregate_transfer() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_commission_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,expense,1,Commission,3.50,KZT,1,3.50,[transfer:42],,,,,,,\n\
             2026-02-01,transfer,,Transfer,100.00,KZT,1,100.00,Move funds,,,,,42,1,2\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert_eq!(preview.skipped, 0);
        assert!(preview.errors.is_empty());

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(result.imported, 2);
        assert_eq!(result.skipped, 0);

        let transfer = transfer_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|transfer| transfer.note == "Move funds")
            .unwrap();
        let marker = format!("[transfer:{}]", transfer.id);
        let commission = record_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|record| record.note == marker)
            .unwrap();
        assert!(delete_standalone_record(&db_path, commission.id).is_err());

        assert!(delete_transfer(&db_path, transfer.id).unwrap());
        let rows = record_list_rows(&db_path).unwrap();
        assert!(!rows.iter().any(|record| record.note == marker));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn read_rows_preserve_contract() {
        let db_path = create_balance_test_db();
        assert_eq!(
            wallet_list_rows(&db_path).unwrap()[0].initial_balance,
            1000.0
        );
        assert_eq!(
            transfer_list_rows(&db_path).unwrap()[0].amount_original,
            300.0
        );
        assert_eq!(transfer_id_by_record_index(&db_path, 3).unwrap(), Some(1));
        assert_eq!(
            mandatory_expense_rows(&db_path).unwrap()[0].category,
            "Rent"
        );
        assert_eq!(record_rows_by_tag(&db_path, "food").unwrap()[0].id, 2);
        assert_eq!(
            record_get_row(&db_path, 1).unwrap().unwrap().category,
            "Salary"
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn record_reads_attach_tags_only_for_selected_rows() {
        let db_path = create_balance_test_db();
        assert_eq!(record_get_row(&db_path, 2).unwrap().unwrap().tags, ["food"]);
        assert!(
            record_get_row(&db_path, 1)
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );

        let filter = RecordFilterPayload {
            wallet_id: Some(1),
            record_type: Some("expense".to_owned()),
            ..RecordFilterPayload::default()
        };
        let rows = filtered_record_list_rows(&db_path, &filter).unwrap();
        let tagged = rows.iter().find(|row| row.id == 2).unwrap();
        assert_eq!(tagged.tags, ["food"]);
        assert!(
            rows.iter()
                .filter(|row| row.id != 2)
                .all(|row| row.tags.is_empty())
        );
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn two_phase_remap_skips_unchanged_ids_and_never_collides() {
        let id_map: HashMap<i64, i64> = [(1, 1), (2, 2), (4, 3), (5, 4)].into_iter().collect();
        let steps = two_phase_remap_steps(&id_map);
        assert_eq!(steps, vec![(4, -3), (5, -4), (-3, 3), (-4, 4)]);

        let mut ids: HashSet<i64> = id_map.keys().copied().collect();
        for (from, to) in steps {
            assert!(ids.remove(&from), "step source {from} must exist");
            assert!(ids.insert(to), "step target {to} must be free");
        }
        assert_eq!(ids, id_map.values().copied().collect());

        let identity: HashMap<i64, i64> = [(1, 1), (2, 2)].into_iter().collect();
        assert!(two_phase_remap_steps(&identity).is_empty());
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

    #[test]
    fn tag_palette_assigns_first_free_color_and_allows_manual_reassignment() {
        let db_path = create_balance_test_db();
        assert_eq!(TAG_PALETTE.len(), 32);
        assert!(TAG_PALETTE.iter().all(|color| is_valid_tag_color(color)));

        let first = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "First".to_owned(),
                tags: vec!["alpha".to_owned()],
            },
        )
        .unwrap();
        create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-02".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "Second".to_owned(),
                tags: vec!["beta".to_owned()],
            },
        )
        .unwrap();
        let initial = tag_color_rows(&db_path).unwrap();
        let alpha_color = initial
            .iter()
            .find(|row| row.name == "alpha")
            .unwrap()
            .color
            .clone();
        let beta_color = initial
            .iter()
            .find(|row| row.name == "beta")
            .unwrap()
            .color
            .clone();
        assert!(!alpha_color.is_empty());
        assert_ne!(alpha_color, beta_color);

        update_standalone_record_with_tag_colors(
            &db_path,
            first.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "First".to_owned(),
                tags: vec!["alpha".to_owned()],
            },
            &[TagColorAssignment {
                name: "alpha".to_owned(),
                color: TAG_PALETTE[10].to_owned(),
            }],
        )
        .unwrap();
        assert_eq!(
            tag_color_rows(&db_path)
                .unwrap()
                .into_iter()
                .find(|row| row.name == "alpha")
                .unwrap()
                .color,
            TAG_PALETTE[10]
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn tag_palette_rejects_color_conflicts_and_invalid_values() {
        let db_path = create_balance_test_db();
        let payload = StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-02-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "Tagged".to_owned(),
            tags: vec!["alpha".to_owned()],
        };
        create_standalone_record_with_tag_colors(
            &db_path,
            &payload,
            &[TagColorAssignment {
                name: "alpha".to_owned(),
                color: TAG_PALETTE[0].to_owned(),
            }],
        )
        .unwrap();
        let beta_payload = StandaloneRecordCreatePayload {
            tags: vec!["beta".to_owned()],
            ..payload.clone()
        };
        let conflict = create_standalone_record_with_tag_colors(
            &db_path,
            &beta_payload,
            &[TagColorAssignment {
                name: "beta".to_owned(),
                color: TAG_PALETTE[0].to_owned(),
            }],
        )
        .unwrap_err();
        assert!(conflict.contains("already assigned"));
        let invalid = create_standalone_record_with_tag_colors(
            &db_path,
            &payload,
            &[TagColorAssignment {
                name: "alpha".to_owned(),
                color: "#ffffff".to_owned(),
            }],
        )
        .unwrap_err();
        assert!(invalid.contains("Unsupported tag color"));
        remove_test_db(&db_path);
    }

    #[test]
    fn wallet_profile_migration_preserves_ids_and_assigns_defaults() {
        let db_path = create_balance_test_db();

        let wallets = wallet_list_rows(&db_path).unwrap();
        assert_eq!(wallets.iter().map(|wallet| wallet.id).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert!(wallets
            .iter()
            .all(|wallet| is_valid_tag_color(&wallet.color) && is_valid_wallet_icon(&wallet.icon)));
        assert!(wallets.iter().all(|wallet| wallet.icon == "wallet"));

        let conn = Connection::open(&db_path).unwrap();
        let transfer_wallet_ids: (i64, i64) = conn
            .query_row(
                "SELECT from_wallet_id, to_wallet_id FROM transfers WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(transfer_wallet_ids, (1, 2));
        drop(conn);
        remove_test_db(&db_path);
    }

    #[test]
    fn wallet_profile_update_validates_and_preserves_wallet_identity() {
        let db_path = create_balance_test_db();
        let before = wallet_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|wallet| wallet.id == 2)
            .unwrap();

        let updated = update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 2,
                name: "Travel card".to_owned(),
                color: TAG_PALETTE[3].to_owned(),
                icon: "card".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(updated.id, before.id);
        assert_eq!(updated.currency, before.currency);
        assert_eq!(updated.initial_balance, before.initial_balance);
        assert_eq!(updated.name, "Travel card");
        assert_eq!(updated.color, TAG_PALETTE[3]);
        assert_eq!(updated.icon, "card");

        let duplicate = update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 2,
                name: " Cash ".to_owned(),
                color: TAG_PALETTE[3].to_owned(),
                icon: "card".to_owned(),
            },
        )
        .unwrap_err();
        assert!(duplicate.contains("already exists"));

        let invalid_icon = update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 2,
                name: "Travel card".to_owned(),
                color: TAG_PALETTE[3].to_owned(),
                icon: "unknown".to_owned(),
            },
        )
        .unwrap_err();
        assert!(invalid_icon.contains("Unsupported wallet icon"));

        let invalid_color = update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 2,
                name: "Travel card".to_owned(),
                color: "#ffffff".to_owned(),
                icon: "card".to_owned(),
            },
        )
        .unwrap_err();
        assert!(invalid_color.contains("Unsupported wallet color"));

        remove_test_db(&db_path);
    }

    #[test]
    fn wallet_profiles_allow_duplicate_colors_and_expose_stable_catalogs() {
        let db_path = create_balance_test_db();
        let color = TAG_PALETTE[5].to_owned();
        update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 1,
                name: "Cash primary".to_owned(),
                color: color.clone(),
                icon: "cash".to_owned(),
            },
        )
        .unwrap();
        let second = update_wallet_profile(
            &db_path,
            &WalletProfileUpdatePayload {
                wallet_id: 2,
                name: "Cash secondary".to_owned(),
                color: color.clone(),
                icon: "bank".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(second.color, color);
        assert_eq!(wallet_icon_catalog(), WALLET_ICON_KEYS.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>());
        assert_eq!(wallet_color_palette(), TAG_PALETTE.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>());
        remove_test_db(&db_path);
    }
}
