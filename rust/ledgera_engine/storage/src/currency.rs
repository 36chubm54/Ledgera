//! Base currency, stored currency rates and rate resolution for a date.

use super::*;

pub fn base_currency_code(db_path: &str) -> StorageResult<String> {
    let conn = open_sqlite_connection(db_path)?;
    base_currency_code_in_conn(&conn)
}

pub(crate) fn format_rate_text(value: f64) -> String {
    let mut text = format!("{value:.12}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text.is_empty() {
        "0".to_owned()
    } else {
        text
    }
}

pub fn currency_rate_rows(db_path: &str) -> StorageResult<Vec<CurrencyRateRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT id, base_currency, currency, rate, rate_text, effective_date, source, created_at
         FROM currency_rates ORDER BY effective_date DESC, currency COLLATE NOCASE, id DESC",
    ).map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(CurrencyRateRow {
                id: row.get(0)?,
                base_currency: row.get(1)?,
                currency: row.get(2)?,
                rate: row.get(3)?,
                rate_text: row.get(4)?,
                effective_date: row.get(5)?,
                source: row.get(6)?,
                created_at: row.get(7)?,
            })
        })
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub fn supported_currencies(db_path: &str) -> StorageResult<Vec<String>> {
    let conn = open_sqlite_connection(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT currency FROM (
            SELECT value AS currency FROM schema_meta WHERE key = 'base_currency'
            UNION SELECT currency FROM currency_rates
            UNION SELECT currency FROM wallets
            UNION SELECT currency FROM records
            UNION SELECT currency FROM assets
            UNION SELECT currency FROM goals
            UNION SELECT currency FROM debts
            UNION SELECT currency FROM mandatory_expenses
        ) WHERE length(trim(currency)) = 3 ORDER BY currency COLLATE NOCASE",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub fn upsert_currency_rate(
    db_path: &str,
    payload: &CurrencyRatePayload,
) -> StorageResult<CurrencyRateRow> {
    let base = payload.base_currency.trim().to_uppercase();
    let currency = payload.currency.trim().to_uppercase();
    validate_currency_code(&base)?;
    validate_currency_code(&currency)?;
    if base == currency {
        return Err("Currency rate must not target the base currency".to_owned());
    }
    validate_ymd_date(payload.effective_date.trim())?;
    let rate_text = normalize_currency_rate_text(&payload.rate)?;
    let rate = rate_text
        .parse::<f64>()
        .map_err(|_| "Invalid currency rate".to_owned())?;
    if rate <= 0.0 {
        return Err("Currency rate must be positive".to_owned());
    }
    let source = if payload.source.trim().is_empty() {
        "manual"
    } else {
        payload.source.trim()
    };
    validate_provider_name(source)?;
    write_unit::write(db_path, |tx| {
        tx.execute(
            "INSERT INTO currency_rates (base_currency, currency, rate, rate_text, effective_date, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(base_currency, currency, effective_date) DO UPDATE SET
                rate = excluded.rate, rate_text = excluded.rate_text, source = excluded.source",
            rusqlite::params![base, currency, rate, rate_text, payload.effective_date.trim(), source],
        ).map_err(sqlite_err)?;
        Ok(())
    })?;
    currency_rate_rows(db_path)?
        .into_iter()
        .find(|row| {
            row.base_currency == base
                && row.currency == currency
                && row.effective_date == payload.effective_date.trim()
        })
        .ok_or_else(|| "Currency rate was not saved".to_owned())
}

pub fn delete_currency_rate(db_path: &str, rate_id: i64) -> StorageResult<bool> {
    if rate_id <= 0 {
        return Err("Currency rate id is required".to_owned());
    }
    let deleted = write_unit::write(db_path, |tx| {
        tx.execute("DELETE FROM currency_rates WHERE id = ?1", [rate_id])
            .map_err(sqlite_err)
    })?
    .value;
    Ok(deleted == 1)
}

pub fn set_base_currency(db_path: &str, currency: &str) -> StorageResult<String> {
    let normalized = currency.trim().to_uppercase();
    validate_currency_code(&normalized)?;
    write_unit::write(db_path, |tx| {
        let data_count: i64 = tx
            .query_row(
                "SELECT
                (SELECT COUNT(*) FROM wallets WHERE system = 0) +
                (SELECT COUNT(*) FROM records) + (SELECT COUNT(*) FROM transfers) +
                (SELECT COUNT(*) FROM mandatory_expenses) + (SELECT COUNT(*) FROM debts) +
                (SELECT COUNT(*) FROM debt_payments) + (SELECT COUNT(*) FROM assets) +
                (SELECT COUNT(*) FROM goals) + (SELECT COUNT(*) FROM budgets) +
                (SELECT COUNT(*) FROM distribution_items) +
                (SELECT COUNT(*) FROM currency_rates)",
                [],
                |row| row.get(0),
            )
            .map_err(sqlite_err)?;
        if data_count > 0 {
            return Err("Base currency can only be changed before user data exists".to_owned());
        }
        tx.execute("INSERT INTO schema_meta (key, value) VALUES ('base_currency', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [normalized.as_str()]).map_err(sqlite_err)?;
        // The system wallet has no history yet (checked above), so it simply
        // follows the new base currency instead of needing a rate for the old one.
        tx.execute(
            "UPDATE wallets SET currency = ?1 WHERE system = 1",
            [normalized.as_str()],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(normalized)
}

/// Takes a plain connection so quotes can read it outside a write unit; a transaction derefs to one.
pub(crate) fn base_currency_code_in_tx(tx: &rusqlite::Connection) -> StorageResult<String> {
    let has_schema_meta = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_meta'",
            [],
            |_row| Ok(()),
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
    normalize_base_currency_code(&value)
}

pub(crate) fn base_currency_code_in_conn(conn: &Connection) -> StorageResult<String> {
    let has_schema_meta = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_meta'",
            [],
            |_row| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if !has_schema_meta {
        return Ok("KZT".to_owned());
    }
    let value = conn
        .query_row(
            "SELECT value FROM schema_meta WHERE key = 'base_currency' LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .unwrap_or_else(|| "KZT".to_owned());
    normalize_base_currency_code(&value)
}

pub(crate) fn normalize_base_currency_code(value: &str) -> StorageResult<String> {
    let normalized = value.trim().to_uppercase();
    if normalized.is_empty() {
        return Ok("KZT".to_owned());
    }
    validate_currency_code(&normalized)?;
    Ok(normalized)
}

pub(crate) fn wallet_currency_in_tx(tx: &rusqlite::Transaction<'_>, wallet_id: i64) -> StorageResult<String> {
    tx.query_row(
        "SELECT currency FROM wallets WHERE id = ?1",
        [wallet_id],
        |row| row.get::<_, String>(0),
    )
    .map_err(sqlite_err)
}

pub(crate) fn resolve_currency_rate_in_tx(
    tx: &rusqlite::Connection,
    base_currency: &str,
    currency: &str,
    date: &str,
) -> StorageResult<String> {
    if currency.eq_ignore_ascii_case(base_currency) {
        return Ok("1".to_owned());
    }
    let manual_rate = tx
        .query_row(
            "SELECT rate_text
             FROM currency_rates
             WHERE base_currency = ?1 AND currency = ?2 AND effective_date <= ?3
             ORDER BY effective_date DESC, id DESC
             LIMIT 1",
            (base_currency, currency, date),
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?;
    if let Some(rate_text) = manual_rate {
        return normalize_currency_rate_text(&rate_text);
    }
    let has_snapshots = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'currency_rate_snapshots'",
            [],
            |_row| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if has_snapshots {
        let snapshot_rate = tx
            .query_row(
                "SELECT rate_text
                 FROM currency_rate_snapshots
                 WHERE base_currency = ?1 AND currency = ?2 AND effective_date <= ?3 AND status = 'success'
                 ORDER BY effective_date DESC, fetched_at DESC, id DESC
                 LIMIT 1",
                (base_currency, currency, date),
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if let Some(rate_text) = snapshot_rate {
            return normalize_currency_rate_text(&rate_text);
        }
    }
    Err(format!("No currency rate for {currency} on {date}"))
}

/// Returns the latest configured rate for each currency from the SQLite rate table.
/// The base currency is always present with a rate of one.
pub fn current_currency_rates(db_path: &str) -> StorageResult<HashMap<String, f64>> {
    let base = base_currency_code(db_path)?.to_uppercase();
    let (year, month, day) = current_local_date();
    let current_date = format!("{year:04}-{month:02}-{day:02}");
    let conn = open_sqlite_connection(db_path)?;
    ensure_currency_refresh_schema(&conn)?;
    let mut rates = HashMap::new();
    rates.insert(base.clone(), 1.0);
    for row in currency_rate_rows(db_path)? {
        if row.base_currency.eq_ignore_ascii_case(&base) && row.effective_date <= current_date {
            let rate = rate_float_from_text(row.rate_text.trim())
                .map_err(|error| format!("Invalid stored currency rate: {error}"))?;
            if !rate.is_finite() || rate <= 0.0 {
                return Err("Invalid stored currency rate".to_owned());
            }
            rates
                .entry(row.currency.trim().to_uppercase())
                .or_insert(rate);
        }
    }
    let mut stmt = conn
        .prepare(
            "SELECT currency, rate_text
         FROM currency_rate_snapshots
         WHERE base_currency = ?1 AND effective_date <= ?2 AND status = 'success'
         ORDER BY effective_date DESC, fetched_at DESC, id DESC",
        )
        .map_err(sqlite_err)?;
    let snapshots = stmt
        .query_map(
            rusqlite::params![base.as_str(), current_date.as_str()],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(sqlite_err)?;
    for snapshot in snapshots {
        let (currency, rate_text) = snapshot.map_err(sqlite_err)?;
        let currency = currency.trim().to_uppercase();
        if rates.contains_key(&currency) {
            continue;
        }
        let rate = rate_float_from_text(rate_text.trim())
            .map_err(|error| format!("Invalid stored currency snapshot rate: {error}"))?;
        if !rate.is_finite() || rate <= 0.0 {
            return Err("Invalid stored currency snapshot rate".to_owned());
        }
        rates.insert(currency, rate);
    }
    Ok(rates)
}

pub(crate) fn normalize_currency_rate_text(value: &str) -> StorageResult<String> {
    let trimmed = value.trim().strip_prefix('+').unwrap_or(value.trim());
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err("Currency rate must be a positive decimal".to_owned());
    }
    let mut parts = trimmed.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || (whole.is_empty() && fraction.is_empty())
        || !whole.chars().all(|value| value.is_ascii_digit())
        || !fraction.chars().all(|value| value.is_ascii_digit())
    {
        return Err("Currency rate must be a positive decimal".to_owned());
    }
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let normalized = if fraction.is_empty() {
        if whole.is_empty() {
            "0".to_owned()
        } else {
            whole.to_owned()
        }
    } else {
        format!(
            "{}.{}",
            if whole.is_empty() { "0" } else { whole },
            fraction
        )
    };
    let numeric = normalized
        .parse::<f64>()
        .map_err(|_| "Currency rate must be a positive decimal".to_owned())?;
    if !numeric.is_finite() || numeric <= 0.0 {
        return Err("Currency rate must be positive".to_owned());
    }
    Ok(normalized)
}

pub(crate) fn validate_transfer_base_currency_only(currency: &str, base_currency: &str) -> StorageResult<()> {
    if currency.eq_ignore_ascii_case(base_currency) {
        Ok(())
    } else {
        Err(format!(
            "Transfer flow currently supports base-currency transfers only ({base_currency})"
        ))
    }
}

pub(crate) fn validate_currency_code(value: &str) -> StorageResult<()> {
    if value.len() != 3 || !value.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err("Currency code must contain 3 letters".to_owned());
    }
    Ok(())
}

pub(crate) fn validate_provider_name(value: &str) -> StorageResult<()> {
    let normalized = value.trim();
    if normalized.is_empty() {
        return Err("Provider is required".to_owned());
    }
    if normalized.len() > 64 {
        return Err("Provider must be 64 characters or fewer".to_owned());
    }
    if !normalized
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-' | b' '))
    {
        return Err("Provider contains unsupported characters".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;
    use std::time::{SystemTime, UNIX_EPOCH};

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
}
