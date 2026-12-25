//! Reads the JSON backup of the Tkinter build (v2.6.x) as a native backup payload.
//!
//! That build writes either the bare sections or `{meta, data}` with a checksum over `data`.
//! It names notes `description`, keeps money as floats and flags as booleans, stores tag names
//! inside the records, and says nothing about the base currency. The result has the shape
//! `backup.rs` validates, so both kinds of file go through the same checks and the same insert.

use crate::{StorageResult, normalize_mandatory_note, normalize_tag_name, quantize_rate_text, to_minor_units};
use serde_json::{Map, Value as JsonValue, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

type Row = Map<String, JsonValue>;

const SYSTEM_WALLET_ID: i64 = 1;
/// What the Tkinter build falls back to when neither a wallet nor a record names a currency.
const FALLBACK_CURRENCY: &str = "KZT";

pub(crate) struct TkinterBackup {
    /// The backup sections in the native shape, without `format` and `version`.
    pub(crate) sections: Row,
    pub(crate) checksum: String,
}

/// `None` when the file is not a Tkinter backup.
pub(crate) fn read(payload: &JsonValue) -> StorageResult<Option<TkinterBackup>> {
    let Some(root) = payload.as_object() else {
        return Ok(None);
    };
    if root.contains_key("format") {
        return Ok(None);
    }
    let data = match (root.get("meta"), root.get("data")) {
        (None, None) => root,
        (Some(JsonValue::Object(meta)), Some(JsonValue::Object(data))) => {
            let expected = meta
                .get("checksum")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "Backup checksum is required".to_owned())?;
            if !expected.eq_ignore_ascii_case(&python_checksum(data)) {
                return Err("Backup checksum mismatch".to_owned());
            }
            data
        }
        _ => return Ok(None),
    };
    if !data.get("records").is_some_and(JsonValue::is_array) {
        return Ok(None);
    }
    Ok(Some(TkinterBackup {
        sections: native_sections(data)?,
        checksum: format!("sha256:{}", python_checksum(data)),
    }))
}

