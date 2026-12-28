//! Wallets: profile, balances, balance series, create/update/delete.

use super::*;
use crate::money::{CurrentAmount, CurrentSum};

pub(crate) fn ensure_wallet_profile_schema(conn: &Connection) -> StorageResult<()> {
    if !table_has_column(conn, "wallets", "color")? {
        conn.execute(
            &format!(
                "ALTER TABLE wallets ADD COLUMN color TEXT NOT NULL DEFAULT '{}'",
                TAG_PALETTE[12]
            ),
            [],
        )
        .map_err(sqlite_err)?;
    }
    if !table_has_column(conn, "wallets", "icon")? {
        conn.execute(
            "ALTER TABLE wallets ADD COLUMN icon TEXT NOT NULL DEFAULT 'wallet'",
            [],
        )
        .map_err(sqlite_err)?;
    }
    let mut stmt = conn
        .prepare("SELECT id, color, icon FROM wallets ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(sqlite_err)?;
    let mut updates = Vec::new();
    for row in rows {
        let (id, color, icon) = row.map_err(sqlite_err)?;
        let normalized_color = color.trim().to_lowercase();
        let replacement_color = if is_valid_tag_color(&normalized_color) && !normalized_color.is_empty() {
            normalized_color
        } else {
            TAG_PALETTE[(id.unsigned_abs() as usize) % TAG_PALETTE.len()].to_owned()
        };
        let replacement_icon = if is_valid_wallet_icon(icon.trim()) {
            icon.trim().to_owned()
        } else {
            "wallet".to_owned()
        };
        if replacement_color != color || replacement_icon != icon {
            updates.push((id, replacement_color, replacement_icon));
        }
    }
    drop(stmt);
    for (id, color, icon) in updates {
        conn.execute(
            "UPDATE wallets SET color = ?1, icon = ?2 WHERE id = ?3",
            (color, icon, id),
        )
        .map_err(sqlite_err)?;
    }
    Ok(())
}

pub(crate) fn normalize_wallet_color(value: &str) -> StorageResult<String> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() || !is_valid_tag_color(&normalized) {
        return Err(format!("Unsupported wallet color: {value}"));
    }
    Ok(normalized)
}

pub(crate) fn normalize_wallet_color_in_tx(
    tx: &rusqlite::Transaction<'_>,
    value: &str,
) -> StorageResult<String> {
    if !value.trim().is_empty() {
        return normalize_wallet_color(value);
    }
    let mut stmt = tx
        .prepare("SELECT color FROM wallets WHERE color IS NOT NULL AND trim(color) <> ''")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(sqlite_err)?;
    let used = rows
        .collect::<Result<HashSet<_>, _>>()
        .map_err(sqlite_err)?;
    Ok(TAG_PALETTE
        .iter()
        .find(|color| !used.contains(**color))
        .unwrap_or(&TAG_PALETTE[0])
        .to_string())
}

pub(crate) fn normalize_wallet_icon(value: &str) -> StorageResult<String> {
    let normalized = if value.trim().is_empty() {
        "wallet"
    } else {
        value.trim()
    };
    if !is_valid_wallet_icon(normalized) {
        return Err(format!("Unsupported wallet icon: {value}"));
    }
    Ok(normalized.to_owned())
}

