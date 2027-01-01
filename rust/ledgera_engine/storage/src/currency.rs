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
    // The table of the rates of providers comes with the first refresh.
    let refreshed = conn
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'currency_rate_snapshots'")
        .and_then(|mut stmt| stmt.exists([]))
        .map_err(sqlite_err)?;
    let snapshots = if refreshed {
        "UNION SELECT currency FROM currency_rate_snapshots"
    } else {
        ""
    };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT currency FROM (
            SELECT value AS currency FROM schema_meta WHERE key = 'base_currency'
            UNION SELECT currency FROM currency_rates
            UNION SELECT currency FROM wallets
            UNION SELECT currency FROM records
            UNION SELECT currency FROM assets
            UNION SELECT currency FROM goals
            UNION SELECT currency FROM debts
            UNION SELECT currency FROM mandatory_expenses
            {snapshots}
        ) WHERE length(trim(currency)) = 3 ORDER BY currency COLLATE NOCASE",
        ))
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
        let data_count = user_data_count(tx)?
            + tx.query_row("SELECT COUNT(*) FROM currency_rates", [], |row| row.get::<_, i64>(0))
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

/// Ledger rows a user created (rates excluded): while there are none, the ledger can still pick
/// its base currency.
fn user_data_count(conn: &Connection) -> StorageResult<i64> {
    conn.query_row(
        "SELECT
        (SELECT COUNT(*) FROM wallets WHERE system = 0) +
        (SELECT COUNT(*) FROM records) + (SELECT COUNT(*) FROM transfers) +
        (SELECT COUNT(*) FROM mandatory_expenses) + (SELECT COUNT(*) FROM debts) +
        (SELECT COUNT(*) FROM debt_payments) + (SELECT COUNT(*) FROM assets) +
        (SELECT COUNT(*) FROM goals) + (SELECT COUNT(*) FROM budgets) +
        (SELECT COUNT(*) FROM distribution_items)",
        [],
        |row| row.get(0),
    )
    .map_err(sqlite_err)
}

/// Whether the ledger holds anything a person entered (the system wallet alone does not count).
pub fn ledger_has_user_data(db_path: &str) -> StorageResult<bool> {
    let conn = open_sqlite_connection(db_path)?;
    Ok(user_data_count(&conn)? > 0)
}

/// A device joining a sync group takes the group's base currency: every
/// synced amount is stored in it. Allowed only while the ledger has no user
/// data, like the first-launch setup, which this also completes (the group's
/// system wallet arrives with the first exchange). Returns whether it changed.
pub fn adopt_group_base_currency(db_path: &str, base_currency: &str) -> StorageResult<bool> {
    let base = base_currency.trim().to_uppercase();
    validate_currency_code(&base)?;
    write_unit::write(db_path, |tx| {
        let current = base_currency_code_in_tx(tx)?;
        if current == base {
            clear_initial_setup_pending(tx)?;
            return Ok(false);
        }
        if user_data_count(tx)? > 0 {
            return Err(format!(
                "the devices use different base currencies ({current} here, {base} in the group)"
            ));
        }
        tx.execute(
            "DELETE FROM currency_rates WHERE base_currency <> ?1",
            [base.as_str()],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "INSERT INTO schema_meta (key, value) VALUES ('base_currency', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [base.as_str()],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "UPDATE wallets SET currency = ?1 WHERE system = 1",
            [base.as_str()],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM schema_meta WHERE key = ?1",
            [INITIAL_SETUP_META_KEY],
        )
        .map_err(sqlite_err)?;
        Ok(true)
    })
    .map(|unit| unit.value)
}

const INITIAL_SETUP_META_KEY: &str = "initial_setup";

/// Marks a just-created ledger: the first launch has to ask for its base currency.
pub(crate) fn mark_initial_setup_pending(conn: &Connection) -> StorageResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (key, value) VALUES (?1, 'pending')",
        [INITIAL_SETUP_META_KEY],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

/// A new ledger is about to take its contents from a sync group.
pub fn expect_group_ledger(db_path: &str) -> StorageResult<()> {
    write_unit::write(db_path, |tx| clear_initial_setup_pending(tx)).map(drop)
}

