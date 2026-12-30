use crate::refusal::{NEWER_BACKUP, damaged_backup, unreadable_file, unsaved_file};
use crate::tkinter_backup::{self, TkinterBackup};
use crate::write_unit::{self, Setup};
use crate::{
    StorageResult, base_currency_code_in_conn, export_temp_path, normalize_tag_name,
    refresh_tag_metrics_in_tx, replace_export_file, sqlite_err,
};
use rusqlite::{Connection, OptionalExtension, Transaction, types::Value};
use serde_json::{Map, Number, Value as JsonValue};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const BACKUP_FORMAT: &str = "ledgera.full_backup";
const BACKUP_VERSION: i64 = 7;
pub(crate) const MAX_BACKUP_BYTES: u64 = 50 * 1024 * 1024;

const BACKUP_TABLES: &[&str] = &[
    "wallets",
    "records",
    "tags",
    "record_tags",
    "transfers",
    "mandatory_expenses",
    "debts",
    "debt_payments",
    "assets",
    "asset_snapshots",
    "goals",
    "budgets",
    "distribution_items",
    "distribution_subitems",
    "distribution_snapshots",
    "distribution_snapshot_values",
    "currency_rates",
    "currency_provider_definitions",
    "currency_provider_settings",
    "currency_builtin_provider_settings",
    "currency_rate_snapshots",
    "currency_refresh_runs",
];

const DISTRIBUTION_RESULT_TABLES: &[&str] = &[
    "distribution_items",
    "distribution_subitems",
    "distribution_snapshots",
];

fn backup_section_count(object: &Map<String, JsonValue>, table: &str) -> i64 {
    object
        .get(table)
        .and_then(JsonValue::as_array)
        .map_or(0, |rows| rows.len() as i64)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FullBackupResult {
    pub path: String,
    pub imported_rows: i64,
    pub budget_rows: i64,
    pub distribution_rows: i64,
    pub asset_rows: i64,
    pub asset_snapshot_rows: i64,
    pub goal_rows: i64,
    pub currency_rate_rows: i64,
    pub checksum: String,
}

fn table_exists(conn: &Connection, table: &str) -> StorageResult<bool> {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?",
        [table],
        |_| Ok(()),
    )
    .optional()
    .map_err(sqlite_err)
    .map(|value| value.is_some())
}

fn table_columns(conn: &Connection, table: &str) -> StorageResult<Vec<String>> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

#[derive(Debug, Clone)]
struct TableColumn {
    name: String,
    declared_type: String,
    not_null: bool,
    has_default: bool,
    is_primary_key: bool,
}

fn table_schema(conn: &Connection, table: &str) -> StorageResult<Vec<TableColumn>> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(TableColumn {
                name: row.get(1)?,
                declared_type: row.get::<_, String>(2)?.to_ascii_uppercase(),
                not_null: row.get::<_, i64>(3)? != 0,
                has_default: row.get::<_, Option<String>>(4)?.is_some(),
                is_primary_key: row.get::<_, i64>(5)? != 0,
            })
        })
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

fn sql_value_to_json(value: rusqlite::types::ValueRef<'_>) -> JsonValue {
    match value {
        rusqlite::types::ValueRef::Null => JsonValue::Null,
        rusqlite::types::ValueRef::Integer(value) => JsonValue::Number(value.into()),
        rusqlite::types::ValueRef::Real(value) => Number::from_f64(value)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        rusqlite::types::ValueRef::Text(value) => {
            JsonValue::String(String::from_utf8_lossy(value).into_owned())
        }
        rusqlite::types::ValueRef::Blob(value) => {
            JsonValue::String(format!("{BLOB_HEX_PREFIX}{}", hex_encode(value)))
        }
    }
}

/// BLOB values travel as `hex:<lowercase hex>`. Backups written before this
/// fix said `base64:` but held the same hex; both are decoded on restore.
const BLOB_HEX_PREFIX: &str = "hex:";
const LEGACY_BLOB_PREFIX: &str = "base64:";

