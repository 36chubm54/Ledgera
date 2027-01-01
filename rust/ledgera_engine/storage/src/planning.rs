use crate::{
    RecordFilterPayload, StorageResult, minor_amount_expr, normalize_tag_name,
    signed_minor_amount_expr, sqlite_err,
    two_phase_remap_steps, with_cached_read_connection,
};
use crate::currency::resolve_currency_rate_in_tx;
use crate::money::CurrentAmount;
use crate::wallet_funds::{WalletMoney, ensure_funded};
use crate::wallets::wallet_is_active_in_tx;
use ledgera_engine_core::{
    convert_minor_units_by_rate_ratio, minor_to_money_value, normalize_currency_code,
    to_minor_units,
};
use crate::open_sqlite_connection;
use crate::write_unit::{self, IdSequence};
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

mod budgets;
mod debts;
mod distribution;

pub use budgets::*;
pub use debts::*;
pub use distribution::*;

const FULL_PCT_MINOR: i64 = 10_000;
const MINOR_UNITS_PER_MAJOR: i64 = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct DistributionValidationRow {
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DistributionItemPayload {
    pub id: i64,
    pub name: String,
    pub group_name: String,
    pub sort_order: i64,
    pub pct: f64,
    pub pct_minor: i64,
    pub is_active: bool,
    pub amount_base: f64,
    pub amount_minor: i64,
    pub subitems: Vec<DistributionSubitemPayload>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DistributionSubitemPayload {
    pub id: i64,
    pub item_id: i64,
    pub name: String,
    pub sort_order: i64,
    pub pct: f64,
    pub pct_minor: i64,
    pub is_active: bool,
    pub amount_base: f64,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DistributionMonthlyPayload {
    pub month: String,
    pub net_income_base: f64,
    pub net_income_minor: i64,
    pub is_negative: bool,
    pub items: Vec<DistributionItemPayload>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrozenDistributionPayload {
    pub month: String,
    pub column_order: Vec<String>,
    pub headings_by_column: Vec<(String, String)>,
    pub values_by_column: Vec<(String, String)>,
    pub is_negative: bool,
    pub auto_fixed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetPayload {
    pub id: i64,
    pub category: String,
    pub start_date: String,
    pub end_date: String,
    pub limit_base: f64,
    pub limit_base_minor: i64,
    pub include_mandatory: bool,
    pub scope_type: String,
    pub scope_value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetCreatePayload<'a> {
    pub category: &'a str,
    pub scope_type: &'a str,
    pub scope_value: &'a str,
    pub start_date: &'a str,
    pub end_date: &'a str,
    pub limit_base: f64,
    pub limit_base_minor: i64,
    pub include_mandatory: bool,
}

#[derive(Debug, Clone, PartialEq)]
/// Amounts are minor units of the base currency.
pub struct BudgetResultPayload {
    pub budget: BudgetPayload,
    pub spent_minor: i64,
    /// The records that make up `spent_minor`; `None` when nothing is spent.
    pub spent_filter: Option<RecordFilterPayload>,
    pub remaining_base: i64,
    pub usage_pct: f64,
    pub time_pct: f64,
    pub status: String,
    pub pace_status: String,
    pub forecast_remaining_base: Option<i64>,
    pub forecast_delta_base: Option<i64>,
    pub forecast_days_left: Option<i64>,
    pub forecast_status_key: Option<String>,
    pub forecast_status_params: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebtRecalculatePayload {
    pub remaining_amount_minor: i64,
    pub status: String,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebtPayload {
    pub id: i64,
    pub contact_name: String,
    pub kind: String,
    pub total_amount_minor: i64,
    pub remaining_amount_minor: i64,
    pub currency: String,
    pub interest_rate: f64,
    pub status: String,
    pub created_at: String,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebtPaymentPayload {
    pub id: i64,
    pub debt_id: i64,
    pub record_id: Option<i64>,
    pub operation_type: String,
    pub principal_paid_minor: i64,
    pub is_write_off: bool,
    pub payment_date: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebtRecordPayload {
    pub record_type: String,
    pub date: String,
    pub wallet_id: i64,
    pub amount_original: f64,
    pub amount_original_minor: i64,
    pub currency: String,
    pub rate_at_operation: f64,
    pub rate_at_operation_text: String,
    pub amount_base: f64,
    pub amount_base_minor: i64,
    pub category: String,
    pub note: String,
    pub period: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebtCreatePayload {
    pub kind: String,
    pub contact_name: String,
    pub wallet_id: i64,
    pub amount: String,
    pub currency: String,
    pub created_at: String,
    pub note: String,
}

/// Editable fields of a debt/loan card. `amount` is the new total in the
/// debt currency; the remaining balance moves by the same delta.
#[derive(Debug, Clone, PartialEq)]
pub struct DebtUpdatePayload {
    pub debt_id: i64,
    pub contact_name: String,
    pub amount: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebtPaymentRequestPayload {
    pub debt_id: i64,
    pub wallet_id: Option<i64>,
    pub amount: String,
    pub payment_date: String,
    pub note: String,
}

fn apply_pct(amount_minor: i64, pct_minor: i64) -> i64 {
    let numerator = i128::from(amount_minor) * i128::from(pct_minor);
    let sign = if numerator < 0 { -1 } else { 1 };
    let denominator = i128::from(FULL_PCT_MINOR) * i128::from(MINOR_UNITS_PER_MAJOR);
    let rounded_major_abs = (numerator.abs() + denominator / 2) / denominator
        * i128::from(MINOR_UNITS_PER_MAJOR);
    (rounded_major_abs * i128::from(sign)) as i64
}

fn round_money_minor_to_whole(value_minor: i64) -> i64 {
    let sign = if value_minor < 0 { -1 } else { 1 };
    let rounded_abs = (i128::from(value_minor).abs()
        + i128::from(MINOR_UNITS_PER_MAJOR / 2))
        / i128::from(MINOR_UNITS_PER_MAJOR)
        * i128::from(MINOR_UNITS_PER_MAJOR);
    (rounded_abs * i128::from(sign)) as i64
}

fn validate_distribution_pct(pct: f64, pct_minor: i64) -> StorageResult<()> {
    if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
        return Err("Distribution percentage must be between 0.00 and 100.00".to_owned());
    }
    let expected_minor = (pct * 100.0).round() as i64;
    if pct_minor != expected_minor || !(0..=FULL_PCT_MINOR).contains(&pct_minor) {
        return Err("Distribution percentage precision is invalid".to_owned());
    }
    Ok(())
}

fn map_distribution_integrity_error(
    err: rusqlite::Error,
    name: &str,
    item_id: Option<i64>,
) -> String {
    let message = err.to_string();
    if message.contains("distribution_items.name") {
        return format!("Distribution item '{name}' already exists");
    }
    if message.contains("distribution_subitems.item_id, distribution_subitems.name") {
        if let Some(id) = item_id {
            return format!("Distribution subitem '{name}' already exists for item #{id}");
        }
        return format!("Distribution subitem '{name}' already exists");
    }
    format!("sqlite error: {err}")
}

fn distribution_item_from_conn(
    conn: &Connection,
    item_id: i64,
) -> StorageResult<DistributionItemPayload> {
    let mut item = conn.query_row(
        "SELECT id, name, group_name, sort_order, pct, pct_minor, is_active
         FROM distribution_items
         WHERE id = ?",
        [item_id],
        |row| {
            Ok(DistributionItemPayload {
                id: row.get(0)?,
                name: row.get(1)?,
                group_name: row.get(2)?,
                sort_order: row.get(3)?,
                pct: row.get(4)?,
                pct_minor: row.get(5)?,
                is_active: row.get(6)?,
                amount_base: 0.0,
                amount_minor: 0,
                subitems: Vec::new(),
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Distribution item not found: {item_id}"))
    ?;
    let mut stmt = conn
        .prepare(
            "SELECT id, item_id, name, sort_order, pct, pct_minor, is_active
             FROM distribution_subitems
             WHERE item_id = ?
             ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([item_id], |row| {
            Ok(DistributionSubitemPayload {
                id: row.get(0)?,
                item_id: row.get(1)?,
                name: row.get(2)?,
                sort_order: row.get(3)?,
                pct: row.get(4)?,
                pct_minor: row.get(5)?,
                is_active: row.get(6)?,
                amount_base: 0.0,
                amount_minor: 0,
            })
        })
        .map_err(sqlite_err)?;
    item.subitems = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
    Ok(item)
}

fn distribution_subitem_from_conn(
    conn: &Connection,
    subitem_id: i64,
) -> StorageResult<DistributionSubitemPayload> {
    conn.query_row(
        "SELECT id, item_id, name, sort_order, pct, pct_minor, is_active
         FROM distribution_subitems
         WHERE id = ?",
        [subitem_id],
        |row| {
            Ok(DistributionSubitemPayload {
                id: row.get(0)?,
                item_id: row.get(1)?,
                name: row.get(2)?,
                sort_order: row.get(3)?,
                pct: row.get(4)?,
                pct_minor: row.get(5)?,
                is_active: row.get(6)?,
                amount_base: 0.0,
                amount_minor: 0,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Distribution subitem not found: {subitem_id}"))
}

fn distribution_item_exists(conn: &Connection, item_id: i64) -> StorageResult<bool> {
    conn.query_row(
        "SELECT 1 FROM distribution_items WHERE id = ?",
        [item_id],
        |_| Ok(()),
    )
    .optional()
    .map_err(sqlite_err)
    .map(|row| row.is_some())
}

fn budget_from_conn(conn: &Connection, budget_id: i64) -> StorageResult<BudgetPayload> {
    conn.query_row(
        "SELECT id, category, start_date, end_date,
                limit_base, limit_base_minor, include_mandatory, scope_type, scope_value
         FROM budgets
         WHERE id = ?",
        [budget_id],
        |row| {
            Ok(BudgetPayload {
                id: row.get(0)?,
                category: row.get(1)?,
                start_date: row.get(2)?,
                end_date: row.get(3)?,
                limit_base: row.get(4)?,
                limit_base_minor: row.get(5)?,
                include_mandatory: row.get(6)?,
                scope_type: row.get(7)?,
                scope_value: row.get(8)?,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Budget not found: {budget_id}"))
}

fn budget_exists(conn: &Connection, budget_id: i64) -> StorageResult<bool> {
    conn.query_row(
        "SELECT 1 FROM budgets WHERE id = ?",
        [budget_id],
        |_| Ok(()),
    )
    .optional()
    .map_err(sqlite_err)
    .map(|row| row.is_some())
}

fn budget_date_parts(value: &str) -> StorageResult<(i32, i32, i32)> {
    let parts: Vec<_> = value.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("Invalid budget date: {value}"));
    }
    let year = parts[0]
        .parse::<i32>()
        .map_err(|_| format!("Invalid budget date: {value}"))?;
    let month = parts[1]
        .parse::<i32>()
        .map_err(|_| format!("Invalid budget date: {value}"))?;
    let day = parts[2]
        .parse::<i32>()
        .map_err(|_| format!("Invalid budget date: {value}"))?;
    if parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
        || !(1..=12).contains(&month)
    {
        return Err(format!("Invalid budget date: {value}"));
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
    if !(1..=days[(month - 1) as usize]).contains(&day) {
        return Err(format!("Invalid budget date: {value}"));
    }
    if (year, month, day) < (1970, 1, 1) {
        return Err(format!("Budget date cannot be earlier than 1970-01-01: {value}"));
    }
    Ok((year, month, day))
}

fn budget_day_number(year: i32, month: i32, day: i32) -> i64 {
    let y = year - i32::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400;
    let month_index = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    i64::from(era * 146097 + day_of_era)
}

fn normalize_budget_fields(
    category: &str,
    scope_type: &str,
    scope_value: &str,
    limit_base: f64,
    limit_base_minor: i64,
) -> StorageResult<(String, String, String)> {
    let scope_type = scope_type.trim().to_ascii_lowercase();
    if scope_type != "category" && scope_type != "tag" {
        return Err("scope_type must be 'category' or 'tag'".to_owned());
    }
    let normalized_category = category.trim().to_owned();
    let normalized_scope_value = if scope_type == "tag" {
        normalize_tag_name(scope_value)
    } else {
        scope_value.trim().to_owned()
    };
    if normalized_category.is_empty() || normalized_scope_value.is_empty() {
        return Err("scope_value is required".to_owned());
    }
    if !limit_base.is_finite() || limit_base_minor <= 0 {
        return Err("Budget limit must be positive".to_owned());
    }
    Ok((normalized_category, scope_type, normalized_scope_value))
}

fn validate_budget_payload(
    category: &str,
    scope_type: &str,
    scope_value: &str,
    start_date: &str,
    end_date: &str,
    limit_base: f64,
    limit_base_minor: i64,
) -> StorageResult<()> {
    normalize_budget_fields(
        category,
        scope_type,
        scope_value,
        limit_base,
        limit_base_minor,
    )?;
    budget_date_parts(start_date)?;
    budget_date_parts(end_date)?;
    if start_date > end_date {
        return Err("start_date must be <= end_date".to_owned());
    }
    Ok(())
}

fn budget_status(start_date: &str, end_date: &str, today: &str) -> StorageResult<String> {
    let start = budget_date_parts(start_date)?;
    let end = budget_date_parts(end_date)?;
    let today = budget_date_parts(today)?;
    Ok(if today < start {
        "future"
    } else if today > end {
        "expired"
    } else {
        "active"
    }
    .to_owned())
}

/// Projected spend, projected remaining, days left, forecast message key and its JSON params.
type BudgetForecast = (
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

fn budget_forecast(
    budget: &BudgetPayload,
    spent_minor: i64,
    today: &str,
) -> StorageResult<BudgetForecast> {
    let start = budget_date_parts(&budget.start_date)?;
    let end = budget_date_parts(&budget.end_date)?;
    let today = budget_date_parts(today)?;
    let total_days =
        (budget_day_number(end.0, end.1, end.2) - budget_day_number(start.0, start.1, start.2) + 1)
            .max(1);
    let elapsed_days = if today < start {
        0
    } else if today > end {
        total_days
    } else {
        budget_day_number(today.0, today.1, today.2) - budget_day_number(start.0, start.1, start.2)
            + 1
    };
    if elapsed_days < 3 && spent_minor < (budget.limit_base_minor / 10).max(1) {
        return Ok((None, None, None, None, None));
    }
    let daily_burn = spent_minor as f64 / elapsed_days.max(1) as f64;
    let projected_spent = (daily_burn * total_days as f64).round() as i64;
    let projected_remaining = budget.limit_base_minor - projected_spent;
    let current_remaining = budget.limit_base_minor - spent_minor;
    let days_left = if daily_burn > 0.0 && current_remaining > 0 {
        Some((current_remaining as f64 / daily_burn).max(0.0) as i64)
    } else {
        None
    };
    let remaining = minor_to_money_value(projected_remaining);
    let (key, params) = if projected_remaining < 0
        && let Some(days) = days_left
    {
        (
            "budget.forecast.overspend_in_days",
            Some(format!("{{\"days\":{days}}}")),
        )
    } else if projected_remaining < 0 {
        ("budget.forecast.overspend", None)
    } else {
        (
            "budget.forecast.remaining",
            Some(format!("{{\"amount_base\":{remaining:.2}}}")),
        )
    };
    Ok((
        Some(projected_remaining),
        Some(projected_remaining),
        days_left,
        Some(key.to_owned()),
        params,
    ))
}

fn debt_from_conn(conn: &Connection, debt_id: i64) -> StorageResult<DebtPayload> {
    conn.query_row(
        "SELECT id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at, closed_at
         FROM debts
         WHERE id = ?",
        [debt_id],
        |row| {
            Ok(DebtPayload {
                id: row.get(0)?,
                contact_name: row.get(1)?,
                kind: row.get(2)?,
                total_amount_minor: row.get(3)?,
                remaining_amount_minor: row.get(4)?,
                currency: row.get(5)?,
                interest_rate: row.get(6)?,
                status: row.get(7)?,
                created_at: row.get(8)?,
                closed_at: row.get(9)?,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Debt not found: {debt_id}"))
}

fn debt_payment_from_conn(conn: &Connection, payment_id: i64) -> StorageResult<DebtPaymentPayload> {
    conn.query_row(
        "SELECT id, debt_id, record_id, operation_type, principal_paid_minor,
                is_write_off, payment_date
         FROM debt_payments
         WHERE id = ?",
        [payment_id],
        |row| {
            Ok(DebtPaymentPayload {
                id: row.get(0)?,
                debt_id: row.get(1)?,
                record_id: row.get(2)?,
                operation_type: row.get(3)?,
                principal_paid_minor: row.get(4)?,
                is_write_off: row.get(5)?,
                payment_date: row.get(6)?,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Debt payment not found: {payment_id}"))
}

fn ensure_active_debt_wallet_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
) -> StorageResult<()> {
    match wallet_is_active_in_tx(tx, wallet_id)? {
        None => Err(format!("Wallet not found: {wallet_id}")),
        Some(false) => Err("Cannot create obligation for inactive wallet".to_owned()),
        Some(true) => Ok(()),
    }
}

/// The operation of a debt payment, if it has one.
fn payment_money_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payment_id: i64,
) -> StorageResult<WalletMoney> {
    WalletMoney::of_records(
        tx,
        "id = (SELECT record_id FROM debt_payments WHERE id = ?1)",
        [payment_id],
    )
}

/// A debt amount in the base currency at the rate of the operation date.
struct DebtAmountBase {
    rate: f64,
    rate_text: String,
    amount_minor: i64,
}

fn debt_amount_base_in_tx(
    tx: &rusqlite::Transaction<'_>,
    amount_minor: i64,
    currency: &str,
    date: &str,
) -> StorageResult<DebtAmountBase> {
    let base_currency = base_currency_code_for_debt_in_tx(tx)?;
    let currency = currency.trim().to_uppercase();
    let rate_text = resolve_currency_rate_in_tx(tx, &base_currency, &currency, date)?;
    let rate = rate_text
        .parse::<f64>()
        .map_err(|_| "invalid rate_at_operation".to_owned())?;
    let amount_base_minor = convert_minor_units_by_rate_ratio(amount_minor, &rate_text, "1")?;
    if amount_base_minor <= 0 {
        return Err("Base amount must be positive".to_owned());
    }
    Ok(DebtAmountBase {
        rate,
        rate_text,
        amount_minor: amount_base_minor,
    })
}

fn base_currency_code_for_debt_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<String> {
    let has_schema_meta = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_meta'",
            [],
            |_| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if !has_schema_meta {
        return Ok("KZT".to_owned());
    }
    let value = tx
        .query_row(
            "SELECT value FROM schema_meta WHERE key = 'base_currency' LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .unwrap_or_else(|| "KZT".to_owned());
    let normalized = value.trim().to_uppercase();
    if normalized.is_empty() {
        Ok("KZT".to_owned())
    } else {
        Ok(normalized)
    }
}

fn validate_debt_date(value: &str) -> StorageResult<()> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err("Date must use YYYY-MM-DD format".to_owned());
    }
    let year = parse_debt_date_part(value, 0, 4, "year")?;
    let month = parse_debt_date_part(value, 5, 7, "month")?;
    let day = parse_debt_date_part(value, 8, 10, "day")?;
    if !(1..=12).contains(&month) {
        return Err("Date month must be between 01 and 12".to_owned());
    }
    let max_day = debt_days_in_month(year, month);
    if day < 1 || day > max_day {
        return Err(format!("Date day must be between 01 and {max_day:02}"));
    }
    crate::validate_ymd_date(value)
}

fn parse_debt_date_part(value: &str, start: usize, end: usize, name: &str) -> StorageResult<i32> {
    let part = &value[start..end];
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("Date {name} must contain digits only"));
    }
    part.parse::<i32>()
        .map_err(|_| format!("Date {name} is invalid"))
}

fn debt_days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if debt_is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn debt_is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn insert_debt_row(conn: &Connection, debt: &DebtPayload, with_id: bool) -> StorageResult<i64> {
    if with_id {
        conn.execute(
            "INSERT INTO debts (
                id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at, closed_at
             )
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                debt.id,
                debt.contact_name,
                debt.kind,
                debt.total_amount_minor,
                debt.remaining_amount_minor,
                debt.currency,
                debt.interest_rate,
                debt.status,
                debt.created_at,
                debt.closed_at
            ],
        )
        .map_err(sqlite_err)?;
        Ok(debt.id)
    } else {
        conn.execute(
            "INSERT INTO debts (
                contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at, closed_at
             )
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                debt.contact_name,
                debt.kind,
                debt.total_amount_minor,
                debt.remaining_amount_minor,
                debt.currency,
                debt.interest_rate,
                debt.status,
                debt.created_at,
                debt.closed_at
            ],
        )
        .map_err(sqlite_err)?;
        Ok(conn.last_insert_rowid())
    }
}

fn insert_debt_record_row(
    conn: &Connection,
    record: &DebtRecordPayload,
    related_debt_id: i64,
) -> StorageResult<i64> {
    conn.execute(
        "INSERT INTO records (
            type, date, wallet_id, transfer_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note, period
         )
         VALUES (?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            record.record_type,
            record.date,
            record.wallet_id,
            related_debt_id,
            record.amount_original,
            record.amount_original_minor,
            record.currency,
            record.rate_at_operation,
            record.rate_at_operation_text,
            record.amount_base,
            record.amount_base_minor,
            record.category,
            record.note,
            record.period
        ],
    )
    .map_err(sqlite_err)?;
    Ok(conn.last_insert_rowid())
}

fn insert_debt_payment_row(
    conn: &Connection,
    payment: &DebtPaymentPayload,
    debt_id: i64,
    record_id: Option<i64>,
    with_id: bool,
) -> StorageResult<i64> {
    if with_id {
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                payment.id,
                debt_id,
                record_id,
                payment.operation_type,
                payment.principal_paid_minor,
                payment.is_write_off,
                payment.payment_date
            ],
        )
        .map_err(sqlite_err)?;
        Ok(payment.id)
    } else {
        conn.execute(
            "INSERT INTO debt_payments (
                debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (?, ?, ?, ?, ?, ?)",
            params![
                debt_id,
                record_id,
                payment.operation_type,
                payment.principal_paid_minor,
                payment.is_write_off,
                payment.payment_date
            ],
        )
        .map_err(sqlite_err)?;
        Ok(conn.last_insert_rowid())
    }
}

#[cfg(test)]
mod tests;