pub fn wallet_balance_parts(
    db_path: &str,
    wallet_id: i64,
    up_to_date: Option<&str>,
) -> StorageResult<Option<(f64, String, f64)>> {
    let conn = open_sqlite_connection(db_path)?;
    let wallet_row = conn
        .query_row(
            "SELECT \
                COALESCE(initial_balance_minor, CAST(ROUND(initial_balance * 100.0) AS INTEGER), 0), \
                currency \
             FROM wallets \
             WHERE id = ?1 AND is_active = 1",
            [wallet_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(sqlite_err)?;
    let Some((initial_minor, currency)) = wallet_row else {
        return Ok(None);
    };

    let signed_expr = signed_minor_amount_expr("amount_base", "type");
    let delta_minor = if let Some(date) = up_to_date {
        let sql = format!(
            "SELECT COALESCE(SUM({signed_expr}), 0) \
             FROM records WHERE wallet_id = ?1 AND date <= ?2"
        );
        conn.query_row(&sql, (&wallet_id, &date), |row| row.get::<_, i64>(0))
            .map_err(sqlite_err)?
    } else {
        let sql =
            format!("SELECT COALESCE(SUM({signed_expr}), 0) FROM records WHERE wallet_id = ?1");
        conn.query_row(&sql, [wallet_id], |row| row.get::<_, i64>(0))
            .map_err(sqlite_err)?
    };

    Ok(Some((
        minor_to_money_value(initial_minor),
        currency,
        minor_to_money_value(delta_minor),
    )))
}

pub fn wallet_balance_rows(
    db_path: &str,
    up_to_date: Option<&str>,
) -> StorageResult<Vec<WalletBalanceRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let signed_expr = signed_minor_amount_expr("r.amount_base", "r.type");
    let mut sql = format!(
        "SELECT \
            w.id, \
            w.name, \
            w.currency, \
            COALESCE(w.initial_balance_minor, CAST(ROUND(w.initial_balance * 100.0) AS INTEGER), 0) AS initial_minor, \
            COALESCE(SUM({signed_expr}), 0) AS delta_minor \
         FROM wallets AS w \
         LEFT JOIN records AS r ON r.wallet_id = w.id"
    );
    if up_to_date.is_some() {
        sql.push_str(" AND r.date <= ?1");
    }
    sql.push_str(
        " WHERE w.is_active = 1 GROUP BY w.id, w.name, w.currency, initial_minor ORDER BY w.id",
    );

    let mut stmt = conn.prepare(&sql).map_err(sqlite_err)?;
    let mapper = |row: &rusqlite::Row<'_>| -> rusqlite::Result<WalletBalanceRow> {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
    };
    let mapped = if let Some(date) = up_to_date {
        stmt.query_map([date], mapper).map_err(sqlite_err)?
    } else {
        stmt.query_map([], mapper).map_err(sqlite_err)?
    };

    let mut rows = Vec::new();
    for row in mapped {
        rows.push(row.map_err(sqlite_err)?);
    }
    Ok(rows)
}

pub fn wallet_balance_row(
    db_path: &str,
    wallet_id: i64,
) -> StorageResult<Option<WalletBalanceRow>> {
    if wallet_id <= 0 {
        return Ok(None);
    }
    let conn = open_sqlite_connection(db_path)?;
    let signed_expr = signed_minor_amount_expr("r.amount_base", "r.type");
    let sql = format!(
        "SELECT \
            w.id, \
            w.name, \
            w.currency, \
            COALESCE(w.initial_balance_minor, CAST(ROUND(w.initial_balance * 100.0) AS INTEGER), 0) AS initial_minor, \
            COALESCE(SUM({signed_expr}), 0) AS delta_minor \
         FROM wallets AS w \
         LEFT JOIN records AS r ON r.wallet_id = w.id \
         WHERE w.is_active = 1 AND w.id = ?1 \
         GROUP BY w.id, w.name, w.currency, initial_minor"
    );
    conn.query_row(&sql, [wallet_id], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
    })
    .optional()
    .map_err(sqlite_err)
}

pub fn cashflow_sum(
    db_path: &str,
    record_type: &str,
    start_date: &str,
    end_date: &str,
) -> StorageResult<f64> {
    let conn = open_sqlite_connection(db_path)?;
    let amount_expr = minor_amount_expr("amount_base");
    let minor_total = if record_type == "expense" {
        let sql = format!(
            "SELECT COALESCE(SUM({amount_expr}), 0) \
             FROM records \
             WHERE type IN ('expense', 'mandatory_expense') \
               AND transfer_id IS NULL \
               AND date >= ?1 AND date <= ?2"
        );
        conn.query_row(&sql, (start_date, end_date), |row| row.get::<_, i64>(0))
            .map_err(sqlite_err)?
    } else {
        let sql = format!(
            "SELECT COALESCE(SUM({amount_expr}), 0) \
             FROM records \
             WHERE type = ?1 \
               AND transfer_id IS NULL \
               AND date >= ?2 AND date <= ?3"
        );
        conn.query_row(&sql, (record_type, start_date, end_date), |row| {
            row.get::<_, i64>(0)
        })
        .map_err(sqlite_err)?
    };
    Ok(minor_to_money_value(minor_total))
}