fn hex_encode(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn decode_blob_text(text: &str) -> Option<Vec<u8>> {
    let hex = text
        .strip_prefix(BLOB_HEX_PREFIX)
        .or_else(|| text.strip_prefix(LEGACY_BLOB_PREFIX))?;
    if hex.len() % 2 != 0 {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(hex.get(index..index + 2)?, 16).ok())
        .collect()
}

fn read_table(conn: &Connection, table: &str) -> StorageResult<Vec<JsonValue>> {
    if !table_exists(conn, table)? {
        return Ok(Vec::new());
    }
    // Sync metadata (uuid, HLC, ...) is device-local identity, not ledger
    // content: backups keep the v2.6 format and restore into any database.
    // A table outside sync may have an ordinary column of the same name.
    let synced = crate::sync_metadata::SYNCED_TABLES.contains(&table);
    let columns: Vec<String> = table_columns(conn, table)?
        .into_iter()
        .filter(|column| !(synced && crate::sync_metadata::is_sync_column(column)))
        // Where a template starts asking means nothing without the decisions.
        .filter(|column| column.as_str() != "confirm_from")
        .collect();
    let select = columns.join(", ");
    let mut stmt = conn
        .prepare(&format!("SELECT {select} FROM {table}"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            let mut object = Map::new();
            for (index, column) in columns.iter().enumerate() {
                object.insert(column.clone(), sql_value_to_json(row.get_ref(index)?));
            }
            Ok(JsonValue::Object(object))
        })
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

fn load_json(content: &[u8]) -> StorageResult<JsonValue> {
    serde_json::from_slice(content).map_err(|error| format!("Invalid backup JSON: {error}"))
}

fn sections(payload: &JsonValue) -> StorageResult<&Map<String, JsonValue>> {
    let object = payload
        .as_object()
        .ok_or_else(|| "Backup root must be a JSON object".to_owned())?;
    if object.get("format").and_then(JsonValue::as_str) != Some(BACKUP_FORMAT) {
        return Err("Unsupported backup format".to_owned());
    }
    let version = object.get("version").and_then(JsonValue::as_i64);
    if version.is_some_and(|version| version > BACKUP_VERSION) {
        return Err(NEWER_BACKUP.to_owned());
    }
    if !matches!(
        version,
        Some(1)
            | Some(2)
            | Some(3)
            | Some(4)
            | Some(5)
            | Some(6)
            | Some(BACKUP_VERSION)
    ) {
        return Err("Unsupported backup version".to_owned());
    }
    Ok(object)
}

fn payload_checksum(payload: &JsonValue) -> StorageResult<String> {
    let mut object = payload
        .as_object()
        .cloned()
        .ok_or_else(|| "Backup root must be a JSON object".to_owned())?;
    object.remove("checksum");
    let canonical = serde_json::to_vec(&JsonValue::Object(object))
        .map_err(|error| format!("Cannot canonicalize backup: {error}"))?;
    let digest = Sha256::digest(canonical);
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn verify_checksum(payload: &JsonValue) -> StorageResult<String> {
    let object = sections(payload)?;
    let Some(value) = object.get("checksum").and_then(JsonValue::as_str) else {
        return Err("Backup checksum is required".to_owned());
    };
    let actual = payload_checksum(payload)?;
    let expected = value.strip_prefix("sha256:").unwrap_or(value);
    if expected.len() != 64
        || !expected
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Err("Invalid backup checksum format".to_owned());
    }
    if !expected.eq_ignore_ascii_case(&actual) {
        return Err("Backup checksum mismatch".to_owned());
    }
    Ok(format!("sha256:{actual}"))
}

/// A backup file in the native shape, whichever build wrote it.
struct LoadedBackup {
    payload: JsonValue,
    checksum: String,
    from_tkinter: bool,
}

fn load_backup(content: &[u8]) -> StorageResult<LoadedBackup> {
    let payload = load_json(content)?;
    if let Some(TkinterBackup { sections, checksum }) = tkinter_backup::read(&payload)? {
        let mut object = Map::new();
        object.insert("format".to_owned(), JsonValue::String(BACKUP_FORMAT.to_owned()));
        object.insert("version".to_owned(), JsonValue::Number(BACKUP_VERSION.into()));
        object.extend(sections);
        return Ok(LoadedBackup {
            payload: JsonValue::Object(object),
            checksum,
            from_tkinter: true,
        });
    }
    let checksum = verify_checksum(&payload)?;
    let mut payload = payload;
    distrust_custom_providers(&mut payload);
    Ok(LoadedBackup {
        payload,
        checksum,
        from_tkinter: false,
    })
}

/// A custom provider from a backup is an address someone else may have chosen, and a refresh
/// sends it a key: it stays off until the user tests it on this device. Backups made before
/// `updated_at` was exported get it from `created_at`.
fn distrust_custom_providers(payload: &mut JsonValue) {
    let rows = payload
        .get_mut("currency_provider_definitions")
        .and_then(JsonValue::as_array_mut);
    for row in rows.into_iter().flatten().filter_map(JsonValue::as_object_mut) {
        row.insert("active".to_owned(), JsonValue::from(0));
        row.insert("tested_at".to_owned(), JsonValue::from(""));
        if !row.contains_key("updated_at")
            && let Some(created_at) = row.get("created_at").cloned()
        {
            row.insert("updated_at".to_owned(), created_at);
        }
    }
}

/// Tables a Tkinter backup knows nothing about, so restoring it leaves them alone.
const RATE_PROVIDER_TABLES: &[&str] = &[
    "currency_provider_settings",
    "currency_builtin_provider_settings",
    "currency_provider_definitions",
];

/// Rates are kept per base currency: they stay only when the restored ledger has the same one.
const RATE_TABLES: &[&str] = &[
    "currency_rates",
    "currency_rate_snapshots",
    "currency_refresh_runs",
];

fn validate_scalar_type(
    table: &str,
    row_index: usize,
    column: &TableColumn,
    value: &JsonValue,
) -> StorageResult<()> {
    if value.is_null() {
        if column.not_null || column.is_primary_key {
            return Err(format!(
                "{table} row {row_index} column '{}' cannot be null",
                column.name
            ));
        }
        return Ok(());
    }
    let valid = if column.declared_type.contains("INT") {
        value.as_i64().is_some()
    } else if column.declared_type.contains("REAL")
        || column.declared_type.contains("FLOA")
        || column.declared_type.contains("DOUB")
    {
        value.as_f64().is_some_and(f64::is_finite)
    } else if column.declared_type.contains("TEXT")
        || column.declared_type.contains("CHAR")
        || column.declared_type.contains("CLOB")
    {
        value.is_string()
    } else {
        matches!(
            value,
            JsonValue::Null | JsonValue::Bool(_) | JsonValue::Number(_) | JsonValue::String(_)
        )
    };
    if !valid {
        return Err(format!(
            "{table} row {row_index} column '{}' has an invalid JSON type",
            column.name
        ));
    }
    if (column.name == "id" || (column.name.ends_with("_id") && column.declared_type.contains("INT")))
        && value.as_i64().map(|id| id <= 0).unwrap_or(true) {
            return Err(format!(
                "{table} row {row_index} column '{}' must be a positive integer",
                column.name
            ));
        }
    if [
        "system",
        "allow_negative",
        "is_active",
        "auto_pay",
        "include_mandatory",
        "is_write_off",
    ]
    .contains(&column.name.as_str())
        && !matches!(value.as_i64(), Some(0 | 1))
    {
        return Err(format!(
            "{table} row {row_index} column '{}' must be 0 or 1",
            column.name
        ));
    }
    if ["date", "start_date", "end_date", "payment_date"].contains(&column.name.as_str())
        && !value.is_null()
    {
        let date = value.as_str().ok_or_else(|| {
            format!(
                "{table} row {row_index} column '{}' must be text",
                column.name
            )
        })?;
        if !(date.is_empty() && !column.not_null && !column.is_primary_key) {
            validate_backup_date(
                date,
                &format!("{table} row {row_index} column '{}'", column.name),
            )?;
        }
    }
    Ok(())
}

fn row_id_set(table: &str, rows: &[JsonValue]) -> StorageResult<HashSet<i64>> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            row.as_object()
                .and_then(|object| object.get("id"))
                .and_then(JsonValue::as_i64)
                .ok_or_else(|| format!("{table} row {} must have an integer id", index + 1))
        })
        .collect()
}

