use std::cell::RefCell;
use std::collections::HashMap;

use std::collections::BTreeMap;

use crate::current_rates::{CurrentRates, CurrentTotal, MissingRates};
use crate::record_filter::has_tag;
use crate::{
    minor_amount_expr, round_money, sqlite_err, with_cached_read_connection,
    AnalyticsBreakdownDetail, AnalyticsBreakdownRow, AnalyticsCapitalPoint, AnalyticsDailyRow,
    AnalyticsFilters, AnalyticsMonthlyRow, AnalyticsSnapshot, AnalyticsSummary, RecordFilterPayload,
    StorageResult,
};
use rusqlite::{params_from_iter, types::Value, Connection};

fn validate_period(start: &str, end: &str) -> StorageResult<()> {
    fn valid_date(value: &str) -> bool {
        if value.len() != 10 || !value.is_ascii() {
            return false;
        }
        let bytes = value.as_bytes();
        if bytes[4] != b'-' || bytes[7] != b'-' {
            return false;
        }
        let year = match value[0..4].parse::<i32>() {
            Ok(value) => value,
            Err(_) => return false,
        };
        let month = match value[5..7].parse::<u32>() {
            Ok(value) => value,
            Err(_) => return false,
        };
        let day = match value[8..10].parse::<u32>() {
            Ok(value) => value,
            Err(_) => return false,
        };
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        days_in_month > 0 && (1..=days_in_month).contains(&day)
    }

    if !valid_date(start) || !valid_date(end) {
        return Err("Analytics dates must use YYYY-MM-DD".to_owned());
    }
    if start > end {
        return Err("Analytics start date must not be after end date".to_owned());
    }
    Ok(())
}

fn group_other(mut rows: Vec<AnalyticsBreakdownRow>) -> Vec<AnalyticsBreakdownRow> {
    const MAX_SLICES: usize = 10;
    if rows.len() <= MAX_SLICES {
        return rows;
    }
    let tail = rows.split_off(MAX_SLICES - 1);
    let amount_base: i64 = tail.iter().map(|row| row.amount_base).sum();
    let record_count = tail.iter().map(|row| row.record_count).sum();
    let incomplete = tail.iter().any(|row| row.incomplete);
    let details = tail
        .iter()
        .map(|row| AnalyticsBreakdownDetail {
            label: row.label.clone(),
            amount_base: row.amount_base,
            record_count: row.record_count,
            filter: row.filter.clone(),
        })
        .collect();
    rows.push(AnalyticsBreakdownRow {
        label: "Other".to_owned(),
        amount_base,
        record_count,
        filter: None,
        color: String::new(),
        is_other: true,
        details,
        incomplete,
    });
    rows
}

/// Current-rate totals keep the Python contract: each amount is multiplied by today's rate
/// without rounding, the products are added and only the total is rounded. SQL adds the
/// original amounts of each currency exactly; [`current_totals`] multiplies each sum by its
/// rate, which gives the same total as multiplying row by row.
#[derive(Default)]
struct KeyTotal {
    sum: CurrentTotal,
    count: i64,
}

/// Today's rates with the currencies the page turned out to need and not have: for the
/// figures of the records, and apart for the capital, which counts every wallet and record
/// whatever the filters are.
struct PageRates {
    rates: CurrentRates,
    missing: RefCell<MissingRates>,
    capital_missing: RefCell<MissingRates>,
}

/// Runs `sql`, which selects `(key TEXT, currency TEXT, original_minor INTEGER, count INTEGER)`
/// grouped by key and currency, and folds the currencies of each key at today's rates.
fn current_totals(
    conn: &Connection,
    sql: &str,
    params: &[Value],
    rates: &CurrentRates,
    missing: &RefCell<MissingRates>,
) -> StorageResult<BTreeMap<String, KeyTotal>> {
    let mut statement = conn.prepare(sql).map_err(sqlite_err)?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(sqlite_err)?;
    let mut totals = BTreeMap::<String, KeyTotal>::new();
    for row in rows {
        let (key, currency, minor, count) = row.map_err(sqlite_err)?;
        let total = totals.entry(key).or_default();
        let amount = rates.convert(minor, &currency);
        missing.borrow_mut().note(&amount);
        total.sum.add(&amount);
        total.count += count;
    }
    Ok(totals)
}

fn original_amount(prefix: &str) -> String {
    minor_amount_expr(&format!("{prefix}amount_original"))
}

const KEY_SEPARATOR: char = '\u{1f}';

/// Fixed-mode amount of one record in base minor units.
fn amount_expression(prefix: &str) -> String {
    minor_amount_expr(&format!("{prefix}amount_base"))
}

fn signed_amount_expression(prefix: &str) -> String {
    let amount = amount_expression(prefix);
    format!("CASE WHEN {prefix}type = 'income' THEN {amount} ELSE -{amount} END")
}

const ALL_TIME_START: &str = "0000-01-01";
const ALL_TIME_END: &str = "9999-12-31";

