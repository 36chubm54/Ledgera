//! Wallets: profile, balances, balance series, create/update/delete.

use super::*;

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
        let initial_minor: i64 = row.get(3)?;
        let delta_minor: i64 = row.get(4)?;
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            minor_to_money_value(initial_minor),
            minor_to_money_value(delta_minor),
        ))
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
        let initial_minor: i64 = row.get(3)?;
        let delta_minor: i64 = row.get(4)?;
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            minor_to_money_value(initial_minor),
            minor_to_money_value(delta_minor),
        ))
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
                initial_balance: money_value_from_sql_row(row, 3, 4)?,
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
            "UPDATE wallets SET name = ?1, color = ?2, icon = ?3 WHERE id = ?4",
            (name, color.as_str(), icon.as_str(), payload.wallet_id),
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

pub fn wallet_current_balance_rows(db_path: &str) -> StorageResult<Vec<WalletBalanceRow>> {
    let rates = current_currency_rates(db_path)?;
    let base = base_currency_code(db_path)?;
    let conn = open_sqlite_connection(db_path)?;
    let wallets = wallet_list_rows(db_path)?
        .into_iter()
        .filter(|wallet| wallet.is_active)
        .collect::<Vec<_>>();
    let mut result = Vec::with_capacity(wallets.len());
    for wallet in wallets {
        let wallet_rate = rates
            .get(&wallet.currency.trim().to_uppercase())
            .copied()
            .ok_or_else(|| {
                format!(
                    "Current wallet rate is unavailable for currency {}",
                    wallet.currency
                )
            })?;
        let initial_base = wallet.initial_balance * wallet_rate;
        let mut stmt = conn.prepare(
            "SELECT type, amount_original, amount_original_minor, currency FROM records WHERE wallet_id = ?1",
        ).map_err(sqlite_err)?;
        let rows = stmt
            .query_map([wallet.id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    money_value_from_sql_row(row, 1, 2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(sqlite_err)?;
        let mut delta_base = 0.0;
        for row in rows {
            let (record_type, amount, currency) = row.map_err(sqlite_err)?;
            let rate = rates
                .get(&currency.trim().to_uppercase())
                .copied()
                .ok_or_else(|| {
                    format!(
                        "Current wallet rate is unavailable for currency {}",
                        currency
                    )
                })?;
            let signed = if record_type == "expense" || record_type == "mandatory_expense" {
                -amount
            } else {
                amount
            };
            delta_base += signed * rate;
        }
        result.push((
            wallet.id,
            wallet.name,
            base.clone(),
            initial_base,
            delta_base,
        ));
    }
    Ok(result)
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
    let rate_of = |currency: &str| rates.get(&currency.trim().to_uppercase()).copied();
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
                    money_value_from_sql_row(row, 2, 3)?,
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
        // Same arithmetic and summation order as `wallet_current_balance_rows`, so the
        // last point matches the balance shown next to the sparkline exactly.
        let mut total_delta = 0.0;
        let mut dated = Vec::with_capacity(rows.len());
        let mut missing_rate = false;
        for (date, record_type, amount, currency) in rows {
            let Some(rate) = rate_of(&currency) else {
                missing_rate = true;
                break;
            };
            let signed = if record_type == "expense" || record_type == "mandatory_expense" {
                -amount
            } else {
                amount
            };
            total_delta += signed * rate;
            dated.push((date, signed * rate));
        }
        if missing_rate {
            result.push(WalletBalanceSeriesRow {
                wallet_id: wallet.id,
                currency: base.clone(),
                points: Vec::new(),
            });
            continue;
        }
        let initial_base = wallet.initial_balance * wallet_rate;
        dated.sort_by(|left, right| left.0.cmp(&right.0));
        let mut running = initial_base;
        let mut next = 0;
        while next < dated.len() && dated[next].0 < start_text {
            running += dated[next].1;
            next += 1;
        }
        let mut points = Vec::with_capacity(window.len());
        for day in &window {
            while next < dated.len() && dated[next].0.as_str() <= day.as_str() {
                running += dated[next].1;
                next += 1;
            }
            points.push((day.clone(), running));
        }
        if let Some(last) = points.last_mut() {
            last.1 = initial_base + total_delta;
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
    tx: &rusqlite::Transaction<'_>,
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
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
    excluded_transfer_id: Option<i64>,
) -> StorageResult<i64> {
    let (initial_minor, wallet_currency) = tx
        .query_row(
            "SELECT COALESCE(initial_balance_minor, CAST(ROUND(initial_balance * 100.0) AS INTEGER), 0),
                    UPPER(TRIM(currency))
             FROM wallets
             WHERE id = ?1 AND is_active = 1",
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