fn validate_reference(
    table: &str,
    row_index: usize,
    column: &str,
    value: Option<&JsonValue>,
    target: &HashSet<i64>,
) -> StorageResult<()> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.is_null() {
        return Ok(());
    }
    let Some(id) = value.as_i64() else {
        return Err(format!(
            "{table} row {row_index} column '{column}' must be an integer"
        ));
    };
    if !target.contains(&id) {
        return Err(format!(
            "{table} row {row_index} column '{column}' references missing id {id}"
        ));
    }
    Ok(())
}

fn validate_relationships(object: &Map<String, JsonValue>) -> StorageResult<()> {
    let rows = |table: &str| object[table].as_array().unwrap();
    let wallets = row_id_set("wallets", rows("wallets"))?;
    let transfers = row_id_set("transfers", rows("transfers"))?;
    let tags = row_id_set("tags", rows("tags"))?;
    let records = row_id_set("records", rows("records"))?;
    let debts = row_id_set("debts", rows("debts"))?;
    let assets = row_id_set("assets", rows("assets"))?;
    let distribution_items = object
        .get("distribution_items")
        .and_then(JsonValue::as_array)
        .map_or_else(
            || Ok(HashSet::new()),
            |rows| row_id_set("distribution_items", rows),
        )?;
    let snapshot_months: HashSet<String> = object
        .get("distribution_snapshots")
        .and_then(JsonValue::as_array)
        .map_or_else(HashSet::new, |rows| {
            rows.iter()
                .filter_map(|row| row.as_object()?.get("month")?.as_str().map(str::to_owned))
                .collect()
        });
    if let Some(rows) = object.get("asset_snapshots").and_then(JsonValue::as_array) {
        for (index, row) in rows.iter().enumerate() {
            validate_reference(
                "asset_snapshots",
                index + 1,
                "asset_id",
                row.as_object().and_then(|value| value.get("asset_id")),
                &assets,
            )?;
        }
    }
    if let Some(rows) = object
        .get("distribution_subitems")
        .and_then(JsonValue::as_array)
    {
        for (index, row) in rows.iter().enumerate() {
            validate_reference(
                "distribution_subitems",
                index + 1,
                "item_id",
                row.as_object().and_then(|value| value.get("item_id")),
                &distribution_items,
            )?;
        }
    }
    if let Some(rows) = object
        .get("distribution_snapshot_values")
        .and_then(JsonValue::as_array)
    {
        for (index, row) in rows.iter().enumerate() {
            let snapshot_month = row
                .as_object()
                .and_then(|value| value.get("snapshot_month"))
                .and_then(JsonValue::as_str)
                .ok_or_else(|| {
                    format!(
                        "distribution_snapshot_values row {} must have snapshot_month",
                        index + 1
                    )
                })?;
            if !snapshot_months.contains(snapshot_month) {
                return Err(format!(
                    "distribution_snapshot_values row {} references missing snapshot month {}",
                    index + 1,
                    snapshot_month
                ));
            }
        }
    }
    for (index, row) in rows("transfers").iter().enumerate() {
        let row = row.as_object().unwrap();
        validate_reference(
            "transfers",
            index + 1,
            "from_wallet_id",
            row.get("from_wallet_id"),
            &wallets,
        )?;
        validate_reference(
            "transfers",
            index + 1,
            "to_wallet_id",
            row.get("to_wallet_id"),
            &wallets,
        )?;
    }
    for (index, row) in rows("mandatory_expenses").iter().enumerate() {
        validate_reference(
            "mandatory_expenses",
            index + 1,
            "wallet_id",
            row.as_object().unwrap().get("wallet_id"),
            &wallets,
        )?;
    }
    for (index, row) in rows("records").iter().enumerate() {
        let row = row.as_object().unwrap();
        validate_reference(
            "records",
            index + 1,
            "wallet_id",
            row.get("wallet_id"),
            &wallets,
        )?;
        validate_reference(
            "records",
            index + 1,
            "transfer_id",
            row.get("transfer_id"),
            &transfers,
        )?;
        validate_reference(
            "records",
            index + 1,
            "related_debt_id",
            row.get("related_debt_id"),
            &debts,
        )?;
    }
    let mut record_tags = HashSet::new();
    for (index, row) in rows("record_tags").iter().enumerate() {
        let row = row.as_object().unwrap();
        let record_id = row["record_id"].as_i64().unwrap();
        let tag_id = row["tag_id"].as_i64().unwrap();
        validate_reference(
            "record_tags",
            index + 1,
            "record_id",
            row.get("record_id"),
            &records,
        )?;
        validate_reference("record_tags", index + 1, "tag_id", row.get("tag_id"), &tags)?;
        if !record_tags.insert((record_id, tag_id)) {
            return Err(format!(
                "record_tags row {} duplicates a record/tag link",
                index + 1
            ));
        }
    }
    for (index, row) in rows("debt_payments").iter().enumerate() {
        let row = row.as_object().unwrap();
        validate_reference(
            "debt_payments",
            index + 1,
            "debt_id",
            row.get("debt_id"),
            &debts,
        )?;
        validate_reference(
            "debt_payments",
            index + 1,
            "record_id",
            row.get("record_id"),
            &records,
        )?;
    }
    Ok(())
}

fn validate_table_rows(conn: &Connection, table: &str, rows: &[JsonValue]) -> StorageResult<()> {
    let schema = table_schema(conn, table)?;
    let known: HashSet<_> = schema.iter().map(|column| column.name.as_str()).collect();
    for (index, value) in rows.iter().enumerate() {
        let row_index = index + 1;
        let object = value
            .as_object()
            .ok_or_else(|| format!("{table} row {row_index} must be an object"))?;
        for name in object.keys() {
            if !known.contains(name.as_str()) {
                return Err(format!(
                    "{table} row {row_index} contains unknown column '{name}'"
                ));
            }
        }
        for column in &schema {
            if (column.is_primary_key || (column.not_null && !column.has_default))
                && !object.contains_key(&column.name) {
                    return Err(format!(
                        "{table} row {row_index} is missing required column '{}'",
                        column.name
                    ));
                }
            if let Some(value) = object.get(&column.name) {
                validate_scalar_type(table, row_index, column, value)?;
            }
        }
    }
    Ok(())
}