fn native_sections(data: &Row) -> StorageResult<Row> {
    let source_wallets = rows(data, "wallets")?;
    let source_records = rows(data, "records")?;
    let source_transfers = rows(data, "transfers")?;
    let source_mandatory = rows(data, "mandatory_expenses")?;
    let base_currency = base_currency(&source_wallets, &source_records);
    let base = BaseCurrency {
        confirmed: rates_confirm_base(
            &base_currency,
            source_records.iter().chain(&source_transfers).chain(&source_mandatory),
        ),
        code: &base_currency,
    };
    let debts = plain_rows(
        data,
        "debts",
        &[
            "id", "contact_name", "kind", "total_amount_minor", "remaining_amount_minor",
            "currency", "interest_rate", "status", "created_at", "closed_at",
        ],
    )?;
    let debt_ids = ids(&debts);

    let mut records = Vec::with_capacity(source_records.len());
    for (index, source) in source_records.iter().enumerate() {
        let label = format!("records row {}", index + 1);
        let mut row = pick(source, &["id", "type", "date", "category"]);
        row.insert("wallet_id".to_owned(), wallet_id(source));
        row.insert("transfer_id".to_owned(), optional_id(source, "transfer_id"));
        // SQLite clears the link when a debt goes; the JSON storage could keep it.
        let debt = optional_id(source, "related_debt_id");
        let debt = if debt.as_i64().is_some_and(|id| debt_ids.contains(&id)) {
            debt
        } else {
            JsonValue::Null
        };
        row.insert("related_debt_id".to_owned(), debt);
        insert_operation_money(&mut row, source, &base, &label)?;
        row.insert("note".to_owned(), json!(text(source, "description")));
        let period = text(source, "period").trim().to_lowercase();
        let period = if text(source, "type") != "mandatory_expense" {
            JsonValue::Null
        } else if period.is_empty() {
            json!("monthly")
        } else {
            json!(period)
        };
        row.insert("period".to_owned(), period);
        records.push(row);
    }
    let record_ids = ids(&records);

    let mut transfers = Vec::new();
    for (index, source) in source_transfers.iter().enumerate() {
        let mut row = pick(source, &["id", "from_wallet_id", "to_wallet_id", "date"]);
        let label = format!("transfers row {}", index + 1);
        insert_operation_money(&mut row, source, &base, &label)?;
        row.insert("note".to_owned(), json!(text(source, "description")));
        transfers.push(row);
    }
    if transfers.is_empty() {
        transfers = transfers_from_records(&records)?;
    }

    let mut mandatory = Vec::new();
    for (index, source) in source_mandatory.iter().enumerate() {
        let label = format!("mandatory_expenses row {}", index + 1);
        let mut row = pick(source, &["category"]);
        // Nothing refers to a template by id, and older files repeat them.
        row.insert("id".to_owned(), json!(index as i64 + 1));
        row.insert("wallet_id".to_owned(), wallet_id(source));
        insert_operation_money(&mut row, source, &base, &label)?;
        let note = normalize_mandatory_note(&text(source, "description"), &text(source, "category"));
        row.insert("note".to_owned(), json!(note));
        let period = text(source, "period").trim().to_lowercase();
        row.insert(
            "period".to_owned(),
            json!(if period.is_empty() { "monthly" } else { &period }),
        );
        // The Tkinter build pays a template by itself exactly when it has a date.
        let date = text(source, "date").trim().to_owned();
        row.insert("auto_pay".to_owned(), json!(i64::from(!date.is_empty())));
        row.insert("date".to_owned(), non_empty(date));
        mandatory.push(row);
    }

    let mut payments = plain_rows(
        data,
        "debt_payments",
        &[
            "id", "debt_id", "record_id", "operation_type", "principal_paid_minor",
            "is_write_off", "payment_date",
        ],
    )?;
    for payment in &mut payments {
        if !payment
            .get("record_id")
            .and_then(JsonValue::as_i64)
            .is_some_and(|id| record_ids.contains(&id))
        {
            payment.insert("record_id".to_owned(), JsonValue::Null);
        }
    }

    let (tags, record_tags) = tags(data, &source_records)?;
    let (snapshots, snapshot_values) = distribution_snapshots(data)?;
    let wallets = wallets(&source_wallets, data, &base_currency)?;
    let budgets = plain_rows(
        data,
        "budgets",
        &[
            "id", "category", "scope_type", "scope_value", "start_date", "end_date",
            "limit_base", "limit_base_minor", "limit_kzt", "limit_kzt_minor", "include_mandatory",
        ],
    )?;
    let asset_snapshots = plain_rows(
        data,
        "asset_snapshots",
        &["id", "asset_id", "snapshot_date", "value_minor", "currency", "note"],
    )?;

    let mut sections = Map::new();
    sections.insert("base_currency".to_owned(), json!(base_currency));
    for (table, rows) in [
        ("wallets", wallets),
        ("records", records),
        ("tags", tags),
        ("record_tags", record_tags),
        ("transfers", transfers),
        ("mandatory_expenses", mandatory),
        ("debts", debts),
        ("debt_payments", payments),
        (
            "assets",
            described_rows(data, "assets", &["id", "name", "category", "currency", "is_active", "created_at"])?,
        ),
        ("asset_snapshots", asset_snapshots),
        (
            "goals",
            described_rows(
                data,
                "goals",
                &[
                    "id", "title", "target_amount_minor", "currency", "target_date",
                    "is_completed", "created_at",
                ],
            )?,
        ),
        ("budgets", budgets),
        (
            "distribution_items",
            plain_rows(
                data,
                "distribution_items",
                &["id", "name", "group_name", "sort_order", "pct", "pct_minor", "is_active"],
            )?,
        ),
        (
            "distribution_subitems",
            plain_rows(
                data,
                "distribution_subitems",
                &["id", "item_id", "name", "sort_order", "pct", "pct_minor", "is_active"],
            )?,
        ),
        ("distribution_snapshots", snapshots),
        ("distribution_snapshot_values", snapshot_values),
    ] {
        sections.insert(
            table.to_owned(),
            JsonValue::Array(rows.into_iter().map(JsonValue::Object).collect()),
        );
    }
    Ok(sections)
}

fn rows<'a>(data: &'a Row, section: &str) -> StorageResult<Vec<&'a Row>> {
    let Some(value) = data.get(section).filter(|value| !value.is_null()) else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .ok_or_else(|| format!("Backup section '{section}' must be an array"))?
        .iter()
        .enumerate()
        .map(|(index, row)| {
            row.as_object()
                .ok_or_else(|| format!("{section} row {} must be an object", index + 1))
        })
        .collect()
}

/// Copies the named fields; flags become 0/1, as SQLite keeps them.
fn pick(source: &Row, fields: &[&str]) -> Row {
    fields
        .iter()
        .filter_map(|field| {
            let value = match source.get(*field)? {
                JsonValue::Bool(flag) => json!(i64::from(*flag)),
                value => value.clone(),
            };
            Some(((*field).to_owned(), value))
        })
        .collect()
}