fn period_for(value: &str) -> (String, String) {
    if value.is_empty() || value.eq_ignore_ascii_case("all_time") {
        return (ALL_TIME_START.to_owned(), ALL_TIME_END.to_owned());
    }
    if value.len() == 7 {
        let year = value
            .get(0..4)
            .and_then(|year| year.parse::<i32>().ok())
            .unwrap_or(0);
        let month = value
            .get(5..7)
            .and_then(|month| month.parse::<u32>().ok())
            .unwrap_or(1);
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let end_day = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        return (format!("{value}-01"), format!("{value}-{end_day:02}"));
    }
    (format!("{value}-01-01"), format!("{value}-12-31"))
}

fn validate_infographic_periods(filters: &AnalyticsFilters) -> StorageResult<()> {
    let pie = filters.pie_period.trim();
    if !pie.is_empty() && !pie.eq_ignore_ascii_case("all_time") {
        if pie.len() != 7 {
            return Err("Analytics pie period must use YYYY-MM or all_time".to_owned());
        }
        let range = period_for(pie);
        validate_period(&range.0, &range.1)?;
    }
    let daily = filters.daily_month.trim();
    if !daily.is_empty() {
        if daily.len() != 7 {
            return Err("Analytics daily month must use YYYY-MM".to_owned());
        }
        let range = period_for(daily);
        validate_period(&range.0, &range.1)?;
    }
    let yearly = filters.monthly_year.trim();
    if !yearly.is_empty() {
        if yearly.len() != 4 {
            return Err("Analytics monthly year must use YYYY".to_owned());
        }
        let range = period_for(yearly);
        validate_period(&range.0, &range.1)?;
    }
    Ok(())
}

fn with_period(filters: &AnalyticsFilters, start: String, end: String) -> AnalyticsFilters {
    let mut copy = filters.clone();
    copy.period_start = start;
    copy.period_end = end;
    copy.category.clear();
    copy.tag.clear();
    copy.wallet_id = None;
    copy
}