fn normalize_budget_row(row: &Map<String, JsonValue>) -> StorageResult<Map<String, JsonValue>> {
    if row.contains_key("scope_type")
        && row.contains_key("scope_value")
        && row.contains_key("limit_base")
    {
        return validate_current_budget_row(row);
    }
    normalize_legacy_budget_row(row)
}

fn validate_current_budget_row(
    row: &Map<String, JsonValue>,
) -> StorageResult<Map<String, JsonValue>> {
    let category = row
        .get("category")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim();
    let scope_type = row
        .get("scope_type")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let scope_value = row
        .get("scope_value")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim();
    let start_date = row
        .get("start_date")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "Budget start_date is required".to_owned())?;
    let end_date = row
        .get("end_date")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "Budget end_date is required".to_owned())?;
    let limit_base = row
        .get("limit_base")
        .and_then(JsonValue::as_f64)
        .ok_or_else(|| "Budget limit_base must be a number".to_owned())?;
    let limit_minor = row
        .get("limit_base_minor")
        .and_then(JsonValue::as_i64)
        .ok_or_else(|| "Budget limit_base_minor must be an integer".to_owned())?;
    if category.is_empty() || scope_value.is_empty() {
        return Err("Budget scope_value is required".to_owned());
    }
    if scope_type != "category" && scope_type != "tag" {
        return Err("Budget scope_type must be category or tag".to_owned());
    }
    if !limit_base.is_finite() || limit_minor <= 0 {
        return Err("Budget limit must be positive".to_owned());
    }
    if (limit_base * 100.0).round() != limit_minor as f64 {
        return Err("Budget limit_base and limit_base_minor mismatch".to_owned());
    }
    validate_backup_date(start_date, "Budget start_date")?;
    validate_backup_date(end_date, "Budget end_date")?;
    if start_date > end_date {
        return Err("Budget start_date must be <= end_date".to_owned());
    }
    Ok(row.clone())
}

fn normalize_legacy_budget_row(
    row: &Map<String, JsonValue>,
) -> StorageResult<Map<String, JsonValue>> {
    let category = row
        .get("category")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let scope_type = row
        .get("scope_type")
        .and_then(JsonValue::as_str)
        .unwrap_or("category")
        .trim()
        .to_ascii_lowercase();
    let raw_scope_value = row
        .get("scope_value")
        .and_then(JsonValue::as_str)
        .unwrap_or(&category)
        .trim()
        .to_owned();
    let scope_value = if scope_type == "tag" {
        normalize_tag_name(&raw_scope_value)
    } else {
        raw_scope_value
    };
    let limit_base = row
        .get("limit_base")
        .or_else(|| row.get("limit_kzt"))
        .cloned()
        .ok_or_else(|| "Budget limit_base is required".to_owned())?;
    let limit_base_minor = row
        .get("limit_base_minor")
        .or_else(|| row.get("limit_kzt_minor"))
        .cloned()
        .ok_or_else(|| "Budget limit_base_minor is required".to_owned())?;
    let start_date = row
        .get("start_date")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "Budget start_date is required".to_owned())?;
    let end_date = row
        .get("end_date")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "Budget end_date is required".to_owned())?;
    if category.is_empty() || scope_value.is_empty() {
        return Err("Budget scope_value is required".to_owned());
    }
    if scope_type != "category" && scope_type != "tag" {
        return Err("Budget scope_type must be category or tag".to_owned());
    }
    if start_date > end_date {
        return Err("Budget start_date must be <= end_date".to_owned());
    }
    let limit_minor = limit_base_minor
        .as_i64()
        .ok_or_else(|| "Budget limit_base_minor must be an integer".to_owned())?;
    if limit_minor <= 0 {
        return Err("Budget limit must be positive".to_owned());
    }
    let limit_value = limit_base
        .as_f64()
        .ok_or_else(|| "Budget limit_base must be a number".to_owned())?;
    if !limit_value.is_finite() {
        return Err("Budget limit_base must be finite".to_owned());
    }
    let expected_minor = (limit_value * 100.0).round();
    if expected_minor != limit_minor as f64 {
        return Err("Budget limit_base and limit_base_minor mismatch".to_owned());
    }
    validate_backup_date(start_date, "Budget start_date")?;
    validate_backup_date(end_date, "Budget end_date")?;
    if start_date > end_date {
        return Err("Budget start_date must be <= end_date".to_owned());
    }
    let mut normalized = Map::new();
    for key in ["id", "start_date", "end_date", "include_mandatory"] {
        if let Some(value) = row.get(key) {
            normalized.insert(key.to_owned(), value.clone());
        }
    }
    normalized.insert("category".to_owned(), JsonValue::String(category));
    normalized.insert("scope_type".to_owned(), JsonValue::String(scope_type));
    normalized.insert("scope_value".to_owned(), JsonValue::String(scope_value));
    normalized.insert("limit_base".to_owned(), limit_base);
    normalized.insert(
        "limit_base_minor".to_owned(),
        JsonValue::Number(limit_minor.into()),
    );
    normalized
        .entry("include_mandatory".to_owned())
        .or_insert(JsonValue::Bool(false));
    Ok(normalized)
}

fn validate_backup_date(value: &str, field: &str) -> StorageResult<()> {
    let parts: Vec<_> = value.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return Err(format!("{field} must use YYYY-MM-DD"));
    }
    let year = parts[0]
        .parse::<i32>()
        .map_err(|_| format!("{field} must use YYYY-MM-DD"))?;
    let month = parts[1]
        .parse::<usize>()
        .map_err(|_| format!("{field} must use YYYY-MM-DD"))?;
    let day = parts[2]
        .parse::<usize>()
        .map_err(|_| format!("{field} must use YYYY-MM-DD"))?;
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
    if !(1..=12).contains(&month) || day == 0 || day > days[month - 1] {
        return Err(format!("{field} must use a valid date"));
    }
    if (year, month, day) < (1970, 1, 1) {
        return Err(format!("{field} cannot be earlier than 1970-01-01"));
    }
    Ok(())
}