fn plain_rows(data: &Row, section: &str, fields: &[&str]) -> StorageResult<Vec<Row>> {
    Ok(rows(data, section)?
        .into_iter()
        .map(|source| pick(source, fields))
        .collect())
}

fn described_rows(data: &Row, section: &str, fields: &[&str]) -> StorageResult<Vec<Row>> {
    Ok(rows(data, section)?
        .into_iter()
        .map(|source| {
            let mut row = pick(source, fields);
            row.insert("note".to_owned(), json!(text(source, "description")));
            row
        })
        .collect())
}

fn ids(rows: &[Row]) -> HashSet<i64> {
    rows.iter()
        .filter_map(|row| row.get("id")?.as_i64())
        .collect()
}

fn text(source: &Row, field: &str) -> String {
    source
        .get(field)
        .and_then(JsonValue::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn non_empty(value: String) -> JsonValue {
    if value.is_empty() { JsonValue::Null } else { json!(value) }
}

fn currency(source: &Row) -> Option<String> {
    let code = text(source, "currency").trim().to_uppercase();
    (!code.is_empty()).then_some(code)
}

fn wallet_id(source: &Row) -> JsonValue {
    source
        .get("wallet_id")
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or_else(|| json!(SYSTEM_WALLET_ID))
}

fn optional_id(source: &Row, field: &str) -> JsonValue {
    match source.get(field) {
        Some(value) if value.as_i64() != Some(0) && value.as_str() != Some("") => value.clone(),
        _ => JsonValue::Null,
    }
}

/// The number as written in the file, for the decimal parsers.
fn number_text(source: &Row, field: &str) -> Option<String> {
    match source.get(field)? {
        JsonValue::Number(number) => Some(match number.as_f64() {
            Some(value) if number.is_f64() => value.to_string(),
            _ => number.to_string(),
        }),
        JsonValue::String(value) if !value.trim().is_empty() => Some(value.trim().to_owned()),
        _ => None,
    }
}

fn insert_money(row: &mut Row, field: &str, text: &str, label: &str) -> StorageResult<()> {
    let minor = to_minor_units(text).map_err(|error| format!("{label} column '{field}': {error}"))?;
    row.insert(field.to_owned(), json!(minor as f64 / 100.0));
    row.insert(format!("{field}_minor"), json!(minor));
    Ok(())
}

/// The currency taken as the base, which the file does not name.
struct BaseCurrency<'a> {
    code: &'a str,
    /// The rates of the operations agree with it, see `rates_confirm_base`.
    confirmed: bool,
}

/// Amount, currency, rate and base amount of a record, a transfer or a template.
///
/// Changing the amount of a template in the Tkinter build sets `amount_base` and the rate but
/// leaves `amount_original`, in the base currency too, and payments copy all three from the
/// template. That build counts and shows `amount_base`, so it is the amount of such a row.
fn insert_operation_money(
    row: &mut Row,
    source: &Row,
    base: &BaseCurrency,
    label: &str,
) -> StorageResult<()> {
    let required = |field: &str| {
        number_text(source, field).ok_or_else(|| format!("{label} is missing '{field}'"))
    };
    let mut original = required("amount_original")?;
    let amount_base = number_text(source, "amount_base")
        .or_else(|| number_text(source, "amount_kzt"))
        .ok_or_else(|| format!("{label} is missing 'amount_base'"))?;
    let mut rate_text = quantize_rate_text(&required("rate_at_operation")?)
        .map_err(|error| format!("{label} column 'rate_at_operation': {error}"))?;
    let mut rate = rate_text
        .parse::<f64>()
        .ok()
        .filter(|rate| *rate > 0.0)
        .ok_or_else(|| format!("{label} column 'rate_at_operation' must be positive"))?;
    let code = currency(source).unwrap_or_else(|| base.code.to_owned());
    if code == base.code && rate != 1.0 {
        // Were the guess wrong, every amount would be read in the wrong currency.
        if !base.confirmed {
            return Err(format!(
                "{label}: rate of {code} is not 1, so the base currency of this backup is unclear"
            ));
        }
        original.clone_from(&amount_base);
        rate = 1.0;
        rate_text = quantize_rate_text("1")?;
    }
    insert_money(row, "amount_original", &original, label)?;
    insert_money(row, "amount_base", &amount_base, label)?;
    row.insert("currency".to_owned(), json!(code));
    row.insert("rate_at_operation".to_owned(), json!(rate));
    row.insert("rate_at_operation_text".to_owned(), json!(rate_text));
    Ok(())
}

/// The system wallet is created in the base currency, so it tells the base currency.
fn base_currency(wallets: &[&Row], records: &[&Row]) -> String {
    wallets
        .iter()
        .find(|wallet| {
            wallet.get("id").and_then(JsonValue::as_i64) == Some(SYSTEM_WALLET_ID)
                || wallet.get("system").and_then(JsonValue::as_bool) == Some(true)
        })
        .and_then(|wallet| currency(wallet))
        .or_else(|| records.iter().find_map(|record| currency(record)))
        .unwrap_or_else(|| FALLBACK_CURRENCY.to_owned())
}

/// Operations in the base currency have a rate of 1, apart from edited templates and their
/// payments. So the supposed base is right when more operations have that rate in it than in
/// any other currency: were another currency the base, the rate of 1 would be on that side.
fn rates_confirm_base<'a>(
    base_currency: &str,
    operations: impl Iterator<Item = &'a &'a Row>,
) -> bool {
    let (base, other) = operations_at_rate_one(
        base_currency,
        operations.filter_map(|operation| {
            let rate = number_text(operation, "rate_at_operation")?.parse().ok()?;
            Some((currency(operation)?, rate))
        }),
    );
    base > other
}