fn categories_from_conn(conn: &Connection, start: &str, end: &str) -> StorageResult<Vec<String>> {
    let mut statement = conn.prepare("SELECT DISTINCT category FROM records WHERE type IN ('income', 'expense', 'mandatory_expense') AND transfer_id IS NULL AND category <> 'Transfer' AND date >= ?1 AND date <= ?2 AND trim(category) <> '' ORDER BY category COLLATE NOCASE, category").map_err(sqlite_err)?;
    let rows = statement
        .query_map((start, end), |row| row.get(0))
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

fn tags_from_conn(conn: &Connection, start: &str, end: &str) -> StorageResult<Vec<String>> {
    let mut statement = conn.prepare("SELECT DISTINCT t.name FROM tags t JOIN record_tags rt ON rt.tag_id = t.id JOIN records r ON r.id = rt.record_id WHERE r.type IN ('expense', 'mandatory_expense') AND r.transfer_id IS NULL AND r.category <> 'Transfer' AND r.date >= ?1 AND r.date <= ?2 AND trim(t.name) <> '' ORDER BY t.name COLLATE NOCASE, t.name").map_err(sqlite_err)?;
    let rows = statement
        .query_map((start, end), |row| row.get(0))
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

fn months_from_conn(conn: &Connection) -> StorageResult<Vec<String>> {
    let mut statement = conn
        .prepare("SELECT DISTINCT substr(date, 1, 7) FROM records ORDER BY 1")
        .map_err(sqlite_err)?;
    let rows = statement
        .query_map([], |row| row.get(0))
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

fn years_from_conn(conn: &Connection) -> StorageResult<Vec<String>> {
    let mut statement = conn
        .prepare("SELECT DISTINCT substr(date, 1, 4) FROM records ORDER BY 1")
        .map_err(sqlite_err)?;
    let rows = statement
        .query_map([], |row| row.get(0))
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

fn filter_tags(filters: &AnalyticsFilters) -> Vec<String> {
    filters
        .tag
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The records Analytics counts for these filters, without a condition for several tags at
/// once: [`RecordFilterPayload`] has none, [`record_predicate`] adds it.
fn selection(filters: &AnalyticsFilters, record_type: Option<&str>) -> RecordFilterPayload {
    let text = |value: &str| Some(value.to_owned()).filter(|value| !value.is_empty());
    let mut tags = filter_tags(filters);
    RecordFilterPayload {
        start_date: text(&filters.period_start).filter(|date| date != ALL_TIME_START),
        end_date: text(&filters.period_end).filter(|date| date != ALL_TIME_END),
        wallet_id: filters.wallet_id,
        record_type: record_type.map(str::to_owned),
        category: text(filters.category.trim()),
        tag: tags.pop().filter(|_| tags.is_empty()),
        without_transfers: true,
        without_transfer_category: true,
        ..RecordFilterPayload::default()
    }
}

/// The filter that lists the records of a figure, for the figures of these filters. `None`
/// when the journal cannot show the same sum: it adds stored amounts, not current rates, and
/// takes one tag.
fn figure_filter(filters: &AnalyticsFilters, record_type: Option<&str>) -> Option<RecordFilterPayload> {
    (filters.totals_mode != "current" && filter_tags(filters).len() <= 1)
        .then(|| selection(filters, record_type))
}

/// [`figure_filter`] for the part of the period between two dates.
fn figure_filter_within(
    filters: &AnalyticsFilters,
    record_type: Option<&str>,
    (start, end): (String, String),
) -> Option<RecordFilterPayload> {
    let mut part = filters.clone();
    part.period_start = start.max(part.period_start);
    part.period_end = end.min(part.period_end);
    figure_filter(&part, record_type)
}

fn record_predicate(
    filters: &AnalyticsFilters,
    record_type: Option<&str>,
    alias: &str,
) -> (String, Vec<Value>) {
    let (mut predicate, mut values) = selection(filters, record_type).predicate(alias);
    let tags = filter_tags(filters);
    if tags.len() > 1 {
        let joiner = if filters.tag_mode == "and" { " AND " } else { " OR " };
        let record_id = format!("{}id", if alias.is_empty() { "records." } else { alias });
        let clauses: Vec<String> = tags
            .into_iter()
            .map(|tag| {
                values.push(Value::Text(tag));
                has_tag(&record_id, &format!("filter_t.name = ?{}", values.len()))
            })
            .collect();
        predicate.push_str(&format!(" AND ({})", clauses.join(joiner)));
    }
    (predicate, values)
}

fn breakdown_rows(
    conn: &Connection,
    filters: &AnalyticsFilters,
    current_rates: Option<&PageRates>,
) -> StorageResult<Vec<AnalyticsBreakdownRow>> {
    let (predicate, params) = record_predicate(filters, Some("expense"), "");
    let filter = format!("FROM records WHERE {predicate}");
    let figure = figure_filter(filters, Some("expense"));
    if let Some(rates) = current_rates {
        let original = original_amount("");
        let totals = current_totals(
            conn,
            &format!(
                "SELECT category, UPPER(currency), COALESCE(SUM({original}), 0), COUNT(*) \
                 {filter} GROUP BY category, UPPER(currency)"
            ),
            &params,
            &rates.rates,
            &rates.missing,
        )?;
        let rows = totals
            .into_iter()
            .map(|(label, total)| AnalyticsBreakdownRow {
                label,
                amount_base: total.sum.minor(),
                incomplete: total.sum.incomplete(),
                record_count: total.count,
                filter: None,
                color: String::new(),
                is_other: false,
                details: Vec::new(),
            })
            .collect();
        return Ok(sorted_breakdown(rows));
    }
    let amount = amount_expression("");
    let sql = format!(
        "SELECT category, COALESCE(SUM({amount}), 0), COUNT(*) {filter} \
         GROUP BY category ORDER BY 2 DESC, category COLLATE NOCASE, category"
    );
    let mut statement = conn.prepare(&sql).map_err(sqlite_err)?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            let label: String = row.get(0)?;
            let amount_base: i64 = row.get(1)?;
            Ok(AnalyticsBreakdownRow {
                filter: figure.clone().filter(|_| amount_base != 0).map(|figure| RecordFilterPayload {
                    category: Some(label.clone()),
                    ..figure
                }),
                label,
                amount_base,
                record_count: row.get(2)?,
                color: String::new(),
                is_other: false,
                details: Vec::new(),
                incomplete: false,
            })
        })
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

/// The SQL order of the fixed-mode queries: amount descending, then label `COLLATE NOCASE`.
fn sorted_breakdown(mut rows: Vec<AnalyticsBreakdownRow>) -> Vec<AnalyticsBreakdownRow> {
    rows.sort_by(|left, right| {
        right
            .amount_base
            .cmp(&left.amount_base)
            .then_with(|| {
                left.label
                    .to_ascii_lowercase()
                    .cmp(&right.label.to_ascii_lowercase())
            })
            .then_with(|| left.label.cmp(&right.label))
    });
    rows
}

fn tag_rows(
    conn: &Connection,
    filters: &AnalyticsFilters,
    current_rates: Option<&PageRates>,
) -> StorageResult<Vec<AnalyticsBreakdownRow>> {
    let (predicate, params) = record_predicate(filters, Some("expense"), "r.");
    let filter = format!(
        "FROM records r JOIN record_tags rt ON rt.record_id = r.id JOIN tags t ON t.id = rt.tag_id \
         WHERE {predicate}"
    );
    let figure = figure_filter(filters, Some("expense"));
    if let Some(rates) = current_rates {
        let original = original_amount("r.");
        let totals = current_totals(
            conn,
            &format!(
                "SELECT t.name || char(31) || COALESCE(t.color, ''), UPPER(r.currency), \
                 COALESCE(SUM({original}), 0), COUNT(DISTINCT r.id) \
                 {filter} GROUP BY t.id, t.name, t.color, UPPER(r.currency)"
            ),
            &params,
            &rates.rates,
            &rates.missing,
        )?;
        let rows = totals
            .into_iter()
            .map(|(key, total)| {
                let (label, color) = key.split_once(KEY_SEPARATOR).unwrap_or((&key, ""));
                AnalyticsBreakdownRow {
                    label: label.to_owned(),
                    amount_base: total.sum.minor(),
                    incomplete: total.sum.incomplete(),
                    record_count: total.count,
                    filter: None,
                    color: color.to_owned(),
                    is_other: false,
                    details: Vec::new(),
                }
            })
            .collect();
        return Ok(sorted_breakdown(rows));
    }
    let amount = amount_expression("r.");
    let sql = format!(
        "SELECT t.name, COALESCE(t.color, ''), COALESCE(SUM({amount}), 0), COUNT(DISTINCT r.id) \
         {filter} GROUP BY t.id, t.name, t.color ORDER BY 3 DESC, t.name COLLATE NOCASE, t.name"
    );
    let mut statement = conn.prepare(&sql).map_err(sqlite_err)?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            let label: String = row.get(0)?;
            let amount_base: i64 = row.get(2)?;
            Ok(AnalyticsBreakdownRow {
                // Under a filter by another tag this figure needs both of them.
                filter: figure
                    .clone()
                    .filter(|figure| {
                        amount_base != 0 && figure.tag.as_ref().is_none_or(|tag| *tag == label)
                    })
                    .map(|figure| RecordFilterPayload { tag: Some(label.clone()), ..figure }),
                label,
                amount_base,
                record_count: row.get(3)?,
                color: row.get(1)?,
                is_other: false,
                details: Vec::new(),
                incomplete: false,
            })
        })
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

fn monthly_rows(
    conn: &Connection,
    filters: &AnalyticsFilters,
    current_rates: Option<&PageRates>,
) -> StorageResult<Vec<AnalyticsMonthlyRow>> {
    let (predicate, params) = record_predicate(filters, None, "");
    let months = calendar(
        conn,
        r#"WITH RECURSIVE months(month_start) AS (
             SELECT date(?1, 'start of month')
             UNION ALL
             SELECT date(month_start, '+1 month') FROM months
             WHERE month_start < date(?2, 'start of month')
         ) SELECT strftime('%Y-%m', month_start) FROM months ORDER BY month_start"#,
        filters,
    )?;
    let totals = income_expense_by(conn, "substr(date, 1, 7)", &predicate, &params, current_rates)?;
    Ok(months
        .into_iter()
        .map(|month| {
            let (income, expenses) = totals.get(&month).copied().unwrap_or_default();
            monthly_row(filters, month, income, expenses)
        })
        .collect())
}

fn monthly_row(
    filters: &AnalyticsFilters,
    month: String,
    income: i64,
    expenses: i64,
) -> AnalyticsMonthlyRow {
    let cashflow = income - expenses;
    let figure = |amount: i64, record_type: Option<&str>| {
        (amount != 0)
            .then(|| figure_filter_within(filters, record_type, period_for(&month)))
            .flatten()
    };
    AnalyticsMonthlyRow {
        income_filter: figure(income, Some("income")),
        expenses_filter: figure(expenses, Some("expense")),
        cashflow_filter: figure(cashflow, None),
        month,
        income_base: income,
        expenses_base: expenses,
        cashflow_base: cashflow,
        savings_rate: if income > 0 {
            round_money(cashflow as f64 / income as f64 * 100.0)
        } else {
            0.0
        },
    }
}

/// The dates or months of a period, from a recursive CTE over `?1` and `?2`.
fn calendar(conn: &Connection, sql: &str, filters: &AnalyticsFilters) -> StorageResult<Vec<String>> {
    let mut statement = conn.prepare(sql).map_err(sqlite_err)?;
    let rows = statement
        .query_map(
            (filters.period_start.as_str(), filters.period_end.as_str()),
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

/// Income and expense totals of the filtered records, in base minor units, per `key`.
fn income_expense_by(
    conn: &Connection,
    key: &str,
    predicate: &str,
    params: &[Value],
    current_rates: Option<&PageRates>,
) -> StorageResult<HashMap<String, (i64, i64)>> {
    let filter = format!(
        "FROM records WHERE {predicate}"
    );
    let mut result = HashMap::<String, (i64, i64)>::new();
    if let Some(rates) = current_rates {
        let original = original_amount("");
        let totals = current_totals(
            conn,
            &format!(
                "SELECT {key} || char(31) || CASE WHEN type = 'income' THEN 'i' ELSE 'e' END, \
                 UPPER(currency), COALESCE(SUM({original}), 0), COUNT(*) \
                 {filter} GROUP BY 1, UPPER(currency)"
            ),
            params,
            &rates.rates,
            &rates.missing,
        )?;
        for (composite, total) in totals {
            let Some((key, side)) = composite.rsplit_once(KEY_SEPARATOR) else {
                continue;
            };
            let entry = result.entry(key.to_owned()).or_default();
            if side == "i" {
                entry.0 = total.sum.minor();
            } else {
                entry.1 = total.sum.minor();
            }
        }
        return Ok(result);
    }
    let amount = amount_expression("");
    let sql = format!(
        "SELECT {key}, \
         COALESCE(SUM(CASE WHEN type = 'income' THEN {amount} ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN type IN ('expense', 'mandatory_expense') THEN {amount} ELSE 0 END), 0) \
         {filter} GROUP BY {key}"
    );
    let mut statement = conn.prepare(&sql).map_err(sqlite_err)?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((row.get::<_, String>(0)?, (row.get(1)?, row.get(2)?)))
        })
        .map_err(sqlite_err)?;
    for row in rows {
        let (key, totals) = row.map_err(sqlite_err)?;
        result.insert(key, totals);
    }
    Ok(result)
}

fn daily_rows(
    conn: &Connection,
    filters: &AnalyticsFilters,
    current_rates: Option<&PageRates>,
) -> StorageResult<Vec<AnalyticsDailyRow>> {
    let (predicate, params) = record_predicate(filters, None, "");
    let days = calendar(
        conn,
        r#"WITH RECURSIVE days(day) AS (
             SELECT ?1
             UNION ALL
             SELECT date(day, '+1 day') FROM days WHERE day < ?2
         ) SELECT day FROM days ORDER BY day"#,
        filters,
    )?;
    let totals = income_expense_by(conn, "date", &predicate, &params, current_rates)?;
    Ok(days
        .into_iter()
        .map(|day| {
            let (income, expenses) = totals.get(&day).copied().unwrap_or_default();
            let figure = |amount: i64, record_type: &str| {
                (amount != 0)
                    .then(|| figure_filter_within(filters, Some(record_type), (day.clone(), day.clone())))
                    .flatten()
            };
            AnalyticsDailyRow {
                income_filter: figure(income, "income"),
                expenses_filter: figure(expenses, "expense"),
                day,
                income_base: income,
                expenses_base: expenses,
            }
        })
        .collect())
}

fn capital_rows(
    conn: &Connection,
    filters: &AnalyticsFilters,
    current_rates: Option<&PageRates>,
) -> StorageResult<Vec<(String, i64)>> {
    if let Some(rates) = current_rates {
        // The running balance is the unrounded sum up to each month, rounded per point.
        let original = original_amount("");
        let totals = current_totals(
            conn,
            &format!(
                "SELECT substr(date, 1, 7) || char(31) || CASE WHEN type = 'income' THEN '+' ELSE '-' END, \
                 UPPER(currency), COALESCE(SUM({original}), 0), COUNT(*) \
                 FROM records WHERE date <= ?2 GROUP BY 1, UPPER(currency)"
            ),
            &[
                Value::Text(filters.period_start.clone()),
                Value::Text(filters.period_end.clone()),
            ],
            &rates.rates,
            &rates.capital_missing,
        )?;
        let mut by_month = BTreeMap::<String, CurrentTotal>::new();
        for (composite, total) in totals {
            let Some((month, sign)) = composite.rsplit_once(KEY_SEPARATOR) else {
                continue;
            };
            let month_sum = by_month.entry(month.to_owned()).or_default();
            let mut signed = total.sum;
            if sign == "-" {
                signed = signed.negated();
            }
            month_sum.add(&signed);
        }
        let first_month = filters.period_start.get(0..7).unwrap_or("");
        let mut running = CurrentTotal::default();
        let mut points = Vec::new();
        for (month, delta) in by_month {
            running.add(&delta);
            if month.as_str() >= first_month {
                points.push((month, running.minor()));
            }
        }
        return Ok(points);
    }
    let signed = signed_amount_expression("");
    let sql = format!(
        "SELECT month, SUM(monthly_delta) OVER (ORDER BY month ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) \
         FROM (SELECT substr(date, 1, 7) AS month, COALESCE(SUM({signed}), 0) AS monthly_delta \
         FROM records WHERE date <= ?2 GROUP BY substr(date, 1, 7) ORDER BY month) \
         WHERE month >= substr(?1, 1, 7)"
    );
    let mut statement = conn.prepare(&sql).map_err(sqlite_err)?;
    let rows = statement
        .query_map(
            (filters.period_start.as_str(), filters.period_end.as_str()),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(sqlite_err)?;
    rows.map(|row| row.map_err(sqlite_err)).collect()
}

fn summary(
    conn: &Connection,
    filters: &AnalyticsFilters,
    monthly: &[AnalyticsMonthlyRow],
    initial_minor: i64,
    current_rates: Option<&PageRates>,
) -> StorageResult<AnalyticsSummary> {
    let (predicate, params) = record_predicate(filters, None, "");
    let (income, expenses) = income_expense_by(conn, "'all'", &predicate, &params, current_rates)?
        .remove("all")
        .unwrap_or_default();
    let days: f64 = conn
        .query_row(
            "SELECT julianday(?2) - julianday(?1) + 1",
            (filters.period_start.as_str(), filters.period_end.as_str()),
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    // Net worth at the period end is the last point of the running balance.
    let mut through_end = filters.clone();
    through_end.period_start = "0000-01-01".to_owned();
    let delta_minor = capital_rows(conn, &through_end, current_rates)?
        .last()
        .map(|point| point.1)
        .unwrap_or(0);
    let year = filters.period_end.get(0..4).unwrap_or("");
    let year_filters = with_period(filters, format!("{year}-01-01"), filters.period_end.clone());
    let (year_predicate, year_params) = record_predicate(&year_filters, None, "");
    let (year_income, year_expense) = income_expense_by(
        conn,
        "'year'",
        &year_predicate,
        &year_params,
        current_rates,
    )?
    .remove("year")
    .unwrap_or_default();
    let average = |values: Vec<i64>| -> i64 {
        if values.is_empty() {
            0
        } else {
            (values.iter().sum::<i64>() as f64 / values.len() as f64).round() as i64
        }
    };
    Ok(AnalyticsSummary {
        net_worth_base: initial_minor + delta_minor,
        savings_rate: if income > 0 {
            round_money((income - expenses) as f64 / income as f64 * 100.0)
        } else {
            0.0
        },
        burn_rate: if days > 0.0 {
            (expenses as f64 / days).round() as i64
        } else {
            0
        },
        average_monthly_income: average(monthly.iter().map(|row| row.income_base).collect()),
        average_monthly_expenses: average(monthly.iter().map(|row| row.expenses_base).collect()),
        year_income,
        year_expense,
    })
}

pub fn analytics_generate(
    db_path: &str,
    filters: &AnalyticsFilters,
) -> StorageResult<AnalyticsSnapshot> {
    validate_period(&filters.period_start, &filters.period_end)?;
    if !matches!(filters.breakdown_mode.as_str(), "category" | "tag") {
        return Err("Analytics breakdown mode must be category or tag".to_owned());
    }
    if !matches!(filters.totals_mode.as_str(), "fixed" | "current") {
        return Err("Analytics totals mode must be fixed or current".to_owned());
    }
    validate_infographic_periods(filters)?;
    with_cached_read_connection(db_path, |conn| {
        let page = PageRates {
            rates: CurrentRates::load(db_path)?,
            missing: RefCell::default(),
            capital_missing: RefCell::default(),
        };
        let rates = (filters.totals_mode == "current").then_some(&page);
        let monthly = monthly_rows(conn, filters, rates)?;
        let category_rows = breakdown_rows(
            conn,
            filters,
            rates,
        )?;
        let grouped_categories = group_other(category_rows.clone());
        let tags = group_other(tag_rows(conn, filters, rates)?);
        let pie_range = period_for(filters.pie_period.trim());
        let pie_filters = with_period(filters, pie_range.0, pie_range.1);
        let infographic_categories = group_other(breakdown_rows(
            conn,
            &pie_filters,
            rates,
        )?);
        let daily_month = if filters.daily_month.trim().is_empty() {
            filters
                .period_start
                .get(0..7)
                .unwrap_or("0000-01")
                .to_owned()
        } else {
            filters.daily_month.trim().to_owned()
        };
        let daily_range = period_for(&daily_month);
        let daily_filters = with_period(filters, daily_range.0, daily_range.1);
        let monthly_year = if filters.monthly_year.trim().is_empty() {
            filters.period_end.get(0..4).unwrap_or("0000").to_owned()
        } else {
            filters.monthly_year.trim().to_owned()
        };
        let monthly_range = period_for(&monthly_year);
        let monthly_filters = with_period(filters, monthly_range.0, monthly_range.1);
        let infographic_daily = daily_rows(conn, &daily_filters, rates)?;
        let infographic_monthly = monthly_rows(conn, &monthly_filters, rates)?;
        let initial = crate::wallets::initial_balance_base(conn, &page.rates, None)?;
        page.capital_missing.borrow_mut().note(&initial);
        let initial_minor = initial.minor();
        let capital = capital_rows(conn, filters, rates)?
            .into_iter()
            .map(|row| AnalyticsCapitalPoint {
                month: row.0,
                balance_base: initial_minor + row.1,
            })
            .collect();
        let suggested_categories =
            categories_from_conn(conn, &filters.period_start, &filters.period_end)?;
        let suggested_tags = tags_from_conn(conn, &filters.period_start, &filters.period_end)?;
        let infographic_months = months_from_conn(conn)?;
        let infographic_years = years_from_conn(conn)?;
        let summary = summary(conn, filters, &monthly, initial_minor, rates)?;
        let daily = daily_rows(conn, filters, rates)?;
        Ok(AnalyticsSnapshot {
            missing_rates: page.missing.into_inner().into_list(),
            capital_missing_rates: page.capital_missing.into_inner().into_list(),
            summary,
            capital,
            categories: category_rows,
            grouped_categories,
            tags,
            infographic_categories,
            monthly,
            daily,
            infographic_monthly,
            infographic_daily,
            suggested_categories,
            suggested_tags,
            infographic_months,
            infographic_years,
        })
    })
}

pub fn analytics_list_categories(
    db_path: &str,
    start: &str,
    end: &str,
) -> StorageResult<Vec<String>> {
    validate_period(start, end)?;
    with_cached_read_connection(db_path, |conn| categories_from_conn(conn, start, end))
}

pub fn analytics_list_tags(db_path: &str, start: &str, end: &str) -> StorageResult<Vec<String>> {
    validate_period(start, end)?;
    with_cached_read_connection(db_path, |conn| tags_from_conn(conn, start, end))
}

pub fn analytics_list_months(db_path: &str) -> StorageResult<Vec<String>> {
    with_cached_read_connection(db_path, months_from_conn)
}

pub fn analytics_list_years(db_path: &str) -> StorageResult<Vec<String>> {
    with_cached_read_connection(db_path, years_from_conn)
}

#[cfg(test)]
mod tests {
    use super::{analytics_generate, group_other, period_for, validate_period};
    use crate::{storage_clear_read_connection_cache, AnalyticsBreakdownRow, AnalyticsFilters};
    use rusqlite::Connection;

    #[test]
    fn rejects_impossible_calendar_dates() {
        assert!(validate_period("2024-02-29", "2024-03-01").is_ok());
        assert!(validate_period("2023-02-29", "2023-03-01").is_err());
        assert!(validate_period("2026-04-31", "2026-05-01").is_err());
    }

    #[test]
    fn uses_leap_day_for_february_infographic_period() {
        assert_eq!(period_for("2024-02").1, "2024-02-29");
        assert_eq!(period_for("2023-02").1, "2023-02-28");
    }

    #[test]
    fn groups_breakdown_after_nine_rows() {
        let rows = (0..11)
            .map(|index| AnalyticsBreakdownRow {
                label: format!("Category {index}"),
                amount_base: 100,
                record_count: 1,
                filter: None,
                color: String::new(),
                is_other: false,
                incomplete: false,
                details: Vec::new(),
            })
            .collect();
        let grouped = group_other(rows);
        assert_eq!(grouped.len(), 10);
        assert_eq!(grouped[9].label, "Other");
        assert!(grouped[9].is_other);
        assert_eq!(grouped[9].amount_base, 200);
        assert_eq!(grouped[9].details.len(), 2);
        assert_eq!(grouped[9].details[0].label, "Category 9");
    }

    #[test]
    fn generates_category_breakdown_with_valid_sql_spacing() {
        let path = std::env::temp_dir().join(format!(
            "ledgera_analytics_sql_{}_{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before unix epoch")
                .as_nanos()
        ));
        let path_text = path.to_string_lossy().into_owned();
        let connection = Connection::open(&path).expect("open test database");
        connection
            .execute_batch(include_str!("../../../../db/schema.sql"))
            .expect("create test schema");
        connection
            .execute(
                "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active)
                 VALUES ('Main Wallet', 'KZT', 0, 0, 1, 0, 1)",
                [],
            )
            .expect("insert wallet");
        connection
            .execute(
                "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency,
                 rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category, note)
                 VALUES ('expense', '2026-01-10', 1, 12.34, 1234, 'KZT', 1, '1', 12.34, 1234, 'Food', '')",
                [],
            )
            .expect("insert record");
        drop(connection);

        let snapshot = analytics_generate(
            &path_text,
            &AnalyticsFilters {
                period_start: "2026-01-01".to_owned(),
                period_end: "2026-01-31".to_owned(),
                wallet_id: None,
                category: String::new(),
                tag: String::new(),
                tag_mode: "or".to_owned(),
                totals_mode: "fixed".to_owned(),
                group_by_category: false,
                breakdown_mode: "category".to_owned(),
                pie_period: "all_time".to_owned(),
                daily_month: "2026-01".to_owned(),
                monthly_year: "2026".to_owned(),
            },
        )
        .expect("generate analytics snapshot");

        assert_eq!(snapshot.categories.len(), 1);
        assert_eq!(snapshot.categories[0].label, "Food");
        assert_eq!(snapshot.categories[0].amount_base, 1234);
        assert_eq!(snapshot.summary.year_expense, 1234);
        storage_clear_read_connection_cache();
        let connection = Connection::open(&path).expect("reopen test database");
        connection
            .execute(
                "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency,
                 rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category, note)
                 VALUES ('expense', '2026-01-11', 1, 1.00, 100, 'USD', 450, '450', 4.50, 450, 'Foreign', '')",
                [],
            )
            .expect("insert unsupported current-rate record");
        drop(connection);
        let partial = analytics_generate(
            &path_text,
            &AnalyticsFilters {
                totals_mode: "current".to_owned(),
                ..AnalyticsFilters {
                    period_start: "2026-01-01".to_owned(),
                    period_end: "2026-01-31".to_owned(),
                    wallet_id: None,
                    category: String::new(),
                    tag: String::new(),
                    tag_mode: "or".to_owned(),
                    totals_mode: "fixed".to_owned(),
                    group_by_category: false,
                    breakdown_mode: "category".to_owned(),
                    pie_period: "all_time".to_owned(),
                    daily_month: "2026-01".to_owned(),
                    monthly_year: "2026".to_owned(),
                }
            },
        )
        .expect("a currency without a rate does not stop the rest");
        assert_eq!(partial.missing_rates, ["USD"]);
        assert_eq!(partial.capital_missing_rates, ["USD"]);
        assert_eq!(partial.summary.net_worth_base, -1234);
        let rows = |row: &AnalyticsBreakdownRow| (row.label.clone(), row.amount_base, row.incomplete);
        assert_eq!(
            partial.categories.iter().map(rows).collect::<Vec<_>>(),
            [("Food".to_owned(), 1234, false), ("Foreign".to_owned(), 0, true)]
        );
        storage_clear_read_connection_cache();
        std::fs::remove_file(path).expect("remove test database");
    }

    #[test]
    fn an_opening_balance_without_a_rate_touches_only_the_capital() {
        let db_path = crate::test_support::wallet_series_test_db("analytics_opening_rate");
        crate::test_support::insert_series_wallet(&db_path, 2, "USD", 50.0, true);
        crate::test_support::insert_series_record(&db_path, 1, "expense", "2026-01-02", 3.0, "KZT");
        for totals_mode in ["fixed", "current"] {
            let snapshot = analytics_generate(
                &db_path,
                &AnalyticsFilters {
                    period_start: "2026-01-01".to_owned(),
                    period_end: "2026-01-31".to_owned(),
                    wallet_id: None,
                    category: String::new(),
                    tag: String::new(),
                    tag_mode: "or".to_owned(),
                    totals_mode: totals_mode.to_owned(),
                    group_by_category: false,
                    breakdown_mode: "category".to_owned(),
                    pie_period: "all_time".to_owned(),
                    daily_month: "2026-01".to_owned(),
                    monthly_year: "2026".to_owned(),
                },
            )
            .expect("generate analytics snapshot");
            assert!(snapshot.missing_rates.is_empty());
            assert_eq!(snapshot.capital_missing_rates, ["USD"]);
            assert_eq!(snapshot.summary.net_worth_base, -300);
            assert_eq!(snapshot.categories[0].amount_base, 300);
        }
        crate::test_support::remove_test_db(&db_path);
    }

    #[test]
    fn current_totals_round_the_sum_like_reports() {
        let db_path = crate::test_support::wallet_series_test_db("analytics_current_rounding");
        crate::test_support::insert_series_wallet(&db_path, 2, "USD", 0.0, true);
        crate::upsert_currency_rate(
            &db_path,
            &crate::CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "0.4".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .expect("save USD rate");
        for day in ["2026-01-02", "2026-01-03", "2026-01-04"] {
            crate::test_support::insert_series_record(&db_path, 2, "expense", day, 0.01, "USD");
        }

        let snapshot = analytics_generate(
            &db_path,
            &AnalyticsFilters {
                period_start: "2026-01-01".to_owned(),
                period_end: "2026-01-31".to_owned(),
                wallet_id: Some(2),
                category: String::new(),
                tag: String::new(),
                tag_mode: "or".to_owned(),
                totals_mode: "current".to_owned(),
                group_by_category: false,
                breakdown_mode: "category".to_owned(),
                pie_period: "all_time".to_owned(),
                daily_month: "2026-01".to_owned(),
                monthly_year: "2026".to_owned(),
            },
        )
        .expect("generate analytics snapshot");

        // Each expense is 0.004 KZT; the sum is 0.012 and rounds to 0.01 once, as reports do.
        assert_eq!(snapshot.categories[0].amount_base, 1);
        assert_eq!(snapshot.summary.year_expense, 1);
        let january = snapshot
            .monthly
            .iter()
            .find(|row| row.month == "2026-01")
            .expect("January row");
        assert_eq!(january.expenses_base, 1);
        assert!(snapshot.daily.iter().all(|row| row.expenses_base == 0));
        assert_eq!(snapshot.capital.last().map(|point| point.balance_base), Some(-1));

        crate::test_support::remove_test_db(&db_path);
    }

    #[test]
    fn capital_and_net_worth_convert_foreign_opening_balances() {
        let db_path = crate::test_support::wallet_series_test_db("analytics_foreign_opening");
        crate::test_support::insert_series_wallet(&db_path, 2, "USD", 100.0, true);
        crate::upsert_currency_rate(
            &db_path,
            &crate::CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .expect("save USD rate");
        crate::test_support::insert_series_record(&db_path, 2, "income", "2026-01-02", 1.0, "KZT");
        for totals_mode in ["fixed", "current"] {
            let snapshot = analytics_generate(
                &db_path,
                &AnalyticsFilters {
                    period_start: "2026-01-01".to_owned(),
                    period_end: "2026-01-31".to_owned(),
                    wallet_id: None,
                    category: String::new(),
                    tag: String::new(),
                    tag_mode: "or".to_owned(),
                    totals_mode: totals_mode.to_owned(),
                    group_by_category: false,
                    breakdown_mode: "category".to_owned(),
                    pie_period: "all_time".to_owned(),
                    daily_month: "2026-01".to_owned(),
                    monthly_year: "2026".to_owned(),
                },
            )
            .expect("generate analytics snapshot");
            // 100 USD at 500 and 1 KZT of income.
            assert_eq!(snapshot.summary.net_worth_base, 5_000_100);
            assert_eq!(
                snapshot.capital.last().map(|point| point.balance_base),
                Some(5_000_100)
            );
        }
        crate::test_support::remove_test_db(&db_path);
    }
}