fn validate_payload(conn: &Connection, payload: &JsonValue) -> StorageResult<Vec<JsonValue>> {
    let object = sections(payload)?;
    for table in BACKUP_TABLES {
        if (*table == "budgets"
            || *table == "distribution_items"
            || *table == "distribution_subitems"
            || *table == "distribution_snapshots"
            || *table == "distribution_snapshot_values"
            || *table == "currency_rates"
            || *table == "currency_provider_definitions"
            || *table == "currency_provider_settings"
            || *table == "currency_builtin_provider_settings"
            || *table == "currency_rate_snapshots"
            || *table == "currency_refresh_runs")
            && !object.contains_key(*table)
        {
            continue;
        }
        if !object.get(*table).map(JsonValue::is_array).unwrap_or(false) {
            return Err(format!("Backup section '{table}' must be an array"));
        }
    }
    for table in BACKUP_TABLES {
        let rows = object
            .get(*table)
            .and_then(JsonValue::as_array)
            .map_or(&[][..], Vec::as_slice);
        validate_table_rows(conn, table, rows)?;
    }
    validate_relationships(object)?;
    let mut budgets = Vec::new();
    let budget_rows = object
        .get("budgets")
        .and_then(JsonValue::as_array)
        .map_or(&[][..], Vec::as_slice);
    for (index, row) in budget_rows.iter().enumerate() {
        let row = row
            .as_object()
            .ok_or_else(|| format!("budgets row {} must be an object", index + 1))?;
        budgets.push(JsonValue::Object(normalize_budget_row(row)?));
    }
    for table in BACKUP_TABLES {
        if *table == "budgets" {
            continue;
        }
        for (index, row) in object
            .get(*table)
            .and_then(JsonValue::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .enumerate()
        {
            if !row.is_object() {
                return Err(format!("{table} row {} must be an object", index + 1));
            }
        }
    }
    if table_exists(conn, "budgets")? {
        let mut scopes = HashSet::new();
        for (index, value) in budgets.iter().enumerate() {
            let row = value.as_object().unwrap();
            let scope_type = row["scope_type"].as_str().unwrap();
            let scope_value = row["scope_value"].as_str().unwrap();
            let start_date = row["start_date"].as_str().unwrap();
            let end_date = row["end_date"].as_str().unwrap();
            let key = format!("{scope_type}|{scope_value}|{start_date}|{end_date}");
            if !scopes.insert(key) {
                return Err(format!(
                    "Backup contains duplicate budget at row {}",
                    index + 1
                ));
            }
            for previous in budgets.iter().take(index) {
                let previous = previous.as_object().unwrap();
                let previous_start = previous["start_date"].as_str().unwrap();
                let previous_end = previous["end_date"].as_str().unwrap();
                if previous["scope_type"] == row["scope_type"]
                    && previous["scope_value"] == row["scope_value"]
                    && previous_start <= end_date
                    && previous_end >= start_date
                {
                    return Err(format!(
                        "Backup contains overlapping budgets for '{}'",
                        scope_value
                    ));
                }
            }
        }
    }
    Ok(budgets)
}

pub fn export_full_backup_json(db_path: &str, path: &str) -> StorageResult<FullBackupResult> {
    export_backup(db_path, path, Ok)
}

/// `seal` turns the JSON into what the file holds.
pub(crate) fn export_backup(
    db_path: &str,
    path: &str,
    seal: impl FnOnce(Vec<u8>) -> StorageResult<Vec<u8>>,
) -> StorageResult<FullBackupResult> {
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    let mut object = Map::new();
    object.insert(
        "format".to_owned(),
        JsonValue::String(BACKUP_FORMAT.to_owned()),
    );
    object.insert(
        "version".to_owned(),
        JsonValue::Number(BACKUP_VERSION.into()),
    );
    let base_currency = if table_exists(&conn, "schema_meta")? {
        conn.query_row(
            "SELECT value FROM schema_meta WHERE key = 'base_currency' LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .unwrap_or_else(|| "KZT".to_owned())
    } else {
        "KZT".to_owned()
    };
    object.insert("base_currency".to_owned(), JsonValue::String(base_currency));
    let mut total = 0_i64;
    let mut budgets = 0_i64;
    for table in BACKUP_TABLES {
        let rows = read_table(&conn, table)?;
        total += rows.len() as i64;
        if *table == "budgets" {
            budgets = rows.len() as i64;
        }
        object.insert((*table).to_owned(), JsonValue::Array(rows));
    }
    let checksum = payload_checksum(&JsonValue::Object(object.clone()))?;
    object.insert(
        "checksum".to_owned(),
        JsonValue::String(format!("sha256:{checksum}")),
    );
    let temp_path = export_temp_path(path)?;
    let bytes = serde_json::to_vec_pretty(&JsonValue::Object(object.clone()))
        .map_err(unsaved_file)
        .and_then(seal)?;
    if let Err(error) = fs::write(&temp_path, bytes) {
        let _ = fs::remove_file(&temp_path);
        return Err(unsaved_file(error));
    }
    if let Err(error) = replace_export_file(&temp_path, Path::new(path)) {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    let distribution_rows = DISTRIBUTION_RESULT_TABLES
        .iter()
        .map(|table| {
            object
                .get(*table)
                .and_then(JsonValue::as_array)
                .map_or(0, |rows| rows.len() as i64)
        })
        .sum();
    Ok(FullBackupResult {
        path: path.to_owned(),
        imported_rows: total,
        budget_rows: budgets,
        distribution_rows,
        asset_rows: backup_section_count(&object, "assets"),
        asset_snapshot_rows: backup_section_count(&object, "asset_snapshots"),
        goal_rows: backup_section_count(&object, "goals"),
        currency_rate_rows: backup_section_count(&object, "currency_rates"),
        checksum: format!("sha256:{checksum}"),
    })
}

fn json_to_sql(value: &JsonValue) -> StorageResult<Value> {
    match value {
        JsonValue::Null => Ok(Value::Null),
        JsonValue::Bool(value) => Ok(Value::Integer(i64::from(*value))),
        JsonValue::Number(value) if value.is_i64() => Ok(Value::Integer(value.as_i64().unwrap())),
        JsonValue::Number(value) => Ok(Value::Real(
            value
                .as_f64()
                .ok_or_else(|| "Invalid JSON number".to_owned())?,
        )),
        JsonValue::String(value) => Ok(Value::Text(value.clone())),
        JsonValue::Array(_) | JsonValue::Object(_) => {
            Err("Backup table values must be scalar JSON values".to_owned())
        }
    }
}

fn insert_table_rows(tx: &Transaction<'_>, table: &str, rows: &[JsonValue]) -> StorageResult<i64> {
    let columns = table_columns(tx, table)?;
    // Only columns declared BLOB turn `hex:` text back into bytes; a note that
    // happens to start with "hex:" stays text everywhere else.
    let blob_columns: HashSet<String> = table_schema(tx, table)?
        .into_iter()
        .filter(|column| column.declared_type.to_ascii_uppercase().contains("BLOB"))
        .map(|column| column.name)
        .collect();
    let mut count = 0_i64;
    for (index, value) in rows.iter().enumerate() {
        let object = value
            .as_object()
            .ok_or_else(|| format!("{table} row {} must be an object", index + 1))?;
        let names: Vec<_> = columns
            .iter()
            .filter(|column| object.contains_key(*column))
            .cloned()
            .collect();
        if names.is_empty() {
            return Err(format!(
                "{table} row {} has no recognized columns",
                index + 1
            ));
        }
        let placeholders = std::iter::repeat_n("?", names.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({placeholders})",
            names.join(", ")
        );
        let values = names
            .iter()
            .map(|name| {
                let value = object.get(name).unwrap();
                if blob_columns.contains(name)
                    && let Some(bytes) = value.as_str().and_then(decode_blob_text)
                {
                    return Ok(Value::Blob(bytes));
                }
                json_to_sql(value)
            })
            .collect::<StorageResult<Vec<_>>>()?;
        tx.execute(&sql, rusqlite::params_from_iter(values))
            .map_err(sqlite_err)?;
        count += 1;
    }
    Ok(count)
}

/// Makes the system wallet of the ledger the one of the backup, with its id, and removes the
/// other wallets. The row itself stays: for sync it is the wallet the whole group shares, and
/// deleting it would take it away from the other devices. Returns the rows left to insert.
fn replace_system_wallet(tx: &Transaction<'_>, rows: &[JsonValue]) -> StorageResult<Vec<JsonValue>> {
    let kept: Option<i64> = tx
        .query_row(
            "SELECT id FROM wallets WHERE system = 1 ORDER BY id LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(sqlite_err)?;
    let restored = rows
        .iter()
        .position(|row| row.get("system").and_then(JsonValue::as_i64) == Some(1));
    let (Some(kept), Some(restored)) = (kept, restored) else {
        tx.execute("DELETE FROM wallets", []).map_err(sqlite_err)?;
        return Ok(rows.to_vec());
    };
    tx.execute("DELETE FROM wallets WHERE id <> ?1", [kept])
        .map_err(sqlite_err)?;
    let mut others = rows.to_vec();
    let wallet = others.remove(restored);
    let mut assignments = Vec::new();
    let mut values = Vec::new();
    for (column, default) in column_defaults(tx, "wallets")? {
        if crate::sync_metadata::is_sync_column(&column) {
            continue;
        }
        if let Some(value) = wallet.get(&column) {
            values.push(json_to_sql(value)?);
            assignments.push(format!("{column} = ?{}", values.len()));
        } else {
            // Left out of the backup: as in a row inserted without it.
            assignments.push(format!("{column} = {}", default.as_deref().unwrap_or("NULL")));
        }
    }
    values.push(Value::Integer(kept));
    tx.execute(
        &format!(
            "UPDATE wallets SET {} WHERE id = ?{}",
            assignments.join(", "),
            values.len()
        ),
        rusqlite::params_from_iter(values),
    )
    .map_err(sqlite_err)?;
    Ok(others)
}

/// Every column with the SQL of its default.
fn column_defaults(conn: &Connection, table: &str) -> StorageResult<Vec<(String, Option<String>)>> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(1)?, row.get(4)?)))
        .map_err(sqlite_err)?;
    rows.collect::<Result<_, _>>().map_err(sqlite_err)
}