/// How many operations have a rate of 1: in the base currency, and in the other currency that
/// has the most of them.
pub(crate) fn operations_at_rate_one(
    base_currency: &str,
    operations: impl Iterator<Item = (String, f64)>,
) -> (usize, usize) {
    let mut at_one: HashMap<String, usize> = HashMap::new();
    for (code, rate) in operations {
        if rate == 1.0 {
            *at_one.entry(code).or_default() += 1;
        }
    }
    let base = at_one.remove(base_currency).unwrap_or(0);
    (base, at_one.into_values().max().unwrap_or(0))
}

fn wallets(source: &[&Row], data: &Row, base_currency: &str) -> StorageResult<Vec<Row>> {
    let mut result = Vec::with_capacity(source.len() + 1);
    for (index, wallet) in source.iter().enumerate() {
        let mut row = pick(wallet, &["id", "name", "allow_negative", "is_active"]);
        let is_system = wallet
            .get("system")
            .and_then(JsonValue::as_bool)
            .unwrap_or_else(|| wallet.get("id").and_then(JsonValue::as_i64) == Some(SYSTEM_WALLET_ID));
        row.insert("system".to_owned(), json!(i64::from(is_system)));
        let code = currency(wallet).unwrap_or_else(|| base_currency.to_owned());
        row.insert("currency".to_owned(), json!(code));
        let balance = number_text(wallet, "initial_balance").unwrap_or_else(|| "0".to_owned());
        insert_money(&mut row, "initial_balance", &balance, &format!("wallets row {}", index + 1))?;
        result.push(row);
    }
    // Files from before wallets keep one opening balance for the whole ledger.
    let known = ids(&result);
    if !known.contains(&SYSTEM_WALLET_ID)
        && !result.iter().any(|row| row["system"] == json!(1))
    {
        let mut row = Map::new();
        row.insert("id".to_owned(), json!(SYSTEM_WALLET_ID));
        row.insert("name".to_owned(), json!("Main wallet"));
        row.insert("currency".to_owned(), json!(base_currency));
        row.insert("system".to_owned(), json!(1));
        let balance = if source.is_empty() { number_text(data, "initial_balance") } else { None };
        insert_money(
            &mut row,
            "initial_balance",
            balance.as_deref().unwrap_or("0"),
            "initial_balance",
        )?;
        result.insert(0, row);
    }
    Ok(result)
}

/// Files without a `transfers` section still link the two records of a transfer.
fn transfers_from_records(records: &[Row]) -> StorageResult<Vec<Row>> {
    let mut legs: BTreeMap<i64, (Vec<&Row>, Vec<&Row>)> = BTreeMap::new();
    for record in records {
        let Some(id) = record["transfer_id"].as_i64() else {
            continue;
        };
        let pair = legs.entry(id).or_default();
        if record.get("type").and_then(JsonValue::as_str) == Some("income") {
            pair.1.push(record);
        } else {
            pair.0.push(record);
        }
    }
    legs.into_iter()
        .map(|(id, (expenses, incomes))| {
            let ([expense], [income]) = (expenses.as_slice(), incomes.as_slice()) else {
                return Err(format!("Transfer {id} must have one expense and one income record"));
            };
            let mut row = pick(
                expense,
                &[
                    "date", "amount_original", "amount_original_minor", "currency",
                    "rate_at_operation", "rate_at_operation_text", "amount_base",
                    "amount_base_minor", "note",
                ],
            );
            row.insert("id".to_owned(), json!(id));
            row.insert("from_wallet_id".to_owned(), expense["wallet_id"].clone());
            row.insert("to_wallet_id".to_owned(), income["wallet_id"].clone());
            Ok(row)
        })
        .collect()
}