pub fn wallet_list_rows(db_path: &str) -> StorageResult<Vec<WalletRow>> {
    let conn = open_sqlite_connection(db_path)?;
    ensure_wallet_profile_schema(&conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                id,
                name,
                currency,
                initial_balance,
                initial_balance_minor,
                system,
                allow_negative,
                is_active,
                color,
                icon
             FROM wallets
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(WalletRow {
                id: row.get(0)?,
                name: row.get(1)?,
                currency: row.get(2)?,
                initial_balance: money_minor_from_sql_row(row, 3, 4)?,
                system: row.get::<_, i64>(5)? != 0,
                allow_negative: row.get::<_, i64>(6)? != 0,
                is_active: row.get::<_, i64>(7)? != 0,
                color: row.get(8)?,
                icon: row.get(9)?,
            })
        })
        .map_err(sqlite_err)?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(sqlite_err)?);
    }
    Ok(result)
}

pub fn create_wallet(db_path: &str, payload: &WalletCreatePayload) -> StorageResult<WalletRow> {
    create_wallet_with_profile(db_path, payload, "", "")
}

pub fn create_wallet_with_profile(
    db_path: &str,
    payload: &WalletCreatePayload,
    color: &str,
    icon: &str,
) -> StorageResult<WalletRow> {
    let wallet_id = write_unit::write_with(db_path, Setup::new().prepare(ensure_wallet_profile_schema).foreign_keys(), |tx| {

        let name = payload.name.trim();
        if name.is_empty() {
            return Err("Wallet name is required".to_owned());
        }
        if name.chars().count() > 100 {
            return Err("Wallet name must be 100 characters or fewer".to_owned());
        }
        if wallet_name_exists_in_tx(tx, name)? {
            return Err(format!("Wallet name already exists: {name}"));
        }
        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        let initial_balance_minor = to_minor_units(&payload.initial_balance)?;
        if initial_balance_minor < 0 {
            return Err("Initial balance must be zero or a positive number".to_owned());
        }
        let initial_balance = quantize_money_text(&payload.initial_balance)?
            .parse::<f64>()
            .map_err(|_| "invalid initial_balance".to_owned())?;
        let normalized_color = normalize_wallet_color_in_tx(tx, color)?;
        let normalized_icon = normalize_wallet_icon(icon)?;
        let is_first_wallet = tx
            .query_row("SELECT COUNT(*) FROM wallets", [], |row| {
                row.get::<_, i64>(0)
            })
            .map_err(sqlite_err)?
            == 0;

        tx.execute(
            "INSERT INTO wallets (
                name,
                currency,
                initial_balance,
                initial_balance_minor,
                system,
                allow_negative,
                is_active,
                color,
                icon
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)",
            (
                name,
                currency.as_str(),
                initial_balance,
                initial_balance_minor,
                i64::from(is_first_wallet),
                i64::from(payload.allow_negative),
                normalized_color.as_str(),
                normalized_icon.as_str(),
            ),
        )
        .map_err(sqlite_err)?;
        let wallet_id = tx.last_insert_rowid();
        Ok(wallet_id)
    })?.value;
    wallet_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == wallet_id)
        .ok_or_else(|| format!("Wallet not found: {wallet_id}"))
}