pub fn preview_full_backup_json(db_path: &str, path: &str) -> StorageResult<FullBackupResult> {
    preview_content(db_path, path, &read_file(path)?)
}

/// The file whole, unless it is too big to be a backup.
pub(crate) fn read_file(path: &str) -> StorageResult<Vec<u8>> {
    let metadata = fs::metadata(path).map_err(unreadable_file)?;
    if metadata.len() > MAX_BACKUP_BYTES {
        return Err(format!("Backup file exceeds {MAX_BACKUP_BYTES} bytes"));
    }
    fs::read(path).map_err(unreadable_file)
}

pub(crate) fn preview_content(
    db_path: &str,
    path: &str,
    content: &[u8],
) -> StorageResult<FullBackupResult> {
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    let LoadedBackup { payload, checksum, .. } = load_backup(content).map_err(damaged_backup)?;
    let budgets = validate_payload(&conn, &payload).map_err(damaged_backup)?;
    let object = sections(&payload)?;
    let imported_rows = BACKUP_TABLES
        .iter()
        .map(|table| {
            object
                .get(*table)
                .and_then(JsonValue::as_array)
                .map_or(0, |rows| rows.len() as i64)
        })
        .sum();
    let distribution_rows = DISTRIBUTION_RESULT_TABLES
        .iter()
        .map(|table| {
            object
                .get(*table)
                .and_then(JsonValue::as_array)
                .map_or(0, |rows| rows.len() as i64)
        })
        .sum();
    Ok(FullBackupResult {
        path: path.to_owned(),
        imported_rows,
        budget_rows: budgets.len() as i64,
        distribution_rows,
        asset_rows: backup_section_count(object, "assets"),
        asset_snapshot_rows: backup_section_count(object, "asset_snapshots"),
        goal_rows: backup_section_count(object, "goals"),
        currency_rate_rows: backup_section_count(object, "currency_rates"),
        checksum,
    })
}

pub fn import_full_backup_json(db_path: &str, path: &str) -> StorageResult<FullBackupResult> {
    import_content(db_path, path, &read_file(path)?)
}