/// Tags and their links. Files from before the `tags` section only name tags in the records.
fn tags(data: &Row, records: &[&Row]) -> StorageResult<(Vec<Row>, Vec<Row>)> {
    let mut tags = Vec::new();
    // Names that differ only in case or punctuation are one tag here.
    let mut id_by_name: HashMap<String, i64> = HashMap::new();
    let mut id_map: HashMap<i64, i64> = HashMap::new();
    let mut next_id = 1;
    for source in rows(data, "tags")? {
        let name = normalize_tag_name(&text(source, "name"));
        let Some(id) = source.get("id").and_then(JsonValue::as_i64).filter(|_| !name.is_empty()) else {
            continue;
        };
        next_id = next_id.max(id + 1);
        let kept = *id_by_name.entry(name.clone()).or_insert(id);
        id_map.insert(id, kept);
        if kept == id {
            let mut row = pick(source, &["id", "color", "usage_count", "last_used_at"]);
            row.insert("name".to_owned(), json!(name));
            tags.push(row);
        }
    }
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    let mut link = |record_id: i64, tag_id: i64| {
        if seen.insert((record_id, tag_id)) {
            let mut row = Map::new();
            row.insert("record_id".to_owned(), json!(record_id));
            row.insert("tag_id".to_owned(), json!(tag_id));
            links.push(row);
        }
    };
    for source in rows(data, "record_tags")? {
        let id = |field: &str| source.get(field).and_then(JsonValue::as_i64);
        if let (Some(record_id), Some(tag_id)) = (id("record_id"), id("tag_id"))
            && let Some(tag_id) = id_map.get(&tag_id)
        {
            link(record_id, *tag_id);
        }
    }
    for record in records {
        let Some(record_id) = record.get("id").and_then(JsonValue::as_i64) else {
            continue;
        };
        let names = record.get("tags").and_then(JsonValue::as_array);
        for name in names.into_iter().flatten().filter_map(JsonValue::as_str) {
            let name = normalize_tag_name(name);
            if name.is_empty() {
                continue;
            }
            let tag_id = *id_by_name.entry(name.clone()).or_insert_with(|| {
                let id = next_id;
                next_id += 1;
                let mut row = Map::new();
                row.insert("id".to_owned(), json!(id));
                row.insert("name".to_owned(), json!(name));
                tags.push(row);
                id
            });
            link(record_id, tag_id);
        }
    }
    Ok((tags, links))
}

fn distribution_snapshots(data: &Row) -> StorageResult<(Vec<Row>, Vec<Row>)> {
    let mut snapshots = Vec::new();
    let mut values = Vec::new();
    for source in rows(data, "distribution_snapshots")? {
        snapshots.push(pick(source, &["month", "is_negative", "auto_fixed"]));
        let month = text(source, "month");
        let cell = |section: &str, key: &str| {
            source
                .get(section)
                .and_then(|cells| cells.get(key))
                .and_then(JsonValue::as_str)
                .map(str::to_owned)
        };
        let columns = source.get("column_order").and_then(JsonValue::as_array);
        for (order, key) in columns.into_iter().flatten().filter_map(JsonValue::as_str).enumerate() {
            let mut row = Map::new();
            row.insert("snapshot_month".to_owned(), json!(month));
            row.insert("column_key".to_owned(), json!(key));
            let label = cell("headings_by_column", key).unwrap_or_else(|| key.to_owned());
            row.insert("column_label".to_owned(), json!(label));
            row.insert("column_order".to_owned(), json!(order as i64));
            let value = cell("values_by_column", key).unwrap_or_default();
            row.insert("value_text".to_owned(), json!(value));
            values.push(row);
        }
    }
    Ok((snapshots, values))
}

/// SHA-256 over `json.dumps(data, sort_keys=True, ensure_ascii=False, separators=(",", ":"))`.
fn python_checksum(data: &Row) -> String {
    let mut text = String::new();
    write_object(data, &mut text);
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write_object(object: &Row, out: &mut String) {
    let mut keys: Vec<_> = object.keys().collect();
    keys.sort();
    out.push('{');
    for (index, key) in keys.into_iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&json!(key).to_string());
        out.push(':');
        write_python_json(&object[key], out);
    }
    out.push('}');
}

