//! Transfers between wallets, in the base currency and across currencies, with commission records.

use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub fn transfer_list_rows(db_path: &str) -> StorageResult<Vec<TransferRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                id,
                from_wallet_id,
                to_wallet_id,
                date,
                amount_original,
                amount_original_minor,
                currency,
                rate_at_operation,
                rate_at_operation_text,
                amount_base,
                amount_base_minor,
                note
             FROM transfers
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(TransferRow {
                id: row.get(0)?,
                from_wallet_id: row.get(1)?,
                to_wallet_id: row.get(2)?,
                date: row.get(3)?,
                amount_original: money_minor_from_sql_row(row, 4, 5)?,
                currency: row.get(6)?,
                rate_at_operation: rate_value_from_sql_row(row, 7, 8)?,
                amount_base: money_minor_from_sql_row(row, 9, 10)?,
                note: row.get(11)?,
            })
        })
        .map_err(sqlite_err)?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(sqlite_err)?);
    }
    Ok(result)
}

pub fn transfer_get_row(db_path: &str, transfer_id: i64) -> StorageResult<Option<TransferRow>> {
    if transfer_id <= 0 {
        return Ok(None);
    }
    Ok(transfer_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == transfer_id))
}

pub fn transfer_id_by_record_index(db_path: &str, index: i64) -> StorageResult<Option<i64>> {
    if index < 0 {
        return Ok(None);
    }
    let conn = open_sqlite_connection(db_path)?;
    conn.query_row(
        "SELECT transfer_id
         FROM records
         ORDER BY id
         LIMIT 1 OFFSET ?1",
        [index],
        |row| row.get::<_, Option<i64>>(0),
    )
    .optional()
    .map_err(sqlite_err)
    .map(|value| value.flatten())
}

pub fn create_transfer(
    db_path: &str,
    payload: &TransferCreatePayload,
) -> StorageResult<TransferRow> {
    let transfer_id = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        if payload.from_wallet_id <= 0 || payload.to_wallet_id <= 0 {
            return Err("Transfer wallets are required".to_owned());
        }
        if payload.from_wallet_id == payload.to_wallet_id {
            return Err("Transfer wallets must be different".to_owned());
        }
        if payload.date.trim().is_empty() {
            return Err("Transfer date is required".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;

        let from_wallet = active_wallet_in_tx(tx, payload.from_wallet_id, "source")?;
        active_wallet_in_tx(tx, payload.to_wallet_id, "target")?;
        let source_wallet_currency = wallet_currency_in_tx(tx, from_wallet.id)?;
        let target_wallet_currency = wallet_currency_in_tx(tx, payload.to_wallet_id)?;
        if source_wallet_currency != target_wallet_currency {
            return Err("Wallet currencies differ; use a currency transfer".to_owned());
        }

        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        if currency != source_wallet_currency {
            return Err("Transfer currency must match both wallet currencies".to_owned());
        }
        let commission_currency = if payload.commission_currency.trim().is_empty() {
            source_wallet_currency.clone()
        } else {
            payload.commission_currency.trim().to_uppercase()
        };
        validate_currency_code(&commission_currency)?;
        if commission_currency != source_wallet_currency {
            return Err("Commission currency must match the wallet currency".to_owned());
        }

        let amount_minor = to_minor_units(&payload.amount)?;
        if amount_minor <= 0 {
            return Err("Transfer amount must be positive".to_owned());
        }
        let commission_text = payload.commission_amount.trim();
        let commission_minor = if commission_text.is_empty() {
            0
        } else {
            to_minor_units(commission_text)?
        };
        if commission_minor < 0 {
            return Err("Commission amount must be non-negative".to_owned());
        }
        if !from_wallet.allow_negative {
            let balance_minor = wallet_native_balance_minor_in_tx(tx, payload.from_wallet_id)?;
            if balance_minor - amount_minor - commission_minor < 0 {
                return Err("Insufficient funds in source wallet".to_owned());
            }
        }

        let amount_text = quantize_money_text(&payload.amount)?;
        let amount_value = amount_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer amount".to_owned())?;
        let commission_value = if commission_minor > 0 {
            quantize_money_text(commission_text)?
                .parse::<f64>()
                .map_err(|_| "invalid commission amount".to_owned())?
        } else {
            0.0
        };
        let base_currency = base_currency_code_in_tx(tx)?;
        let rate_text = quantize_rate_text(&resolve_currency_rate_in_tx(
            tx,
            &base_currency,
            &currency,
            payload.date.trim(),
        )?)?;
        let rate_value = rate_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer rate".to_owned())?;
        let amount_base_minor = convert_minor_units_by_rate_ratio(amount_minor, &rate_text, "1")?;
        let commission_base_minor =
            convert_minor_units_by_rate_ratio(commission_minor, &rate_text, "1")?;
        let note = payload.note.trim();

        tx.execute(
            "INSERT INTO transfers (
                from_wallet_id,
                to_wallet_id,
                date,
                amount_original,
                amount_original_minor,
                currency,
                rate_at_operation,
                rate_at_operation_text,
                amount_base,
                amount_base_minor,
                note
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            (
                payload.from_wallet_id,
                payload.to_wallet_id,
                payload.date.trim(),
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
            ),
        )
        .map_err(sqlite_err)?;
        let transfer_id = tx.last_insert_rowid();

        insert_transfer_record_in_tx(
            tx,
            "expense",
            payload.date.trim(),
            payload.from_wallet_id,
            Some(transfer_id),
            amount_value,
            amount_minor,
            currency.as_str(),
            rate_value,
            rate_text.as_str(),
            amount_base_minor,
            "Transfer",
            note,
        )?;
        insert_transfer_record_in_tx(
            tx,
            "income",
            payload.date.trim(),
            payload.to_wallet_id,
            Some(transfer_id),
            amount_value,
            amount_minor,
            currency.as_str(),
            rate_value,
            rate_text.as_str(),
            amount_base_minor,
            "Transfer",
            note,
        )?;
        if commission_minor > 0 {
            insert_transfer_record_in_tx(
                tx,
                "expense",
                payload.date.trim(),
                payload.from_wallet_id,
                None,
                commission_value,
                commission_minor,
                commission_currency.as_str(),
                rate_value,
                rate_text.as_str(),
                commission_base_minor,
                "Commission",
                &format!("[transfer:{transfer_id}]"),
            )?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(transfer_id)
    })?.value;
    transfer_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == transfer_id)
        .ok_or_else(|| format!("Transfer not found: {transfer_id}"))
}