pub(crate) fn import_content(
    db_path: &str,
    path: &str,
    content: &[u8],
) -> StorageResult<FullBackupResult> {
    let LoadedBackup {
        payload,
        checksum,
        from_tkinter,
    } = load_backup(content).map_err(damaged_backup)?;
    let read_conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    read_conn
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(sqlite_err)?;
    let budgets = validate_payload(&read_conn, &payload).map_err(damaged_backup)?;
    let object = sections(&payload)?;
    let keeps_rates = from_tkinter
        && object.get("base_currency").and_then(JsonValue::as_str)
            == Some(base_currency_code_in_conn(&read_conn)?.as_str());
    drop(read_conn);
    let imported_rows = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        tx.replaces_tables();
        for table in [
            "record_tags",
            "debt_payments",
            "records",
            "transfers",
            "mandatory_expenses",
            "budgets",
            "tags",
            "debts",
            "asset_snapshots",
            "assets",
            "goals",
            "distribution_snapshot_values",
            "distribution_snapshots",
            "distribution_subitems",
            "distribution_items",
            "currency_provider_settings",
            "currency_builtin_provider_settings",
            "currency_provider_definitions",
            "currency_rate_snapshots",
            "currency_refresh_runs",
            "currency_rates",
        ] {
            if (from_tkinter && RATE_PROVIDER_TABLES.contains(&table))
                || (keeps_rates && RATE_TABLES.contains(&table))
            {
                continue;
            }
            if table_exists(tx, table)? {
                tx.execute(&format!("DELETE FROM {table}"), [])
                    .map_err(sqlite_err)?;
            }
        }
        let wallets = object["wallets"].as_array().map_or(&[][..], Vec::as_slice);
        let others = replace_system_wallet(tx, wallets)?;
        insert_table_rows(tx, "wallets", &others)?;
        let mut imported_rows = wallets.len() as i64;
        for table in [
            "debts",
            "transfers",
            "mandatory_expenses",
            "records",
            "tags",
            "assets",
            "asset_snapshots",
            "goals",
            "distribution_items",
            "distribution_subitems",
            "distribution_snapshots",
            "distribution_snapshot_values",
            "currency_rates",
            "currency_provider_definitions",
            "currency_provider_settings",
            "currency_builtin_provider_settings",
            "currency_rate_snapshots",
            "currency_refresh_runs",
        ] {
            let rows = object
                .get(table)
                .and_then(JsonValue::as_array)
                .map_or(&[][..], Vec::as_slice);
            imported_rows += insert_table_rows(tx, table, rows)?;
        }
        imported_rows += insert_table_rows(tx, "budgets", &budgets)?;
        for table in ["debt_payments", "record_tags"] {
            imported_rows += insert_table_rows(tx, table, object[table].as_array().unwrap())?;
        }
        if from_tkinter {
            refresh_tag_metrics_in_tx(tx)?;
        }
        for table in BACKUP_TABLES {
            if !table_columns(tx, table)?
                .iter()
                .any(|column| column == "id")
            {
                continue;
            }
            tx.execute("DELETE FROM sqlite_sequence WHERE name = ?", [*table])
                .map_err(sqlite_err)?;
            let max_id: Option<i64> = tx
                .query_row(&format!("SELECT MAX(id) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(sqlite_err)?
                .flatten();
            if let Some(max_id) = max_id {
                tx.execute(
                    "INSERT INTO sqlite_sequence(name, seq) VALUES (?, ?)",
                    (*table, max_id),
                )
                .map_err(sqlite_err)?;
            }
        }
        if table_exists(tx, "schema_meta")? {
            crate::clear_initial_setup_pending(tx)?;
            crate::carry_over::forget_carried_tags(tx)?;
        }
        if let Some(base_currency) = object.get("base_currency").and_then(JsonValue::as_str) {
            let normalized = base_currency.trim().to_uppercase();
            if normalized.len() != 3 || !normalized.chars().all(|value| value.is_ascii_uppercase()) {
                return Err("Backup base_currency must be a three-letter uppercase code".to_owned());
            }
            if table_exists(tx, "schema_meta")? {
                tx.execute(
                    "INSERT INTO schema_meta (key, value) VALUES ('base_currency', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [normalized.as_str()],
                )
                .map_err(sqlite_err)?;
            }
        }
        if table_exists(tx, "mandatory_decisions")? {
            crate::restart_mandatory_confirmation_in_tx(tx)?;
            // The copy has no links either.
            crate::link_earlier_payments(tx)?;
        }
        Ok(imported_rows)
    })?
    .value;
    let distribution_rows = DISTRIBUTION_RESULT_TABLES
        .iter()
        .map(|table| {
            object
                .get(*table)
                .and_then(JsonValue::as_array)
                .map_or(0, |rows| rows.len() as i64)
        })
        .sum();
    Ok(FullBackupResult {
        path: path.to_owned(),
        imported_rows,
        budget_rows: budgets.len() as i64,
        distribution_rows,
        asset_rows: backup_section_count(object, "assets"),
        asset_snapshot_rows: backup_section_count(object, "asset_snapshots"),
        goal_rows: backup_section_count(object, "goals"),
        currency_rate_rows: backup_section_count(object, "currency_rates"),
        checksum,
    })
}

#[cfg(test)]
mod blob_tests {
    use super::*;

    #[test]
    fn blob_values_round_trip_as_labelled_hex() {
        let encoded = sql_value_to_json(rusqlite::types::ValueRef::Blob(&[0x00, 0xab, 0xff]));
        assert_eq!(encoded, JsonValue::String("hex:00abff".to_owned()));
        assert_eq!(decode_blob_text("hex:00abff"), Some(vec![0x00, 0xab, 0xff]));
        // Older backups labelled the same hex as base64.
        assert_eq!(decode_blob_text("base64:00abff"), Some(vec![0x00, 0xab, 0xff]));
        assert_eq!(decode_blob_text("hex:abc"), None);
        assert_eq!(decode_blob_text("plain note"), None);
    }
}

#[cfg(test)]
mod custom_provider_tests {
    use super::*;
    use crate::{
        CurrencyProviderDefinitionPayload, CurrencyProviderSettingPayload,
        activate_currency_provider_definition, currency_provider_definition_rows,
        currency_provider_setting_rows, upsert_currency_provider_definition,
        upsert_currency_provider_setting,
    };