fn write_python_json(value: &JsonValue, out: &mut String) {
    match value {
        JsonValue::Object(object) => write_object(object, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_python_json(item, out);
            }
            out.push(']');
        }
        JsonValue::Number(number) if number.is_f64() => {
            out.push_str(&python_float(number.as_f64().unwrap_or_default()));
        }
        // Escapes match Python's: only quotes, backslashes and control characters.
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// `repr(float)`: the shortest digits, with an exponent below 1e-4 and from 1e16 on.
fn python_float(value: f64) -> String {
    let scientific = format!("{value:e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if (-4..16).contains(&exponent) {
        return format!("{value:?}");
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use crate::{
        CurrencyRatePayload, export_full_backup_json, import_full_backup_json,
        preview_full_backup_json, upsert_currency_rate,
    };
    use rusqlite::Connection;
    use std::fs;
    use std::path::Path;

    /// Written by `utils.backup_utils.export_full_backup_to_json` of the Tkinter build.
    const SNAPSHOT: &str = include_str!("../testdata/tkinter_backup.json");

    fn empty_ledger(base_currency: &str) -> String {
        let path = temp_test_path("ledgera_tkinter_restore", "db").to_string_lossy().into_owned();
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../../../../db/schema.sql")).unwrap();
        crate::ensure_currency_refresh_schema(&conn).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('base_currency', ?1)",
            [base_currency],
        )
        .unwrap();
        drop(conn);
        upsert_currency_rate(
            &path,
            &CurrencyRatePayload {
                base_currency: base_currency.to_owned(),
                currency: "EUR".to_owned(),
                rate: "2".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        path
    }

    fn write_json(payload: &JsonValue) -> String {
        let path = temp_test_path("ledgera_tkinter_backup", "json");
        fs::write(&path, payload.to_string()).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn query<T: rusqlite::types::FromSql>(db_path: &str, sql: &str) -> T {
        Connection::open(db_path)
            .unwrap()
            .query_row(sql, [], |row| row.get(0))
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
    }

    fn snapshot() -> JsonValue {
        serde_json::from_str(SNAPSHOT).unwrap()
    }

    fn data() -> JsonValue {
        snapshot()["data"].clone()
    }

    #[test]
    fn restores_a_tkinter_snapshot_without_losses() {
        let db_path = empty_ledger("KZT");
        let path = write_json(&snapshot());

        let preview = preview_full_backup_json(&db_path, &path).unwrap();
        let result = import_full_backup_json(&db_path, &path).unwrap();
        assert_eq!(preview.imported_rows, result.imported_rows);
        assert_eq!(
            (result.budget_rows, result.asset_rows, result.asset_snapshot_rows, result.goal_rows),
            (1, 1, 1, 1)
        );
        assert_eq!(
            result.checksum,
            format!("sha256:{}", snapshot()["meta"]["checksum"].as_str().unwrap())
        );

        for (sql, expected) in [
            ("SELECT COUNT(*) FROM records", 10),
            ("SELECT amount_original_minor FROM records WHERE id = 1", 150010),
            ("SELECT amount_base_minor FROM records WHERE id = 2", 632235),
            ("SELECT COUNT(*) FROM records WHERE transfer_id = 1", 2),
            ("SELECT COUNT(*) FROM records WHERE related_debt_id = 1", 2),
            ("SELECT initial_balance_minor FROM wallets WHERE id = 1 AND system = 1", 500055),
            ("SELECT allow_negative FROM wallets WHERE id = 2", 1),
            ("SELECT COUNT(*) FROM transfers WHERE amount_base_minor IN (30000, 500000)", 2),
            ("SELECT COUNT(*) FROM record_tags WHERE record_id = 1", 2),
            ("SELECT id FROM tags WHERE name = 'работа' AND color = '#2acbb9'", 4),
            ("SELECT usage_count FROM tags WHERE name = 'дом'", 1),
            ("SELECT auto_pay FROM mandatory_expenses WHERE date = '2026-02-01'", 1),
            ("SELECT auto_pay FROM mandatory_expenses WHERE date IS NULL AND period = 'weekly'", 0),
            ("SELECT remaining_amount_minor FROM debts", 50000),
            ("SELECT record_id FROM debt_payments WHERE operation_type = 'debt_repay'", 8),
            ("SELECT is_write_off FROM debt_payments WHERE record_id IS NULL", 1),
            ("SELECT include_mandatory FROM budgets WHERE scope_value = 'Food'", 1),
            ("SELECT auto_fixed FROM distribution_snapshots WHERE month = '2026-01'", 1),
            ("SELECT column_order FROM distribution_snapshot_values WHERE column_key = 'net_income'", 1),
        ] {
            assert_eq!(query::<i64>(&db_path, sql), expected, "{sql}");
        }
        for (sql, expected) in [
            ("SELECT note FROM records WHERE id = 1", "Аванс \"январь\"\nвторая строка"),
            ("SELECT rate_at_operation_text FROM records WHERE id = 2", "512.345678"),
            ("SELECT note FROM records WHERE id = 5", "[transfer:1]"),
            ("SELECT period FROM records WHERE id = 6", "monthly"),
            ("SELECT note FROM transfers WHERE id = 1", "To card"),
            ("SELECT note FROM mandatory_expenses WHERE id = 2", "Mobile"),
            ("SELECT note FROM assets", "Main"),
            ("SELECT note FROM asset_snapshots", "jan"),
            ("SELECT note FROM goals", "Red"),
            ("SELECT value_text FROM distribution_snapshot_values WHERE column_key = 'net_income'", "1 000.00"),
            ("SELECT value FROM schema_meta WHERE key = 'base_currency'", "KZT"),
            // The file has no rates, and the base currency did not change.
            ("SELECT currency FROM currency_rates", "EUR"),
        ] {
            assert_eq!(query::<String>(&db_path, sql), expected, "{sql}");
        }
        assert_eq!(query::<i64>(&db_path, "SELECT COUNT(*) FROM pragma_foreign_key_check"), 0);

        // What came from Tkinter goes on as a native backup.
        let native = temp_test_path("ledgera_native_backup", "json");
        export_full_backup_json(&db_path, native.to_str().unwrap()).unwrap();
        import_full_backup_json(&db_path, native.to_str().unwrap()).unwrap();
        assert_eq!(query::<i64>(&db_path, "SELECT COUNT(*) FROM records"), 10);

        fs::remove_file(native).ok();
        fs::remove_file(Path::new(&path)).ok();
        remove_test_db(&db_path);
    }

    #[test]
    fn restores_a_bare_payload_and_drops_rates_of_another_base() {
        let db_path = empty_ledger("USD");
        let path = write_json(&data());
        import_full_backup_json(&db_path, &path).unwrap();
        assert_eq!(query::<i64>(&db_path, "SELECT COUNT(*) FROM records"), 10);
        assert_eq!(
            query::<String>(&db_path, "SELECT value FROM schema_meta WHERE key = 'base_currency'"),
            "KZT"
        );
        assert_eq!(query::<i64>(&db_path, "SELECT COUNT(*) FROM currency_rates"), 0);
        fs::remove_file(Path::new(&path)).ok();
        remove_test_db(&db_path);
    }

    #[test]
    fn restores_an_older_file_without_wallets_transfers_and_tags() {
        let db_path = empty_ledger("KZT");
        let mut payload = data();
        let object = payload.as_object_mut().unwrap();
        for section in ["wallets", "transfers", "tags", "record_tags"] {
            object.remove(section);
        }
        object.insert("initial_balance".to_owned(), json!(42.5));
        for record in object["records"].as_array_mut().unwrap() {
            // Such a file has one wallet, so no transfer either.
            record["wallet_id"] = json!(1);
            record["transfer_id"] = JsonValue::Null;
            let base = record.as_object_mut().unwrap().remove("amount_base").unwrap();
            record["amount_kzt"] = base;
        }
        let path = write_json(&payload);
        import_full_backup_json(&db_path, &path).unwrap();
        assert_eq!(
            query::<i64>(&db_path, "SELECT initial_balance_minor FROM wallets WHERE system = 1"),
            4250
        );
        assert_eq!(query::<i64>(&db_path, "SELECT COUNT(*) FROM record_tags"), 2);
        assert_eq!(query::<i64>(&db_path, "SELECT amount_base_minor FROM records WHERE id = 2"), 632235);
        fs::remove_file(Path::new(&path)).ok();
        remove_test_db(&db_path);
    }

    #[test]
    fn builds_transfers_from_linked_records() {
        let mut payload = data();
        payload["transfers"] = json!([]);
        let sections = read(&payload).unwrap().unwrap().sections;
        let transfers = sections["transfers"].as_array().unwrap();
        assert_eq!(transfers.len(), 2);
        assert_eq!(
            (&transfers[1]["from_wallet_id"], &transfers[1]["to_wallet_id"], &transfers[1]["amount_base_minor"]),
            (&json!(2), &json!(1), &json!(500000))
        );
        payload["records"].as_array_mut().unwrap().remove(3);
        assert!(read(&payload).err().unwrap().contains("Transfer 1"));
    }

    #[test]
    fn rejects_a_changed_snapshot_an_unclear_base_and_other_files() {
        let db_path = empty_ledger("KZT");
        let mut changed = snapshot();
        changed["data"]["records"][0]["amount_base"] = json!(1500.2);
        let mut unclear = data();
        unclear["wallets"][0]["currency"] = json!("USD");
        for (payload, message) in [
            (changed, "checksum mismatch"),
            (unclear, "base currency of this backup is unclear"),
            (json!({"something": []}), "Unsupported backup format"),
            (json!({"meta": {}, "data": {"records": []}}), "checksum is required"),
        ] {
            let path = write_json(&payload);
            for error in [
                preview_full_backup_json(&db_path, &path).unwrap_err(),
                import_full_backup_json(&db_path, &path).unwrap_err(),
            ] {
                assert!(error.contains(message), "{error}");
            }
            fs::remove_file(Path::new(&path)).ok();
        }
        remove_test_db(&db_path);
    }

    /// Tkinter changes the base amount and the rate of a template but not its original amount,
    /// and every payment made from the template copies all three.
    fn with_edited_template(mut payload: JsonValue) -> JsonValue {
        for pointer in ["/records/5", "/mandatory_expenses/0"] {
            let row = payload.pointer_mut(pointer).unwrap();
            assert_eq!((&row["amount_original"], &row["currency"]), (&json!(100.0), &json!("KZT")));
            row["amount_base"] = json!(150.0);
            row["rate_at_operation"] = json!(1.5);
        }
        payload
    }

    #[test]
    fn takes_the_base_amount_of_an_edited_template_and_its_payments() {
        let db_path = empty_ledger("KZT");
        let path = write_json(&with_edited_template(data()));
        preview_full_backup_json(&db_path, &path).unwrap();
        import_full_backup_json(&db_path, &path).unwrap();
        for table in ["records WHERE id = 6", "mandatory_expenses WHERE id = 1"] {
            assert_eq!(
                query::<String>(
                    &db_path,
                    &format!(
                        "SELECT amount_original || ' ' || amount_original_minor || ' ' || currency
                         || ' ' || rate_at_operation || ' ' || rate_at_operation_text
                         || ' ' || amount_base || ' ' || amount_base_minor FROM {table}"
                    ),
                ),
                "150.0 15000 KZT 1.0 1.000000 150.0 15000",
                "{table}"
            );
        }
        // Operations in another currency keep their own amount and rate.
        assert_eq!(query::<i64>(&db_path, "SELECT amount_original_minor FROM records WHERE id = 2"), 1234);
        assert_eq!(
            query::<String>(&db_path, "SELECT rate_at_operation_text FROM records WHERE id = 2"),
            "512.345678"
        );
        fs::remove_file(Path::new(&path)).ok();
        remove_test_db(&db_path);
    }

    #[test]
    fn rejects_an_edited_template_when_the_other_operations_do_not_confirm_the_base() {
        let error = |payload: &JsonValue| read(payload).err().unwrap();
        // Nothing but the edited rows is in the supposed base currency.
        let mut alone = with_edited_template(data());
        alone["transfers"] = json!([]);
        for (section, kept) in [("records", 5), ("mandatory_expenses", 0)] {
            let row = alone[section][kept].clone();
            alone[section] = json!([row]);
        }
        assert!(error(&alone).contains("records row 1: rate of KZT is not 1"), "{}", error(&alone));

        // Another currency has a rate of 1 just as often.
        let mut disputed = with_edited_template(data());
        for section in ["records", "transfers", "mandatory_expenses"] {
            for row in disputed[section].as_array_mut().unwrap() {
                if row["currency"] == json!("USD") {
                    row["rate_at_operation"] = json!(1.0);
                    continue;
                }
                if row["rate_at_operation"] == json!(1.0) && row["category"] != json!("Phone") {
                    row["currency"] = json!("EUR");
                }
            }
        }
        assert!(error(&disputed).contains("base currency of this backup is unclear"));
    }

    #[test]
    fn writes_floats_like_python() {
        for (value, expected) in [
            (1.0, "1.0"), (0.1, "0.1"), (-2.5, "-2.5"), (0.0001, "0.0001"), (0.00001, "1e-05"),
            (1.5e-7, "1.5e-07"), (1e15, "1000000000000000.0"), (1e16, "1e+16"), (1.25e100, "1.25e+100"),
            (0.0, "0.0"), (512.345678, "512.345678"),
        ] {
            assert_eq!(python_float(value), expected);
        }
    }
}