pub fn update_transfer(
    db_path: &str,
    transfer_id: i64,
    payload: &TransferUpdatePayload,
) -> StorageResult<TransferRow> {
    if transfer_id <= 0 {
        return Err("Transfer id is required".to_owned());
    }
    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        if payload.from_wallet_id <= 0 || payload.to_wallet_id <= 0 {
            return Err("Transfer wallets are required".to_owned());
        }
        if payload.from_wallet_id == payload.to_wallet_id {
            return Err("Transfer wallets must be different".to_owned());
        }
        if payload.date.trim().is_empty() {
            return Err("Transfer date is required".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;

        let from_wallet = active_wallet_in_tx(tx, payload.from_wallet_id, "source")?;
        active_wallet_in_tx(tx, payload.to_wallet_id, "target")?;
        let source_wallet_currency = wallet_currency_in_tx(tx, from_wallet.id)?;
        let target_wallet_currency = wallet_currency_in_tx(tx, payload.to_wallet_id)?;
        if source_wallet_currency != target_wallet_currency {
            return Err("Wallet currencies differ; use a currency transfer".to_owned());
        }

        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        if currency != source_wallet_currency {
            return Err("Transfer currency must match both wallet currencies".to_owned());
        }

        let amount_minor = to_minor_units(&payload.amount)?;
        if amount_minor <= 0 {
            return Err("Transfer amount must be positive".to_owned());
        }
        let amount_text = quantize_money_text(&payload.amount)?;
        let amount_value = amount_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer amount".to_owned())?;
        let base_currency = base_currency_code_in_tx(tx)?;
        let rate_text = quantize_rate_text(&resolve_currency_rate_in_tx(
            tx,
            &base_currency,
            &currency,
            payload.date.trim(),
        )?)?;
        let rate_value = rate_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer rate".to_owned())?;
        let amount_base_minor = convert_minor_units_by_rate_ratio(amount_minor, &rate_text, "1")?;
        let note = payload.note.trim();

        let existing = tx
            .query_row(
                "SELECT id FROM transfers WHERE id = ?1",
                [transfer_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if existing.is_none() {
            return Err(format!("Transfer not found: {transfer_id}"));
        }

        let linked = transfer_linked_record_ids_in_tx(tx, transfer_id)?;
        let commission_marker = format!("[transfer:{transfer_id}]");
        let money_before = transfer_money_by_wallet_in_tx(tx, transfer_id, &commission_marker)?;

        tx.execute(
            "UPDATE transfers
             SET from_wallet_id = ?1,
                 to_wallet_id = ?2,
                 date = ?3,
                 amount_original = ?4,
                 amount_original_minor = ?5,
                 currency = ?6,
                 rate_at_operation = ?7,
                 rate_at_operation_text = ?8,
                 amount_base = ?9,
                 amount_base_minor = ?10,
                 note = ?11
             WHERE id = ?12",
            (
                payload.from_wallet_id,
                payload.to_wallet_id,
                payload.date.trim(),
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
                transfer_id,
            ),
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "UPDATE records
             SET date = ?1,
                 wallet_id = ?2,
                 amount_original = ?3,
                 amount_original_minor = ?4,
                 currency = ?5,
                 rate_at_operation = ?6,
                 rate_at_operation_text = ?7,
                 amount_base = ?8,
                 amount_base_minor = ?9,
                 category = 'Transfer',
                 note = ?10
             WHERE id = ?11",
            (
                payload.date.trim(),
                payload.from_wallet_id,
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
                linked.expense_record_id,
            ),
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "UPDATE records
             SET date = ?1,
                 wallet_id = ?2,
                 amount_original = ?3,
                 amount_original_minor = ?4,
                 currency = ?5,
                 rate_at_operation = ?6,
                 rate_at_operation_text = ?7,
                 amount_base = ?8,
                 amount_base_minor = ?9,
                 category = 'Transfer',
                 note = ?10
             WHERE id = ?11",
            (
                payload.date.trim(),
                payload.to_wallet_id,
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
                linked.income_record_id,
            ),
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "UPDATE records
             SET date = ?1,
                 wallet_id = ?2
             WHERE transfer_id IS NULL
               AND note = ?3",
            (
                payload.date.trim(),
                payload.from_wallet_id,
                commission_marker.as_str(),
            ),
        )
        .map_err(sqlite_err)?;

        // The commission keeps its amount; its base amount follows the new date's rate.
        let commission_rows = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, COALESCE(amount_original_minor, CAST(ROUND(amount_original * 100.0) AS INTEGER))
                     FROM records
                     WHERE transfer_id IS NULL AND note = ?1",
                )
                .map_err(sqlite_err)?;
            stmt.query_map([commission_marker.as_str()], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sqlite_err)?
        };
        for (record_id, original_minor) in commission_rows {
            let base_minor = convert_minor_units_by_rate_ratio(original_minor, &rate_text, "1")?;
            tx.execute(
                "UPDATE records
                 SET rate_at_operation = ?1,
                     rate_at_operation_text = ?2,
                     amount_base = ?3,
                     amount_base_minor = ?4
                 WHERE id = ?5",
                (
                    rate_value,
                    rate_text.as_str(),
                    base_minor as f64 / 100.0,
                    base_minor,
                    record_id,
                ),
            )
            .map_err(sqlite_err)?;
        }

        ensure_transfer_edit_is_funded_in_tx(tx, transfer_id, &commission_marker, &money_before)?;

        // A transfer first made as a currency transfer keeps its own source/target
        // columns; both wallets now share one currency, so they mirror the amount.
        if table_has_column(tx, "transfers", "source_currency")? {
            tx.execute(
                "UPDATE transfers
             SET source_amount_original = amount_original,
                 source_amount_original_minor = amount_original_minor,
                 source_currency = currency,
                 target_amount_original = amount_original,
                 target_amount_original_minor = amount_original_minor,
                 target_currency = currency,
                 conversion_rate = 1.0,
                 conversion_rate_text = ?1
             WHERE id = ?2
               AND (source_currency IS NOT NULL OR target_currency IS NOT NULL)",
                (quantize_rate_text("1")?.as_str(), transfer_id),
            )
            .map_err(sqlite_err)?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(())
    })?;
    transfer_get_row(db_path, transfer_id)?
        .ok_or_else(|| format!("Transfer not found: {transfer_id}"))
}

pub fn delete_transfer(db_path: &str, transfer_id: i64) -> StorageResult<bool> {
    if transfer_id <= 0 {
        return Err("Transfer id is required".to_owned());
    }
    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        let existing = tx
            .query_row(
                "SELECT id FROM transfers WHERE id = ?1",
                [transfer_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if existing.is_none() {
            return Err(format!("Transfer not found: {transfer_id}"));
        }
        delete_operations_in_tx(tx, &[], &[], &[transfer_id], 0)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "transfers")?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(())
    })?;
    Ok(true)
}