    fn temp(name: &str) -> String {
        let path = std::env::temp_dir().join(format!("ledgera-{name}-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        path.to_string_lossy().into_owned()
    }

    fn ledger_with_active_provider(name: &str) -> String {
        let db = temp(name);
        crate::initialize_database(&db).unwrap();
        upsert_currency_provider_definition(
            &db,
            &CurrencyProviderDefinitionPayload {
                provider_id: "custom:rates".to_owned(),
                display_name: "Rates".to_owned(),
                endpoint: "https://example.com/rates".to_owned(),
                http_method: "GET".to_owned(),
                response_format: "json".to_owned(),
                currency_path: "$.rates".to_owned(),
                rate_path: "$.rates".to_owned(),
                effective_date_path: String::new(),
                aliases_json: "{}".to_owned(),
                response_base_currency: "USD".to_owned(),
                rate_semantics: "quote_per_base".to_owned(),
                auth_mode: "bearer".to_owned(),
                credential_ref: "secure-storage:custom:rates".to_owned(),
                request_body: String::new(),
                timeout_seconds: 10,
                retry_count: 0,
                redirect_limit: 3,
            },
            "2026-10-19",
        )
        .unwrap();
        activate_currency_provider_definition(&db, "custom:rates", "2026-10-20").unwrap();
        upsert_currency_provider_setting(
            &db,
            &CurrencyProviderSettingPayload {
                provider_id: "custom:rates".to_owned(),
                mode: "fallback".to_owned(),
                primary_enabled: false,
                fallback_enabled: true,
                credential_status: "configured".to_owned(),
            },
        )
        .unwrap();
        db
    }

    #[test]
    fn a_backup_with_a_custom_provider_restores_and_the_provider_waits_for_a_test() {
        let source = ledger_with_active_provider("provider-source.db");
        let backup = temp("provider-backup.json");
        let target = temp("provider-target.db");
        crate::initialize_database(&target).unwrap();
        export_full_backup_json(&source, &backup).unwrap();

        preview_full_backup_json(&target, &backup).unwrap();
        import_full_backup_json(&target, &backup).unwrap();

        let provider = currency_provider_definition_rows(&target).unwrap().remove(0);
        assert_eq!(provider.endpoint, "https://example.com/rates");
        assert_eq!(provider.updated_at, "2026-10-20");
        assert!(!provider.active);
        assert_eq!(provider.tested_at, "");
        let setting = currency_provider_setting_rows(&target).unwrap();
        assert!(setting.iter().any(|row| row.provider_id == "custom:rates" && row.mode == "fallback"));
        for path in [source, backup, target] {
            let _ = fs::remove_file(path);
        }
    }

    #[test]
    fn a_restored_ledger_does_not_ask_for_its_first_setup() {
        let source = temp("setup-source.db");
        let backup = temp("setup-backup.json");
        let target = temp("setup-target.db");
        crate::initialize_database(&source).unwrap();
        // Only the system wallet and its balance: nothing that counts as entered data.
        crate::complete_initial_setup(&source, "USD", "Cash", "12.34").unwrap();
        export_full_backup_json(&source, &backup).unwrap();
        crate::initialize_database(&target).unwrap();
        assert!(crate::initial_setup_pending(&target).unwrap());

        import_full_backup_json(&target, &backup).unwrap();

        assert!(!crate::initial_setup_pending(&target).unwrap());
        for path in [source, backup, target] {
            let _ = fs::remove_file(path);
        }
    }

    #[test]
    fn a_restored_system_wallet_has_the_id_and_the_values_of_the_backup() {
        let source = temp("system-source.db");
        let backup = temp("system-backup.json");
        let target = temp("system-target.db");
        crate::initialize_database(&source).unwrap();
        // Sync may give the system wallet any id, and id 1 to nobody.
        let conn = Connection::open(&source).unwrap();
        conn.execute_batch(
            "UPDATE wallets SET id = 3, name = 'Moved', initial_balance = 50, initial_balance_minor = 5000;
             INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, system)
             VALUES (2, 'Card', 'KZT', 0, 0, 0);",
        )
        .unwrap();
        export_full_backup_json(&source, &backup).unwrap();
        // As a backup from before wallets had colors.
        let mut payload = load_json(&fs::read(&backup).unwrap()).unwrap();
        for wallet in payload["wallets"].as_array_mut().unwrap() {
            wallet.as_object_mut().unwrap().remove("color");
        }
        let checksum = payload_checksum(&payload).unwrap();
        payload["checksum"] = JsonValue::from(format!("sha256:{checksum}"));
        fs::write(&backup, payload.to_string()).unwrap();

        crate::initialize_database(&target).unwrap();
        let conn = Connection::open(&target).unwrap();
        conn.execute_batch(
            "UPDATE wallets SET color = '#112233', allow_negative = 1;
             INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, system)
             VALUES (2, 'Old', 'KZT', 0, 0, 0), (3, 'Older', 'KZT', 0, 0, 0);",
        )
        .unwrap();
        let result = import_full_backup_json(&target, &backup).unwrap();

        let wallets = |path: &str| {
            read_table(&Connection::open(path).unwrap(), "wallets").unwrap()
        };
        assert_eq!(wallets(&target), wallets(&source));
        assert_eq!(wallets(&target).len(), 2);
        assert_eq!(
            result.imported_rows,
            export_full_backup_json(&source, &backup).unwrap().imported_rows
        );
        // Opening the ledger again adds no second system wallet.
        crate::initialize_database(&target).unwrap();
        assert_eq!(wallets(&target).len(), 2);
        for path in [source, backup, target] {
            let _ = fs::remove_file(path);
        }
    }

    #[test]
    fn a_backup_made_without_updated_at_restores_too() {
        let source = ledger_with_active_provider("provider-old-source.db");
        let backup = temp("provider-old-backup.json");
        export_full_backup_json(&source, &backup).unwrap();
        let mut payload = load_json(&fs::read(&backup).unwrap()).unwrap();
        payload["currency_provider_definitions"][0]
            .as_object_mut()
            .unwrap()
            .remove("updated_at");
        let checksum = payload_checksum(&payload).unwrap();
        payload["checksum"] = JsonValue::from(format!("sha256:{checksum}"));
        fs::write(&backup, payload.to_string()).unwrap();

        import_full_backup_json(&source, &backup).unwrap();

        let provider = currency_provider_definition_rows(&source).unwrap().remove(0);
        assert_eq!(provider.updated_at, "2026-10-19");
        assert!(!provider.active);
        for path in [source, backup] {
            let _ = fs::remove_file(path);
        }
    }
}