/// The ledger's contents came from elsewhere: there is nothing left to ask at the first launch.
pub(crate) fn clear_initial_setup_pending(conn: &Connection) -> StorageResult<()> {
    conn.execute(
        "DELETE FROM schema_meta WHERE key = ?1",
        [INITIAL_SETUP_META_KEY],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

/// True while a ledger created by this engine has not been through first-launch setup. A ledger
/// that already holds user data (restored from a backup, received by sync) never asks.
pub fn initial_setup_pending(db_path: &str) -> StorageResult<bool> {
    let conn = open_sqlite_connection(db_path)?;
    let pending = conn
        .query_row(
            "SELECT value FROM schema_meta WHERE key = ?1 LIMIT 1",
            [INITIAL_SETUP_META_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some_and(|value| value == "pending");
    Ok(pending && user_data_count(&conn)? == 0)
}

/// First-launch setup in one transaction: base currency, then the system wallet's name and
/// starting balance in that currency. Rates fetched against the default base before the user
/// answered are dropped: they cannot convert into the chosen one.
pub fn complete_initial_setup(
    db_path: &str,
    base_currency: &str,
    wallet_name: &str,
    initial_balance_text: &str,
) -> StorageResult<WalletRow> {
    let base = base_currency.trim().to_uppercase();
    validate_currency_code(&base)?;
    let wallet_name = wallet_name.trim();
    if wallet_name.is_empty() {
        return Err("System wallet name is required".to_owned());
    }
    if wallet_name.chars().count() > 100 {
        return Err("System wallet name must be 100 characters or fewer".to_owned());
    }
    let initial_balance_minor = to_minor_units(initial_balance_text)?;
    if initial_balance_minor < 0 {
        return Err("Initial balance must be zero or a positive number".to_owned());
    }
    let initial_balance = quantize_money_text(initial_balance_text)?
        .parse::<f64>()
        .map_err(|_| "invalid initial_balance".to_owned())?;
    let wallet_id = write_unit::write(db_path, |tx| {
        if user_data_count(tx)? > 0 {
            return Err("Initial setup can only run before user data exists".to_owned());
        }
        tx.execute(
            "DELETE FROM currency_rates WHERE base_currency <> ?1",
            [base.as_str()],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "INSERT INTO schema_meta (key, value) VALUES ('base_currency', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [base.as_str()],
        )
        .map_err(sqlite_err)?;
        let wallet_id: i64 = tx
            .query_row(
                "SELECT id FROM wallets WHERE system = 1 OR id = 1 ORDER BY system DESC, id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .map_err(sqlite_err)?;
        tx.execute(
            "UPDATE wallets SET name = ?1, currency = ?2, initial_balance = ?3,
                initial_balance_minor = ?4 WHERE id = ?5",
            rusqlite::params![wallet_name, base, initial_balance, initial_balance_minor, wallet_id],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM schema_meta WHERE key = ?1",
            [INITIAL_SETUP_META_KEY],
        )
        .map_err(sqlite_err)?;
        Ok(wallet_id)
    })?
    .value;
    wallet_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == wallet_id)
        .ok_or_else(|| format!("Wallet not found: {wallet_id}"))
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

/// Of the rate entered by hand and the one a provider gave, the newer one counts; on the same
/// date the one entered by hand.
fn manual_rate_counts(entered_on: &str, provided_on: &str) -> bool {
    entered_on >= provided_on
}

fn newer_rate(manual: Option<DatedRate>, provided: Option<DatedRate>) -> Option<DatedRate> {
    match (manual, provided) {
        (Some(manual), Some(provided)) if !manual_rate_counts(&manual.date, &provided.date) => Some(provided),
        (manual, provided) => manual.or(provided),
    }
}

struct DatedRate {
    date: String,
    text: String,
}

impl DatedRate {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            date: row.get(0)?,
            text: row.get(1)?,
        })
    }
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
            "SELECT effective_date, rate_text
             FROM currency_rates
             WHERE base_currency = ?1 AND currency = ?2 AND effective_date <= ?3
             ORDER BY effective_date DESC, id DESC
             LIMIT 1",
            (base_currency, currency, date),
            DatedRate::read,
        )
        .optional()
        .map_err(sqlite_err)?;
    let has_snapshots = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'currency_rate_snapshots'",
            [],
            |_row| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    let snapshot_rate = if has_snapshots {
        tx.query_row(
                "SELECT effective_date, rate_text
                 FROM currency_rate_snapshots
                 WHERE base_currency = ?1 AND currency = ?2 AND effective_date <= ?3 AND status = 'success'
                 ORDER BY effective_date DESC, fetched_at DESC, id DESC
                 LIMIT 1",
                (base_currency, currency, date),
                DatedRate::read,
            )
            .optional()
            .map_err(sqlite_err)?
    } else {
        None
    };
    if let Some(rate) = newer_rate(manual_rate, snapshot_rate) {
        return normalize_currency_rate_text(&rate.text);
    }
    Err(format!("No currency rate for {currency} on {date}"))
}

/// A rate with the usual six decimals. A currency too weak for them (the rial in dollars)
/// keeps its exact rate: rounded to zero, it would make every balance unavailable.
fn current_rate_from_text(text: &str) -> StorageResult<f64> {
    let text = text.trim();
    let mut rate = rate_float_from_text(text)?;
    if rate == 0.0 {
        rate = text.parse().map_err(|_| "not a number".to_owned())?;
    }
    if !rate.is_finite() || rate <= 0.0 {
        return Err("not a positive number".to_owned());
    }
    Ok(rate)
}

/// Returns the latest rate of each currency, entered by hand or given by a provider.
/// The base currency is always present with a rate of one.
pub fn current_currency_rates(db_path: &str) -> StorageResult<HashMap<String, f64>> {
    let base = base_currency_code(db_path)?.to_uppercase();
    let (year, month, day) = current_local_date();
    let current_date = format!("{year:04}-{month:02}-{day:02}");
    let conn = open_sqlite_connection(db_path)?;
    ensure_currency_refresh_schema(&conn)?;
    let mut manual = HashMap::new();
    for row in currency_rate_rows(db_path)? {
        if row.base_currency.eq_ignore_ascii_case(&base) && row.effective_date <= current_date {
            let rate = current_rate_from_text(&row.rate_text)
                .map_err(|error| format!("Invalid stored currency rate: {error}"))?;
            manual
                .entry(row.currency.trim().to_uppercase())
                .or_insert((row.effective_date, rate));
        }
    }
    let mut stmt = conn
        .prepare(
            // Only the newest snapshot of each currency can win, and every rate refresh adds a
            // row per currency, so rank inside each currency (the lookup index already orders
            // them) instead of handing the whole history over.
            "SELECT currency, effective_date, rate_text
         FROM (
             SELECT currency, rate_text, effective_date, fetched_at, id,
                    ROW_NUMBER() OVER (
                        PARTITION BY currency
                        ORDER BY effective_date DESC, fetched_at DESC, id DESC
                    ) AS newest
             FROM currency_rate_snapshots
             WHERE base_currency = ?1 AND effective_date <= ?2 AND status = 'success'
         )
         WHERE newest = 1
         ORDER BY effective_date DESC, fetched_at DESC, id DESC",
        )
        .map_err(sqlite_err)?;
    let snapshots = stmt
        .query_map(
            rusqlite::params![base.as_str(), current_date.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .map_err(sqlite_err)?;
    let mut rates = HashMap::from([(base, 1.0)]);
    for snapshot in snapshots {
        let (currency, date, rate_text) = snapshot.map_err(sqlite_err)?;
        let currency = currency.trim().to_uppercase();
        if rates.contains_key(&currency)
            || manual.get(&currency).is_some_and(|(entered, _)| manual_rate_counts(entered, &date))
        {
            continue;
        }
        let rate = current_rate_from_text(&rate_text)
            .map_err(|error| format!("Invalid stored currency snapshot rate: {error}"))?;
        rates.insert(currency, rate);
    }
    for (currency, (_, rate)) in manual {
        rates.entry(currency).or_insert(rate);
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
                ("2026-02-28".to_owned(), 500000),
                ("2026-03-01".to_owned(), 600000),
            ]
        );
        assert!(
            series_for(&rows, 11).points.is_empty(),
            "wallet rate is missing"
        );
        assert_eq!(
            series_for(&rows, 12).points.last().unwrap().1,
            10_100,
            "a record counts at the rate of its operation"
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn a_newer_rate_of_a_provider_counts_over_an_older_one_entered_by_hand() {
        let path = crate::test_support::temp_test_path("rate_by_date", "db");
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        let enter = |rate: &str, date: &str| {
            let payload = CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: rate.to_owned(),
                effective_date: date.to_owned(),
                source: "manual".to_owned(),
            };
            upsert_currency_rate(&db_path, &payload).unwrap();
        };
        let conn = Connection::open(&db_path).unwrap();
        let on = |date: &str| {
            let text = resolve_currency_rate_in_tx(&conn, "KZT", "USD", date).unwrap();
            text.parse::<f64>().unwrap()
        };
        let now = || current_currency_rates(&db_path).unwrap()["USD"];
        enter("400", "2026-01-10");
        assert_eq!((on("2026-02-01"), now()), (400.0, 400.0));

        crate::currency_refresh::ensure_currency_refresh_schema(&conn).unwrap();
        for (rate, date) in [("390", "2026-01-05"), ("456.76", "2026-02-01")] {
            conn.execute(
                "INSERT INTO currency_rate_snapshots
                 (refresh_id, provider, base_currency, currency, rate, rate_text, effective_date, fetched_at, status)
                 VALUES (?2, 'test', 'KZT', 'USD', CAST(?1 AS REAL), ?1, ?2, ?2, 'success')",
                [rate, date],
            )
            .unwrap();
        }
        assert_eq!(on("2026-01-07"), 390.0, "before the one entered by hand");
        assert_eq!(on("2026-01-31"), 400.0, "the provider's newer one was not there yet");
        assert_eq!((on("2026-02-01"), now()), (456.76, 456.76));
        enter("470", "2026-02-01");
        assert_eq!((on("2026-02-01"), now()), (470.0, 470.0), "entered for the same date");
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
    fn current_currency_rates_take_the_newest_snapshot_of_each_currency() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ledgera_currency_snapshot_rate_test_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        let conn = Connection::open(&db_path).unwrap();
        // (currency, rate, effective_date, fetched_at, status)
        let snapshots = [
            ("USD", "400", "2026-01-01", "2026-01-01T09:00:00Z", "success"),
            ("USD", "450", "2026-02-01", "2026-02-01T09:00:00Z", "success"),
            ("USD", "460", "2026-02-01", "2026-02-01T10:00:00Z", "success"),
            ("USD", "999", "2026-03-01", "2026-03-01T09:00:00Z", "failed"),
            ("USD", "777", "2999-01-01", "2999-01-01T09:00:00Z", "success"),
            ("usd", "300", "2025-12-01", "2025-12-01T09:00:00Z", "success"),
            ("EUR", "520", "2026-01-15", "2026-01-15T09:00:00Z", "success"),
            ("EUR", "510", "2026-01-10", "2026-01-10T09:00:00Z", "success"),
            ("rub", "5", "2026-01-20", "2026-01-20T09:00:00Z", "success"),
            ("RUB", "6", "2026-01-05", "2026-01-05T09:00:00Z", "success"),
        ];
        for (currency, rate, effective_date, fetched_at, status) in snapshots {
            conn.execute(
                "INSERT INTO currency_rate_snapshots
                 (refresh_id, provider, base_currency, currency, rate, rate_text, effective_date, fetched_at, status)
                 VALUES (?4, 'test', 'KZT', ?1, CAST(?2 AS REAL), ?2, ?3, ?4, ?5)",
                (currency, rate, effective_date, fetched_at, status),
            )
            .unwrap();
        }

        let rates = current_currency_rates(&db_path).unwrap();
        assert_eq!(rates.get("USD"), Some(&460.0), "newest success up to today");
        assert_eq!(rates.get("EUR"), Some(&520.0));
        assert_eq!(
            rates.get("RUB"),
            Some(&5.0),
            "spellings of one code share a history"
        );
        assert_eq!(rates.get("KZT"), Some(&1.0));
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
    fn initial_setup_picks_base_currency_and_system_wallet_once() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_initial_setup_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        assert!(initial_setup_pending(&db_path).unwrap());
        // The startup rate refresh can land before the user answers.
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

        let wallet = complete_initial_setup(&db_path, " usd ", "Cash", "12.34").unwrap();

        assert_eq!(wallet.currency, "USD");
        assert_eq!(wallet.name, "Cash");
        assert_eq!(base_currency_code(&db_path).unwrap(), "USD");
        assert!(currency_rate_rows(&db_path).unwrap().is_empty());
        assert!(!initial_setup_pending(&db_path).unwrap());
        // Reopening an existing ledger never asks again.
        initialize_database(&db_path).unwrap();
        assert!(!initial_setup_pending(&db_path).unwrap());
        remove_test_db(&db_path);
    }

    #[test]
    fn initial_setup_is_not_pending_once_user_data_exists() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ledgera_initial_setup_data_{unique}.db"));
        let db_path = path.to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active)
             VALUES ('Card', 'KZT', 0, 0, 0, 0, 1)",
            [],
        )
        .unwrap();
        drop(conn);

        assert!(!initial_setup_pending(&db_path).unwrap());
        let error = complete_initial_setup(&db_path, "EUR", "Main", "0").unwrap_err();
        assert!(error.contains("before user data exists"), "unexpected error: {error}");
        assert!(complete_initial_setup(&db_path, "bad!", "Main", "0").is_err());
        assert_eq!(base_currency_code(&db_path).unwrap(), "KZT");
        remove_test_db(&db_path);
    }
}