pub(crate) fn ensure_transfer_currency_columns_on_conn(conn: &Connection) -> StorageResult<()> {
    let columns = table_columns_for_connection(conn, "transfers")?;
    for (name, definition) in [
        ("source_amount_original", "REAL"),
        ("source_amount_original_minor", "INTEGER"),
        ("source_currency", "TEXT"),
        ("target_amount_original", "REAL"),
        ("target_amount_original_minor", "INTEGER"),
        ("target_currency", "TEXT"),
        ("conversion_rate", "REAL"),
        ("conversion_rate_text", "TEXT"),
    ] {
        if !columns.iter().any(|column| column == name) {
            conn.execute(
                &format!("ALTER TABLE transfers ADD COLUMN {name} {definition}"),
                [],
            )
            .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

pub(crate) fn table_columns_for_connection(conn: &Connection, table: &str) -> StorageResult<Vec<String>> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn ensure_transfer_currency_columns(tx: &rusqlite::Transaction<'_>) -> StorageResult<()> {
    let columns = table_columns_for_connection(tx, "transfers")?;
    for (name, definition) in [
        ("source_amount_original", "REAL"),
        ("source_amount_original_minor", "INTEGER"),
        ("source_currency", "TEXT"),
        ("target_amount_original", "REAL"),
        ("target_amount_original_minor", "INTEGER"),
        ("target_currency", "TEXT"),
        ("conversion_rate", "REAL"),
        ("conversion_rate_text", "TEXT"),
    ] {
        if !columns.iter().any(|column| column == name) {
            tx.execute(
                &format!("ALTER TABLE transfers ADD COLUMN {name} {definition}"),
                [],
            )
            .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

/// A stored rate text as f64 for the legacy REAL column, without panicking on bad text.
pub(crate) fn rate_text_value(text: &str) -> StorageResult<f64> {
    text.parse::<f64>()
        .map_err(|_| format!("Invalid currency rate: {text}"))
}

pub fn create_currency_transfer(
    db_path: &str,
    payload: &CurrencyTransferCreatePayload,
) -> StorageResult<CurrencyTransferRow> {
    let transfer_id = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        ensure_transfer_currency_columns(tx)?;
        if payload.from_wallet_id <= 0
            || payload.to_wallet_id <= 0
            || payload.from_wallet_id == payload.to_wallet_id
        {
            return Err("Transfer wallets must be different".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;
        let from_wallet = active_wallet_in_tx(tx, payload.from_wallet_id, "source")?;
        let to_wallet = active_wallet_in_tx(tx, payload.to_wallet_id, "target")?;
        let resolved = resolve_currency_transfer_in_tx(tx, payload, &from_wallet, &to_wallet)?;
        let source_currency = resolved.source_currency.clone();
        let target_currency = resolved.target_currency.clone();
        let source_rate_text = resolved.source_rate.clone();
        let target_rate_text = resolved.target_rate.clone();
        let conversion_rate_text = resolved.conversion_rate.clone();
        let base_currency = base_currency_code_in_tx(tx)?;
        let source_minor = resolved.source_amount_minor;
        let target_minor = resolved.target_amount_minor;
        let conversion_rate = conversion_rate_text
            .parse::<f64>()
            .map_err(|_| "Invalid conversion rate".to_owned())?;
        if source_minor <= 0 || target_minor <= 0 {
            return Err("Calculated transfer amounts must be positive".to_owned());
        }
        let source_base_minor =
            convert_minor_units_by_rate_ratio(source_minor, &source_rate_text, "1")?;
        let target_base_minor =
            convert_minor_units_by_rate_ratio(target_minor, &target_rate_text, "1")?;
        let validation = validate_currency_transfer_in_tx(tx, payload, &resolved, &from_wallet)?;
        let commission_minor = validation.commission_minor;
        let commission_currency = validation.commission_currency;
        let commission_base_minor = validation.commission_base_minor;
        let source_value = source_minor as f64 / 100.0;
        let target_value = target_minor as f64 / 100.0;
        tx.execute(
            "INSERT INTO transfers (from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor, currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, source_amount_original, source_amount_original_minor, source_currency, target_amount_original, target_amount_original_minor, target_currency, conversion_rate, conversion_rate_text, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?4, ?5, ?6, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![payload.from_wallet_id, payload.to_wallet_id, payload.date.trim(), source_value, source_minor, source_currency, rate_text_value(&source_rate_text)?, source_rate_text, source_base_minor as f64 / 100.0, source_base_minor, target_value, target_minor, target_currency, conversion_rate, conversion_rate_text, payload.note.trim()],
        ).map_err(sqlite_err)?;
        let transfer_id = tx.last_insert_rowid();
        insert_transfer_record_in_tx(
            tx,
            "expense",
            payload.date.trim(),
            payload.from_wallet_id,
            Some(transfer_id),
            source_value,
            source_minor,
            &source_currency,
            rate_text_value(&source_rate_text)?,
            &source_rate_text,
            source_base_minor,
            "Transfer",
            payload.note.trim(),
        )?;
        insert_transfer_record_in_tx(
            tx,
            "income",
            payload.date.trim(),
            payload.to_wallet_id,
            Some(transfer_id),
            target_value,
            target_minor,
            &target_currency,
            rate_text_value(&target_rate_text)?,
            &target_rate_text,
            target_base_minor,
            "Transfer",
            payload.note.trim(),
        )?;
        if commission_minor > 0 {
            let commission_rate = resolve_currency_rate_in_tx(
                tx,
                &base_currency,
                &commission_currency,
                payload.date.trim(),
            )?;
            insert_transfer_record_in_tx(
                tx,
                "expense",
                payload.date.trim(),
                payload.from_wallet_id,
                None,
                commission_minor as f64 / 100.0,
                commission_minor,
                &commission_currency,
                rate_text_value(&commission_rate)?,
                &commission_rate,
                commission_base_minor,
                "Commission",
                &format!("[transfer:{transfer_id}]"),
            )?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(transfer_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    conn.query_row(
        "SELECT id, from_wallet_id, to_wallet_id, date, source_amount_original, source_amount_original_minor, source_currency, target_amount_original, target_amount_original_minor, target_currency, conversion_rate_text, note FROM transfers WHERE id = ?1",
        [transfer_id],
        |row| {
            Ok(CurrencyTransferRow {
                id: row.get(0)?,
                from_wallet_id: row.get(1)?,
                to_wallet_id: row.get(2)?,
                date: row.get(3)?,
                source_amount: money_minor_from_sql_row(row, 4, 5)?,
                source_currency: row.get(6)?,
                target_amount: money_minor_from_sql_row(row, 7, 8)?,
                target_currency: row.get(9)?,
                conversion_rate: row.get(10)?,
                note: row.get(11)?,
            })
        },
    )
    .map_err(sqlite_err)
}

pub(crate) fn validate_currency_transfer_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payload: &CurrencyTransferCreatePayload,
    resolved: &ResolvedCurrencyTransfer,
    from_wallet: &TransferWallet,
) -> StorageResult<CurrencyTransferValidation> {
    let base_currency = base_currency_code_in_tx(tx)?;
    let commission_minor = if payload.commission_amount.trim().is_empty() {
        0
    } else {
        to_minor_units(&payload.commission_amount)?
    };
    if commission_minor < 0 {
        return Err("Commission amount must be non-negative".to_owned());
    }
    let commission_currency = if payload.commission_currency.trim().is_empty() {
        resolved.source_currency.clone()
    } else {
        payload.commission_currency.trim().to_uppercase()
    };
    validate_currency_code(&commission_currency)?;
    if commission_currency != resolved.source_currency {
        return Err("Commission currency must match the source wallet currency".to_owned());
    }
    let commission_base_minor = if commission_minor == 0 {
        0
    } else {
        let rate = resolve_currency_rate_in_tx(
            tx,
            &base_currency,
            &commission_currency,
            payload.date.trim(),
        )?;
        convert_minor_units_by_rate_ratio(commission_minor, &rate, "1")?
    };
    // Both amounts are in the source wallet's own currency, as is its balance.
    if !from_wallet.allow_negative
        && wallet_native_balance_minor_in_tx(tx, from_wallet.id)?
            < resolved.source_amount_minor + commission_minor
    {
        return Err("Insufficient funds in source wallet".to_owned());
    }
    Ok(CurrencyTransferValidation {
        commission_minor,
        commission_currency,
        commission_base_minor,
    })
}

pub(crate) fn resolve_currency_transfer_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payload: &CurrencyTransferCreatePayload,
    from_wallet: &TransferWallet,
    to_wallet: &TransferWallet,
) -> StorageResult<ResolvedCurrencyTransfer> {
    let source_currency = wallet_currency_in_tx(tx, from_wallet.id)?
        .trim()
        .to_uppercase();
    let target_currency = wallet_currency_in_tx(tx, to_wallet.id)?
        .trim()
        .to_uppercase();
    let amount_currency = payload.amount_currency.trim().to_uppercase();
    validate_currency_code(&source_currency)?;
    validate_currency_code(&target_currency)?;
    validate_currency_code(&amount_currency)?;
    if amount_currency != source_currency && amount_currency != target_currency {
        return Err("Amount currency must match one of the selected wallets".to_owned());
    }
    let base_currency = base_currency_code_in_tx(tx)?;
    let source_rate =
        resolve_currency_rate_in_tx(tx, &base_currency, &source_currency, payload.date.trim())?;
    let target_rate =
        resolve_currency_rate_in_tx(tx, &base_currency, &target_currency, payload.date.trim())?;
    let source_rate_value = source_rate
        .parse::<f64>()
        .map_err(|_| "Invalid source currency rate".to_owned())?;
    let target_rate_value = target_rate
        .parse::<f64>()
        .map_err(|_| "Invalid target currency rate".to_owned())?;
    let entered_minor = to_minor_units(&payload.amount)?;
    if entered_minor <= 0 {
        return Err("Transfer amount must be positive".to_owned());
    }
    let conversion_rate = source_rate_value / target_rate_value;
    let conversion_rate = normalize_currency_rate_text(&format_rate_text(conversion_rate))?;
    let (source_amount_minor, target_amount_minor) = if source_currency == target_currency {
        (entered_minor, entered_minor)
    } else if amount_currency == source_currency {
        (
            entered_minor,
            convert_minor_units_by_rate_ratio(entered_minor, &source_rate, &target_rate)?,
        )
    } else {
        (
            convert_minor_units_by_rate_ratio(entered_minor, &target_rate, &source_rate)?,
            entered_minor,
        )
    };
    if source_amount_minor <= 0 || target_amount_minor <= 0 {
        return Err("Calculated transfer amounts must be positive".to_owned());
    }
    Ok(ResolvedCurrencyTransfer {
        source_amount_minor,
        target_amount_minor,
        source_currency,
        target_currency,
        source_rate,
        target_rate,
        conversion_rate,
    })
}

pub fn currency_transfer_quote(
    db_path: &str,
    payload: &CurrencyTransferCreatePayload,
) -> StorageResult<CurrencyTransferQuoteRow> {
    let conn = open_sqlite_connection(db_path)?;
    let tx = conn.unchecked_transaction().map_err(sqlite_err)?;
    if payload.from_wallet_id <= 0
        || payload.to_wallet_id <= 0
        || payload.from_wallet_id == payload.to_wallet_id
    {
        return Err("Transfer wallets must be different".to_owned());
    }
    validate_ymd_date(payload.date.trim())?;
    let from_wallet = active_wallet_in_tx(&tx, payload.from_wallet_id, "source")?;
    let to_wallet = active_wallet_in_tx(&tx, payload.to_wallet_id, "target")?;
    let resolved = resolve_currency_transfer_in_tx(&tx, payload, &from_wallet, &to_wallet)?;
    validate_currency_transfer_in_tx(&tx, payload, &resolved, &from_wallet)?;
    Ok(CurrencyTransferQuoteRow {
        source_amount: resolved.source_amount_minor,
        source_currency: resolved.source_currency,
        target_amount: resolved.target_amount_minor,
        target_currency: resolved.target_currency,
        conversion_rate: resolved.conversion_rate,
        source_rate: resolved.source_rate,
        target_rate: resolved.target_rate,
    })
}

pub(crate) fn transfer_linked_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_id: i64,
) -> StorageResult<TransferLinkedRecordIds> {
    let mut stmt = tx
        .prepare("SELECT id, type FROM records WHERE transfer_id = ?1 ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([transfer_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?;
    let mut linked = Vec::new();
    for row in rows {
        linked.push(row.map_err(sqlite_err)?);
    }
    if linked.len() != 2 {
        return Err(format!(
            "Transfer integrity violated for #{transfer_id}: expected 2 linked records, got {}",
            linked.len()
        ));
    }
    let expense_record_id = linked
        .iter()
        .find_map(|(id, record_type)| (record_type == "expense").then_some(*id))
        .ok_or_else(|| {
            format!("Transfer integrity violated for #{transfer_id}: requires one expense and one income")
        })?;
    let income_record_id = linked
        .iter()
        .find_map(|(id, record_type)| (record_type == "income").then_some(*id))
        .ok_or_else(|| {
            format!("Transfer integrity violated for #{transfer_id}: requires one expense and one income")
        })?;
    Ok(TransferLinkedRecordIds {
        expense_record_id,
        income_record_id,
    })
}

pub(crate) fn ensure_transfer_exists_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_id: i64,
) -> StorageResult<()> {
    let exists = tx
        .query_row(
            "SELECT 1 FROM transfers WHERE id = ?1",
            [transfer_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(sqlite_err)?;
    if exists.is_some() {
        Ok(())
    } else {
        Err(format!("Transfer not found: {transfer_id}"))
    }
}

pub(crate) fn normalize_positive_ids(ids: &[i64], label: &str) -> StorageResult<Vec<i64>> {
    let mut unique = HashSet::new();
    let mut normalized = Vec::new();
    for id in ids {
        if *id <= 0 {
            return Err(format!("{label} id is required"));
        }
        if unique.insert(*id) {
            normalized.push(*id);
        }
    }
    normalized.sort_unstable();
    Ok(normalized)
}

pub(crate) fn all_transfer_ids_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<Vec<i64>> {
    let mut stmt = tx
        .prepare("SELECT id FROM transfers ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn transfer_commission_marker_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id: i64,
) -> StorageResult<Option<TransferCommissionMarker>> {
    let row = tx
        .query_row(
            "SELECT type, date, wallet_id, category, note
             FROM records
             WHERE id = ?1
               AND transfer_id IS NULL
               AND related_debt_id IS NULL",
            [record_id],
            |row| {
                Ok(TransferCommissionMarker {
                    record_type: row.get(0)?,
                    date: row.get(1)?,
                    wallet_id: row.get(2)?,
                    category: row.get(3)?,
                    note: row.get(4)?,
                })
            },
        )
        .optional()
        .map_err(sqlite_err)?;
    Ok(row.filter(|row| transfer_marker_id(&row.note).is_some()))
}

pub(crate) fn ensure_record_wallet_usable_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
    existing_record_id: Option<i64>,
) -> StorageResult<()> {
    let is_active = tx
        .query_row(
            "SELECT is_active FROM wallets WHERE id = ?1",
            [wallet_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .ok_or_else(|| format!("Wallet not found: {wallet_id}"))?;
    if is_active != 0 {
        return Ok(());
    }
    // Editing a record that already sits in an archived wallet keeps working;
    // moving or adding a record into an archived wallet does not.
    if let Some(record_id) = existing_record_id {
        let current_wallet = tx
            .query_row(
                "SELECT wallet_id FROM records WHERE id = ?1",
                [record_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if current_wallet == Some(wallet_id) {
            return Ok(());
        }
    }
    Err(format!("Wallet is archived: {wallet_id}"))
}

pub(crate) fn reject_transfer_marker_note(note: &str) -> StorageResult<()> {
    if transfer_marker_id(note).is_some() {
        return Err(
            "Note cannot be a transfer commission marker; commissions are created with the transfer"
                .to_owned(),
        );
    }
    Ok(())
}

pub(crate) fn transfer_marker_id(note: &str) -> Option<i64> {
    let marker = note.trim();
    let id_text = marker
        .strip_prefix("[transfer:")
        .and_then(|value| value.strip_suffix(']'))?;
    let id = id_text.parse::<i64>().ok()?;
    (id > 0).then_some(id)
}

pub(crate) fn validate_transfer_commission_update(
    marker: &TransferCommissionMarker,
    payload: &StandaloneRecordUpdatePayload,
) -> StorageResult<()> {
    if payload.record_type.trim().to_lowercase() != marker.record_type
        || payload.date.trim() != marker.date
        || payload.wallet_id != marker.wallet_id
        || payload.category.trim() != marker.category
        || payload.note.trim() != marker.note
    {
        return Err(
            "Transfer commission date, wallet, type, category, and marker note are controlled by the transfer"
                .to_owned(),
        );
    }
    Ok(())
}

/// What a transfer with its commission adds to each wallet, in the wallet's own currency.
fn transfer_money_by_wallet_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_id: i64,
    commission_marker: &str,
) -> StorageResult<BTreeMap<i64, i64>> {
    let signed_expr = signed_minor_amount_expr("amount_original", "type");
    let mut stmt = tx
        .prepare(&format!(
            "SELECT wallet_id, currency, {signed_expr} FROM records
             WHERE transfer_id = ?1 OR (transfer_id IS NULL AND note = ?2)"
        ))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map((transfer_id, commission_marker), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
        })
        .map_err(sqlite_err)?;
    let mut money = BTreeMap::new();
    for row in rows {
        let (wallet_id, currency, signed_minor) = row.map_err(sqlite_err)?;
        let wallet_currency = wallet_currency_in_tx(tx, wallet_id)?;
        *money.entry(wallet_id).or_insert(0) +=
            amount_in_wallet_currency(tx, signed_minor, &currency, &wallet_currency)?;
    }
    Ok(money)
}

/// Fails when editing a transfer took money out of a wallet that must not go below zero and
/// left it there: the source, or the wallet that received the transfer before. Call it after
/// the records are written. As with a standalone record, a change that takes nothing passes.
fn ensure_transfer_edit_is_funded_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_id: i64,
    commission_marker: &str,
    before: &BTreeMap<i64, i64>,
) -> StorageResult<()> {
    let after = transfer_money_by_wallet_in_tx(tx, transfer_id, commission_marker)?;
    let touched: BTreeSet<i64> = before.keys().chain(after.keys()).copied().collect();
    for wallet_id in touched {
        let of = |money: &BTreeMap<i64, i64>| money.get(&wallet_id).copied().unwrap_or(0);
        if of(&after) < of(before) && is_wallet_overdrawn_in_tx(tx, wallet_id)? {
            // A wallet the transfer does not take from can only be the one that received it before.
            return Err(if of(&after) < 0 {
                "Insufficient funds in source wallet"
            } else {
                "The wallet that received the transfer has already spent the money"
            }
            .to_owned());
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn insert_transfer_record_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_type: &str,
    date: &str,
    wallet_id: i64,
    transfer_id: Option<i64>,
    amount_value: f64,
    amount_minor: i64,
    currency: &str,
    rate_value: f64,
    rate_text: &str,
    amount_base_minor: i64,
    category: &str,
    note: &str,
) -> StorageResult<()> {
    tx.execute(
        "INSERT INTO records (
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
        )
        VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, NULL)",
        (
            record_type,
            date,
            wallet_id,
            transfer_id,
            amount_value,
            amount_minor,
            currency,
            rate_value,
            rate_text,
            amount_base_minor as f64 / 100.0,
            amount_base_minor,
            category,
            note,
        ),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;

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
        assert_eq!(commission.amount_base, 350);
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
        assert_eq!(transfer.source_amount, 10000);
        assert_eq!(transfer.target_amount, 20);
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
        assert_eq!(reverse_quote.source_amount, 10);
        assert_eq!(reverse_quote.target_amount, 5000);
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
        assert_eq!(transfer.amount_base, 5000000);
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
        assert_eq!(updated.amount_base, 49900000);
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
        assert_eq!(transfer.target_amount, 20);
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
        assert_eq!(updated.amount_original, 8026);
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
        assert_eq!(income.amount_base, 8026);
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
        assert_eq!(commission.amount_base, 350);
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
            (1, "Cash".to_owned(), "KZT".to_owned(), 100000, -15000)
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
    fn read_rows_preserve_contract() {
        let db_path = create_balance_test_db();
        assert_eq!(
            wallet_list_rows(&db_path).unwrap()[0].initial_balance,
            100000
        );
        assert_eq!(
            transfer_list_rows(&db_path).unwrap()[0].amount_original,
            30000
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

    /// 100 went from wallet 101 to 102, which has spent it; 103 is empty. None may go below zero.
    fn spent_transfer(name: &str) -> (String, i64) {
        let db_path = wallet_series_test_db(name);
        for (id, balance) in [(101, 100.0), (102, 0.0), (103, 0.0)] {
            insert_series_wallet(&db_path, id, "KZT", balance, true);
        }
        let transfer = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 101,
                to_wallet_id: 102,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: String::new(),
                commission_amount: "0".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        insert_series_record(&db_path, 102, "expense", "2026-02-02", 100.0, "KZT");
        (db_path, transfer.id)
    }

    fn edited(to_wallet_id: i64, amount: &str, note: &str) -> TransferUpdatePayload {
        TransferUpdatePayload {
            from_wallet_id: 101,
            to_wallet_id,
            date: "2026-02-01".to_owned(),
            amount: amount.to_owned(),
            currency: "KZT".to_owned(),
            note: note.to_owned(),
        }
    }

    fn balance(db_path: &str, wallet_id: i64) -> i64 {
        let conn = Connection::open(db_path).unwrap();
        wallet_native_balance_minor_in_tx(&conn, wallet_id).unwrap()
    }

    #[test]
    fn a_transfer_edit_does_not_take_money_the_receiver_has_spent() {
        let (db_path, id) = spent_transfer("transfer_receiver");
        for change in [edited(102, "10", ""), edited(103, "100", "")] {
            assert_eq!(
                update_transfer(&db_path, id, &change).unwrap_err(),
                "The wallet that received the transfer has already spent the money"
            );
        }
        assert_eq!([101, 102, 103].map(|wallet| balance(&db_path, wallet)), [0, 0, 0]);
        // Where a negative balance is allowed, the same edit passes.
        Connection::open(&db_path)
            .unwrap()
            .execute("UPDATE wallets SET allow_negative = 1 WHERE id = 102", [])
            .unwrap();
        update_transfer(&db_path, id, &edited(103, "100", "")).unwrap();
        assert_eq!([101, 102, 103].map(|wallet| balance(&db_path, wallet)), [0, -10_000, 10_000]);
        remove_test_db(&db_path);
    }

    #[test]
    fn a_transfer_edit_that_takes_nothing_passes_from_an_overdrawn_wallet() {
        let (db_path, id) = spent_transfer("transfer_source");
        Connection::open(&db_path)
            .unwrap()
            .execute_batch(
                "UPDATE wallets SET initial_balance = 50, initial_balance_minor = 5000 WHERE id = 101;
                 UPDATE wallets SET allow_negative = 1 WHERE id = 102;",
            )
            .unwrap();
        assert_eq!(balance(&db_path, 101), -5_000);
        assert_eq!(update_transfer(&db_path, id, &edited(102, "100", "rent")).unwrap().note, "rent");
        update_transfer(&db_path, id, &edited(102, "90", "")).unwrap();
        assert_eq!(balance(&db_path, 101), -4_000);
        assert_eq!(
            update_transfer(&db_path, id, &edited(102, "95", "")).unwrap_err(),
            "Insufficient funds in source wallet"
        );
        assert_eq!(balance(&db_path, 101), -4_000);
        remove_test_db(&db_path);
    }
}