pub fn update_wallet_profile(
    db_path: &str,
    payload: &WalletProfileUpdatePayload,
) -> StorageResult<WalletRow> {
    if payload.wallet_id <= 0 {
        return Err("Wallet id is required".to_owned());
    }
    write_unit::write_with(db_path, Setup::new().prepare(ensure_wallet_profile_schema).foreign_keys(), |tx| {
        let name = payload.name.trim();
        if name.is_empty() {
            return Err("Wallet name is required".to_owned());
        }
        if name.chars().count() > 100 {
            return Err("Wallet name must be 100 characters or fewer".to_owned());
        }
        let exists: Option<i64> = tx
            .query_row(
                "SELECT id FROM wallets WHERE id = ?1",
                [payload.wallet_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if exists.is_none() {
            return Err(format!("Wallet not found: {}", payload.wallet_id));
        }
        let duplicate: Option<i64> = tx
            .query_row(
                "SELECT id FROM wallets WHERE LOWER(TRIM(name)) = LOWER(?1) AND id <> ?2 LIMIT 1",
                (name, payload.wallet_id),
                |row| row.get(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if duplicate.is_some() {
            return Err(format!("Wallet name already exists: {name}"));
        }
        let color = normalize_wallet_color(&payload.color)?;
        let icon = normalize_wallet_icon(&payload.icon)?;
        tx.execute(
            "UPDATE wallets SET name = ?1, color = ?2, icon = ?3, allow_negative = ?4 WHERE id = ?5",
            (
                name,
                color.as_str(),
                icon.as_str(),
                i64::from(payload.allow_negative),
                payload.wallet_id,
            ),
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    wallet_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == payload.wallet_id)
        .ok_or_else(|| format!("Wallet not found: {}", payload.wallet_id))
}

pub fn wallet_color_palette() -> Vec<String> {
    TAG_PALETTE.iter().map(|color| (*color).to_owned()).collect()
}

pub fn wallet_icon_catalog() -> Vec<String> {
    WALLET_ICON_KEYS.iter().map(|icon| (*icon).to_owned()).collect()
}

pub fn set_system_wallet_initial_balance(
    db_path: &str,
    initial_balance_text: &str,
) -> StorageResult<WalletRow> {
    let wallet_name = wallet_list_rows(db_path)?
        .into_iter()
        .find(|row| row.system)
        .map(|row| row.name)
        .unwrap_or_else(|| "Main Wallet".to_owned());
    set_system_wallet_details(db_path, &wallet_name, initial_balance_text)
}

pub fn set_system_wallet_details(
    db_path: &str,
    wallet_name: &str,
    initial_balance_text: &str,
) -> StorageResult<WalletRow> {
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
    let wallet_id = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        let wallet_id: i64 = tx
            .query_row(
                "SELECT id FROM wallets WHERE system = 1 OR id = 1 ORDER BY system DESC, id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .map_err(sqlite_err)?;
        let history_count: i64 = tx
            .query_row(
                "SELECT (SELECT COUNT(*) FROM records) + (SELECT COUNT(*) FROM transfers)",
                [],
                |row| row.get(0),
            )
            .map_err(sqlite_err)?;
        if history_count > 0 {
            return Err("System wallet balance can only be set before operations exist".to_owned());
        }
        tx.execute(
            "UPDATE wallets SET name = ?1, initial_balance = ?2, initial_balance_minor = ?3 WHERE id = ?4",
            (wallet_name, initial_balance, initial_balance_minor, wallet_id),
        )
        .map_err(sqlite_err)?;
        Ok(wallet_id)
    })?.value;
    wallet_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == wallet_id)
        .ok_or_else(|| format!("Wallet not found: {wallet_id}"))
}

pub(crate) fn wallet_name_exists_in_tx(tx: &rusqlite::Transaction<'_>, name: &str) -> StorageResult<bool> {
    tx.query_row(
        "SELECT 1 FROM wallets WHERE LOWER(TRIM(name)) = LOWER(?1) LIMIT 1",
        [name],
        |_| Ok(()),
    )
    .optional()
    .map(|row| row.is_some())
    .map_err(sqlite_err)
}

pub fn delete_wallet(db_path: &str, wallet_id: i64) -> StorageResult<WalletDeleteResult> {
    if wallet_id <= 0 {
        return Err("Wallet id is required".to_owned());
    }
    let action = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        let wallet = tx
            .query_row(
                "SELECT system, is_active FROM wallets WHERE id = ?1",
                [wallet_id],
                |row| Ok((row.get::<_, i64>(0)? != 0, row.get::<_, i64>(1)? != 0)),
            )
            .optional()
            .map_err(sqlite_err)?;
        let Some((system, active)) = wallet else {
            return Err(format!("Wallet not found: {wallet_id}"));
        };
        if system {
            return Err("System wallet cannot be deleted".to_owned());
        }
        if !active {
            return Err(format!("Wallet already inactive: {wallet_id}"));
        }

        let balance_minor = wallet_native_balance_minor_in_tx(tx, wallet_id)?;
        if balance_minor != 0 {
            return Err("Wallet with non-zero balance cannot be deleted".to_owned());
        }

        let history_count = wallet_history_count_in_tx(tx, wallet_id)?;
        let action = if history_count == 0 {
            tx.execute("DELETE FROM wallets WHERE id = ?1", [wallet_id])
                .map_err(sqlite_err)?;
            reset_sqlite_sequence_to_max_id_in_tx(tx, "wallets")?;
            "hard_deleted"
        } else {
            tx.execute(
                "UPDATE wallets SET is_active = 0 WHERE id = ?1",
                [wallet_id],
            )
            .map_err(sqlite_err)?;
            "soft_deleted"
        };
        Ok(action)
    })?.value;
    Ok(WalletDeleteResult {
        wallet_id,
        action: action.to_owned(),
    })
}

/// A wallet's balance at the current rates, before rounding to minor units.
pub(crate) struct WalletCurrentBalance {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) initial: CurrentAmount,
    pub(crate) total: CurrentSum,
}

fn current_rate_of(rates: &HashMap<String, f64>, currency: &str) -> Option<f64> {
    rates.get(&currency.trim().to_uppercase()).copied()
}

fn signed_current_amount(record_type: &str, amount_minor: i64, rate: f64) -> CurrentAmount {
    let amount = CurrentAmount::at_rate(amount_minor, rate);
    if record_type == "expense" || record_type == "mandatory_expense" {
        amount.negated()
    } else {
        amount
    }
}

/// Active wallets' balances in the base currency at the current rates, unrounded, so
/// callers that add several wallets round only the total.
pub(crate) fn wallet_current_balances(db_path: &str) -> StorageResult<Vec<WalletCurrentBalance>> {
    wallet_current_balances_with(db_path, |currency| {
        Err(format!("Current wallet rate is unavailable for currency {currency}"))
    })
}

/// The same; `without_rate` hears of every currency that has no rate and decides whether
/// to stop or to go on without the amounts in it.
pub(crate) fn wallet_current_balances_with(
    db_path: &str,
    mut without_rate: impl FnMut(&str) -> StorageResult<()>,
) -> StorageResult<Vec<WalletCurrentBalance>> {
    let rates = current_currency_rates(db_path)?;
    let conn = open_sqlite_connection(db_path)?;
    let wallets = wallet_list_rows(db_path)?
        .into_iter()
        .filter(|wallet| wallet.is_active)
        .collect::<Vec<_>>();
    let mut stmt = conn
        .prepare(
            "SELECT type, amount_original, amount_original_minor, currency FROM records WHERE wallet_id = ?1",
        )
        .map_err(sqlite_err)?;
    let mut result = Vec::with_capacity(wallets.len());
    for wallet in wallets {
        let initial = match current_rate_of(&rates, &wallet.currency) {
            Some(rate) => CurrentAmount::at_rate(wallet.initial_balance, rate),
            None => {
                without_rate(&wallet.currency)?;
                CurrentAmount::base(0)
            }
        };
        let mut total = CurrentSum::default();
        total.add(initial);
        let rows = stmt
            .query_map([wallet.id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    money_minor_from_sql_row(row, 1, 2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(sqlite_err)?;
        for row in rows {
            let (record_type, amount, currency) = row.map_err(sqlite_err)?;
            match current_rate_of(&rates, &currency) {
                Some(rate) => total.add(signed_current_amount(&record_type, amount, rate)),
                None => without_rate(&currency)?,
            }
        }
        result.push(WalletCurrentBalance {
            id: wallet.id,
            name: wallet.name,
            initial,
            total,
        });
    }
    Ok(result)
}

/// Opening balances in the base currency, in minor units: of one wallet, or of all active
/// ones. As in the Python contract (`wallet_initial_balance_base`), each wallet's balance
/// is converted at its current rate and rounded before the wallets are added up. Rates are
/// read only when a wallet in another currency has an opening balance.
pub(crate) fn initial_balance_base_minor(
    db_path: &str,
    conn: &Connection,
    wallet_id: Option<i64>,
) -> StorageResult<i64> {
    let wallets = {
        let mut stmt = conn
            .prepare(
                "SELECT COALESCE(initial_balance_minor, CAST(ROUND(initial_balance * 100.0) AS INTEGER), 0),
                        UPPER(TRIM(currency))
                 FROM wallets
                 WHERE (?1 IS NULL AND is_active = 1) OR id = ?1",
            )
            .map_err(sqlite_err)?;
        stmt.query_map([wallet_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_err)?
    };
    if let Some(wallet_id) = wallet_id
        && wallets.is_empty()
    {
        return Err(format!("Wallet not found: {wallet_id}"));
    }
    let base = base_currency_code_in_tx(conn)?;
    let mut rates: Option<HashMap<String, f64>> = None;
    let mut total = 0;
    for (initial_minor, currency) in wallets {
        if initial_minor == 0 || currency.eq_ignore_ascii_case(&base) {
            total += initial_minor;
            continue;
        }
        let rates = match &mut rates {
            Some(rates) => rates,
            empty => empty.insert(current_currency_rates(db_path)?),
        };
        let rate = current_rate_of(rates, &currency)
            .ok_or_else(|| format!("Current wallet rate is unavailable for currency {currency}"))?;
        total += CurrentAmount::at_rate(initial_minor, rate).minor();
    }
    Ok(total)
}

/// Active wallets in the base currency at the current rates. The balance (initial plus
/// change) is the exact total rounded once; the change is that balance minus the
/// rounded initial balance.
pub fn wallet_current_balance_rows(db_path: &str) -> StorageResult<Vec<WalletBalanceRow>> {
    let base = base_currency_code(db_path)?;
    Ok(wallet_current_balances(db_path)?
        .into_iter()
        .map(|wallet| {
            let initial = wallet.initial.minor();
            (
                wallet.id,
                wallet.name,
                base.clone(),
                initial,
                wallet.total.minor() - initial,
            )
        })
        .collect())
}

pub fn wallet_current_balance_series(
    db_path: &str,
    end_date: (i32, i32, i32),
    days: u32,
) -> StorageResult<Vec<WalletBalanceSeriesRow>> {
    let days = days.clamp(1, 366) as i32;
    let start_date = add_days(end_date, 1 - days)
        .ok_or_else(|| "Wallet balance series start date is out of range".to_owned())?;
    let mut window = Vec::with_capacity(days as usize);
    let mut cursor = start_date;
    for _ in 0..days {
        window.push(ymd_text(cursor));
        cursor = add_days(cursor, 1)
            .ok_or_else(|| "Wallet balance series date is out of range".to_owned())?;
    }
    let start_text = window.first().cloned().unwrap_or_default();

    let rates = current_currency_rates(db_path)?;
    let base = base_currency_code(db_path)?;
    let conn = open_sqlite_connection(db_path)?;
    let wallets = wallet_list_rows(db_path)?
        .into_iter()
        .filter(|wallet| wallet.is_active)
        .collect::<Vec<_>>();
    let rate_of = |currency: &str| current_rate_of(&rates, currency);
    let mut stmt = conn
        .prepare(
            "SELECT date, type, amount_original, amount_original_minor, currency \
             FROM records WHERE wallet_id = ?1 ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let mut result = Vec::with_capacity(wallets.len());
    for wallet in wallets {
        let rows = stmt
            .query_map([wallet.id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    money_minor_from_sql_row(row, 2, 3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sqlite_err)?;
        let Some(wallet_rate) = rate_of(&wallet.currency) else {
            result.push(WalletBalanceSeriesRow {
                wallet_id: wallet.id,
                currency: base.clone(),
                points: Vec::new(),
            });
            continue;
        };
        // Integer arithmetic, so the last point is exactly the balance shown next to the
        // sparkline whatever order the records are added in.
        let mut dated = Vec::with_capacity(rows.len());
        let mut missing_rate = false;
        for (date, record_type, amount, currency) in rows {
            let Some(rate) = rate_of(&currency) else {
                missing_rate = true;
                break;
            };
            dated.push((date, signed_current_amount(&record_type, amount, rate)));
        }
        if missing_rate {
            result.push(WalletBalanceSeriesRow {
                wallet_id: wallet.id,
                currency: base.clone(),
                points: Vec::new(),
            });
            continue;
        }
        dated.sort_by(|left, right| left.0.cmp(&right.0));
        let mut running = CurrentSum::default();
        running.add(CurrentAmount::at_rate(
            wallet.initial_balance,
            wallet_rate,
        ));
        let mut next = 0;
        while next < dated.len() && dated[next].0 < start_text {
            running.add(dated[next].1);
            next += 1;
        }
        let mut points = Vec::with_capacity(window.len());
        for day in &window {
            while next < dated.len() && dated[next].0.as_str() <= day.as_str() {
                running.add(dated[next].1);
                next += 1;
            }
            points.push((day.clone(), running.minor()));
        }
        // The last day also takes records dated after it, as the balance does.
        while next < dated.len() {
            running.add(dated[next].1);
            next += 1;
        }
        if let Some(last) = points.last_mut() {
            last.1 = running.minor();
        }
        result.push(WalletBalanceSeriesRow {
            wallet_id: wallet.id,
            currency: base.clone(),
            points,
        });
    }
    Ok(result)
}

pub(crate) fn active_wallet_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
    role: &str,
) -> StorageResult<TransferWallet> {
    let wallet = tx
        .query_row(
            "SELECT id, allow_negative, is_active FROM wallets WHERE id = ?1",
            [wallet_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)? != 0,
                    row.get::<_, i64>(2)? != 0,
                ))
            },
        )
        .optional()
        .map_err(sqlite_err)?;
    let Some((id, allow_negative, is_active)) = wallet else {
        return Err(format!("Transfer {role} wallet not found"));
    };
    if !is_active {
        return Err(format!("Transfer {role} wallet is inactive"));
    }
    Ok(TransferWallet { id, allow_negative })
}

pub(crate) fn wallet_native_balance_minor_in_tx(
    tx: &Connection,
    wallet_id: i64,
) -> StorageResult<i64> {
    wallet_native_balance_minor_filtered_in_tx(tx, wallet_id, None)
}

/// Balance of a wallet in its own currency, in minor units.
///
/// Records in the wallet's currency count exactly. A record in another
/// currency is converted at the current rates, as `wallet_current_balance_rows`
/// does, so the funds check agrees with the balance the user sees.
pub(crate) fn wallet_native_balance_minor_filtered_in_tx(
    tx: &Connection,
    wallet_id: i64,
    excluded_transfer_id: Option<i64>,
) -> StorageResult<i64> {
    let (initial_minor, wallet_currency) = tx
        .query_row(
            "SELECT COALESCE(initial_balance_minor, CAST(ROUND(initial_balance * 100.0) AS INTEGER), 0),
                    UPPER(TRIM(currency))
             FROM wallets
             WHERE id = ?1",
            [wallet_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(sqlite_err)?;
    let signed_expr = signed_minor_amount_expr("amount_original", "type");
    let transfer_id = excluded_transfer_id.unwrap_or(0);
    let marker = format!("[transfer:{transfer_id}]");
    let sql = format!(
        "SELECT UPPER(TRIM(currency)), COALESCE(SUM({signed_expr}), 0)
         FROM records
         WHERE wallet_id = ?1
           AND (?2 = 0 OR transfer_id IS NULL OR transfer_id != ?2)
           AND (?2 = 0 OR NOT (transfer_id IS NULL AND note = ?3))
         GROUP BY UPPER(TRIM(currency))"
    );
    let sums = {
        let mut stmt = tx.prepare(&sql).map_err(sqlite_err)?;
        stmt.query_map((wallet_id, transfer_id, marker.as_str()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(sqlite_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_err)?
    };
    let mut balance_minor = initial_minor;
    let mut rate_context: Option<(String, String, String)> = None;
    for (currency, sum_minor) in sums {
        if currency == wallet_currency || sum_minor == 0 {
            balance_minor += sum_minor;
            continue;
        }
        if rate_context.is_none() {
            let base = base_currency_code_in_tx(tx)?;
            let (year, month, day) = current_local_date();
            let today = format!("{year:04}-{month:02}-{day:02}");
            let wallet_rate = resolve_currency_rate_in_tx(tx, &base, &wallet_currency, &today)?;
            rate_context = Some((base, today, wallet_rate));
        }
        let (base, today, wallet_rate) = rate_context.as_ref().expect("rate context is set");
        let record_rate = resolve_currency_rate_in_tx(tx, base, &currency, today)?;
        balance_minor += convert_minor_units_by_rate_ratio(sum_minor, &record_rate, wallet_rate)?;
    }
    Ok(balance_minor)
}

pub(crate) fn wallet_history_count_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
) -> StorageResult<i64> {
    let records_count = tx
        .query_row(
            "SELECT COUNT(*) FROM records WHERE wallet_id = ?1",
            [wallet_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(sqlite_err)?;
    let transfer_count = tx
        .query_row(
            "SELECT COUNT(*) FROM transfers WHERE from_wallet_id = ?1 OR to_wallet_id = ?1",
            [wallet_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(sqlite_err)?;
    let mandatory_count = tx
        .query_row(
            "SELECT COUNT(*) FROM mandatory_expenses WHERE wallet_id = ?1",
            [wallet_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(sqlite_err)?;
    Ok(records_count + transfer_count + mandatory_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn balance_rows_return_active_wallets_only() {
        let db_path = create_balance_test_db();
        let rows = wallet_balance_rows(&db_path, Some("2026-01-03")).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0],
            (1, "Cash".to_owned(), "KZT".to_owned(), 100000, 15000)
        );
        assert_eq!(
            rows[1],
            (2, "Card".to_owned(), "KZT".to_owned(), 50000, -2500)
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
                allow_negative: true,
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
            (1, "Cash".to_owned(), "KZT".to_owned(), 100000, -15000)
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
        assert_eq!(wallet.initial_balance, 1001);
        assert!(!wallet.system);
        assert!(wallet.allow_negative);
        assert!(wallet.is_active);
        assert_eq!(
            wallet_balance_rows(&db_path, None)
                .unwrap()
                .into_iter()
                .find(|row| row.0 == wallet.id)
                .unwrap(),
            (4, "Savings".to_owned(), "KZT".to_owned(), 1001, 0)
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
        assert_eq!(series.points[0], ("2026-02-14".to_owned(), 120000));
        let at = |date: &str| {
            series
                .points
                .iter()
                .find(|point| point.0 == date)
                .map(|point| point.1)
                .unwrap()
        };
        assert_eq!(at("2026-03-04"), 120000);
        assert_eq!(at("2026-03-05"), 115000);
        assert_eq!(at("2026-03-14"), 112500);
        assert_eq!(
            series.points.last().unwrap(),
            &("2026-03-15".to_owned(), 122500)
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
        assert!(series.points.iter().all(|point| point.1 == 30000));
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
        assert_eq!(created.amount_original, 12551);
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
            (1, "Cash".to_owned(), "KZT".to_owned(), 100000, -27551)
        );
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
                allow_negative: true,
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
                allow_negative: true,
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
                allow_negative: true,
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
                allow_negative: true,
            },
        )
        .unwrap_err();
        assert!(invalid_color.contains("Unsupported wallet color"));

        remove_test_db(&db_path);
    }

    #[test]
    fn negative_balance_can_be_allowed_and_forbidden_for_an_existing_wallet() {
        let db_path = create_balance_test_db();
        let allow = |allow_negative| {
            update_wallet_profile(
                &db_path,
                &WalletProfileUpdatePayload {
                    wallet_id: 1,
                    name: "Cash".to_owned(),
                    color: TAG_PALETTE[3].to_owned(),
                    icon: "cash".to_owned(),
                    allow_negative,
                },
            )
            .unwrap()
        };
        let mut expense = standalone_create_payload("2026-01-05", 1, "");
        expense.amount_original = "5000".to_owned();
        create_standalone_record(&db_path, &expense).unwrap_err();

        assert!(allow(true).allow_negative);
        create_standalone_record(&db_path, &expense).unwrap();

        // The debt stays; nothing more can be spent.
        assert!(!allow(false).allow_negative);
        expense.amount_original = "1".to_owned();
        assert_eq!(
            create_standalone_record(&db_path, &expense).unwrap_err(),
            "Insufficient funds in wallet"
        );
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
                allow_negative: false,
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
                allow_negative: true,
            },
        )
        .unwrap();
        assert_eq!(second.color, color);
        assert_eq!(wallet_icon_catalog(), WALLET_ICON_KEYS.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>());
        assert_eq!(wallet_color_palette(), TAG_PALETTE.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>());
        remove_test_db(&db_path);
    }

    #[test]
    fn current_balance_rounds_the_wallet_total_once() {
        let db_path = wallet_series_test_db("current_rounding");
        let base = base_currency_code(&db_path).unwrap();
        insert_series_wallet(&db_path, 10, "USD", 0.0, true);
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: base,
                currency: "USD".to_owned(),
                rate: "0.4".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        for day in ["2026-01-02", "2026-01-03", "2026-01-04"] {
            insert_series_record(&db_path, 10, "income", day, 0.01, "USD");
        }

        // Each income is 0.004 in the base currency; the balance is 0.012, shown as 0.01.
        let row = wallet_current_balance_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|row| row.0 == 10)
            .unwrap();
        assert_eq!(row.3 + row.4, 1);
        let rows = wallet_current_balance_series(&db_path, (2026, 1, 4), 3).unwrap();
        assert_eq!(
            series_for(&rows, 10).points.last(),
            Some(&("2026-01-04".to_owned(), 1))
        );
        remove_test_db(&db_path);
    }
}
