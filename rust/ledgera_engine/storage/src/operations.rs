//! Operations as a whole: bulk and selected deletion of records and transfers.

use super::*;

pub fn delete_all_operations(db_path: &str) -> StorageResult<OperationDeleteResult> {
    let result = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        let transfer_ids = all_transfer_ids_in_tx(tx)?;
        let standalone_record_ids = deletable_standalone_record_ids_in_tx(tx, &transfer_ids)?;
        let debt_linked_record_ids = deletable_debt_linked_record_ids_in_tx(tx)?;
        let skipped_records = skipped_operation_record_count_in_tx(tx, &transfer_ids)?;
        let result = delete_operations_in_tx(
            tx,
            &standalone_record_ids,
            &debt_linked_record_ids,
            &transfer_ids,
            skipped_records,
        )?;
        if result.deleted_transfers > 0 {
            reset_sqlite_sequence_to_max_id_in_tx(tx, "transfers")?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(result)
    })?.value;
    Ok(result)
}

pub fn delete_operations_selection(
    db_path: &str,
    record_ids: &[i64],
    transfer_ids: &[i64],
) -> StorageResult<OperationDeleteResult> {
    if record_ids.is_empty() && transfer_ids.is_empty() {
        return Err("Select at least one operation or transfer".to_owned());
    }
    let result = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        let selected_transfer_ids = normalize_positive_ids(transfer_ids, "Transfer")?;
        for transfer_id in &selected_transfer_ids {
            ensure_transfer_exists_in_tx(tx, *transfer_id)?;
            transfer_linked_record_ids_in_tx(tx, *transfer_id)?;
        }
        let selected_record_ids =
            validate_selected_operation_record_ids_in_tx(tx, record_ids, &selected_transfer_ids)?;
        let (standalone_record_ids, debt_linked_record_ids) =
            partition_operation_record_ids_in_tx(tx, &selected_record_ids)?;
        let result = delete_operations_in_tx(
            tx,
            &standalone_record_ids,
            &debt_linked_record_ids,
            &selected_transfer_ids,
            0,
        )?;
        if result.deleted_transfers > 0 {
            reset_sqlite_sequence_to_max_id_in_tx(tx, "transfers")?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(result)
    })?.value;
    Ok(result)
}

/// The wallets that may not go below zero but would once these operations are deleted.
/// A wallet already below zero is listed only when the deletion takes more out of it.
/// Deleting stays allowed: this is what the person is told before confirming.
pub fn overdrafts_after_delete(
    db_path: &str,
    record_ids: &[i64],
    transfer_ids: &[i64],
) -> StorageResult<Vec<WalletOverdraft>> {
    let signed_expr = signed_minor_amount_expr("r.amount_original", "r.type");
    let (record_ids, transfer_ids) = (serde_json::json!(record_ids).to_string(), serde_json::json!(transfer_ids).to_string());
    with_cached_read_connection(db_path, |conn| {
        // A transfer goes with both its records and its commission.
        let sql = format!(
            "SELECT w.id, w.name, UPPER(TRIM(w.currency)), UPPER(TRIM(r.currency)),
                    SUM({signed_expr})
             FROM records AS r
             JOIN wallets AS w ON w.id = r.wallet_id
             WHERE w.allow_negative = 0
               AND w.is_active = 1
               AND (r.id IN (SELECT value FROM json_each(?1))
                    OR r.transfer_id IN (SELECT value FROM json_each(?2))
                    OR (r.transfer_id IS NULL
                        AND r.related_debt_id IS NULL
                        AND r.category = 'Commission'
                        AND r.note IN (SELECT '[transfer:' || value || ']' FROM json_each(?2))))
             GROUP BY w.id, UPPER(TRIM(r.currency))
             ORDER BY w.id"
        );
        let mut stmt = conn.prepare(&sql).map_err(sqlite_err)?;
        let rows = stmt
            .query_map((&record_ids, &transfer_ids), |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .map_err(sqlite_err)?;
        let mut taken_out: Vec<(i64, String, String, i64)> = Vec::new();
        for row in rows {
            let (wallet_id, name, wallet_currency, currency, sum) = row.map_err(sqlite_err)?;
            let sum = amount_in_wallet_currency(conn, sum, &currency, &wallet_currency)?;
            match taken_out.last_mut() {
                Some(last) if last.0 == wallet_id => last.3 += sum,
                _ => taken_out.push((wallet_id, name, wallet_currency, sum)),
            }
        }
        let mut overdrafts = Vec::new();
        for (wallet_id, wallet_name, currency, sum) in taken_out {
            if sum <= 0 {
                continue;
            }
            let balance_after_minor = wallet_native_balance_minor_in_tx(conn, wallet_id)? - sum;
            if balance_after_minor < 0 {
                overdrafts.push(WalletOverdraft {
                    wallet_name,
                    currency,
                    balance_after_minor,
                });
            }
        }
        Ok(overdrafts)
    })
}

pub(crate) fn deletable_standalone_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_ids: &[i64],
) -> StorageResult<Vec<i64>> {
    let selected_transfers: HashSet<i64> = transfer_ids.iter().copied().collect();
    let mut stmt = tx
        .prepare(
            "SELECT id, note
             FROM records
             WHERE transfer_id IS NULL
               AND related_debt_id IS NULL
               AND type IN ('income', 'expense', 'mandatory_expense')
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?;
    let mut ids = Vec::new();
    for row in rows {
        let (record_id, note) = row.map_err(sqlite_err)?;
        if transfer_marker_id(&note)
            .is_some_and(|transfer_id| selected_transfers.contains(&transfer_id))
        {
            continue;
        }
        if transfer_marker_id(&note).is_some() {
            continue;
        }
        ids.push(record_id);
    }
    Ok(ids)
}

pub(crate) fn import_replace_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_ids: &[i64],
) -> StorageResult<Vec<i64>> {
    let selected_transfers: HashSet<i64> = transfer_ids.iter().copied().collect();
    let mut stmt = tx
        .prepare(
            "SELECT id, note
             FROM records
             WHERE transfer_id IS NULL
               AND related_debt_id IS NULL
               AND type IN ('income', 'expense', 'mandatory_expense')
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?;
    let mut ids = Vec::new();
    for row in rows {
        let (record_id, note) = row.map_err(sqlite_err)?;
        if transfer_marker_id(&note)
            .is_some_and(|transfer_id| selected_transfers.contains(&transfer_id))
        {
            continue;
        }
        if transfer_marker_id(&note).is_some() {
            continue;
        }
        ids.push(record_id);
    }
    Ok(ids)
}

pub(crate) fn deletable_debt_linked_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<Vec<i64>> {
    let mut stmt = tx
        .prepare(
            "SELECT id
             FROM records
             WHERE transfer_id IS NULL
               AND related_debt_id IS NOT NULL
               AND type IN ('income', 'expense')
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn skipped_operation_record_count_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_ids: &[i64],
) -> StorageResult<i64> {
    let selected_transfers: HashSet<i64> = transfer_ids.iter().copied().collect();
    let mut stmt = tx
        .prepare("SELECT type, transfer_id, note FROM records")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(sqlite_err)?;
    let mut skipped = 0_i64;
    for row in rows {
        let (record_type, transfer_id, note) = row.map_err(sqlite_err)?;
        if let Some(transfer_id) = transfer_id {
            if !selected_transfers.contains(&transfer_id) {
                skipped += 1;
            }
            continue;
        }
        if transfer_marker_id(&note)
            .is_some_and(|marker_transfer_id| !selected_transfers.contains(&marker_transfer_id))
        {
            skipped += 1;
            continue;
        }
        if record_type != "income" && record_type != "expense" && record_type != "mandatory_expense"
        {
            skipped += 1;
        }
    }
    Ok(skipped)
}

pub(crate) fn validate_selected_operation_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_ids: &[i64],
    selected_transfer_ids: &[i64],
) -> StorageResult<Vec<i64>> {
    let selected_transfers: HashSet<i64> = selected_transfer_ids.iter().copied().collect();
    let normalized = normalize_positive_ids(record_ids, "Record")?;
    let mut selected_records = Vec::new();
    for record_id in normalized {
        let row = tx
            .query_row(
                "SELECT type, transfer_id, related_debt_id, note
                 FROM records
                 WHERE id = ?1",
                [record_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<i64>>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(sqlite_err)?;
        let Some((record_type, transfer_id, related_debt_id, note)) = row else {
            return Err(format!("Record not found: {record_id}"));
        };
        if let Some(transfer_id) = transfer_id {
            return Err(format!(
                "Select transfer #{transfer_id} instead of linked record #{record_id}"
            ));
        }
        if record_type != "income" && record_type != "expense" && record_type != "mandatory_expense"
        {
            return Err(
                "Only income, expense, and mandatory_expense records can be bulk deleted from Operations".to_owned(),
            );
        }
        if let Some(debt_id) = related_debt_id {
            debt_payment_for_record_in_tx(tx, debt_id, record_id)?;
        }
        if let Some(marker_transfer_id) = transfer_marker_id(&note) {
            if selected_transfers.contains(&marker_transfer_id) {
                continue;
            }
            return Err("Transfer commission must be deleted with its transfer".to_owned());
        }
        selected_records.push(record_id);
    }
    Ok(selected_records)
}

pub(crate) fn partition_operation_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_ids: &[i64],
) -> StorageResult<(Vec<i64>, Vec<i64>)> {
    let mut standalone_record_ids = Vec::new();
    let mut debt_linked_record_ids = Vec::new();
    for record_id in record_ids {
        let related_debt_id = tx
            .query_row(
                "SELECT related_debt_id FROM records WHERE id = ?1",
                [record_id],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()
            .map_err(sqlite_err)?
            .ok_or_else(|| format!("Record not found: {record_id}"))?;
        if related_debt_id.is_some() {
            debt_linked_record_ids.push(*record_id);
        } else {
            standalone_record_ids.push(*record_id);
        }
    }
    Ok((standalone_record_ids, debt_linked_record_ids))
}

pub(crate) fn delete_operations_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_ids: &[i64],
    debt_linked_record_ids: &[i64],
    transfer_ids: &[i64],
    skipped_records: i64,
) -> StorageResult<OperationDeleteResult> {
    for transfer_id in transfer_ids {
        ensure_transfer_exists_in_tx(tx, *transfer_id)?;
        transfer_linked_record_ids_in_tx(tx, *transfer_id)?;
    }

    let mut deleted_records = 0_i64;
    for record_id in record_ids {
        deleted_records += delete_operation_record_in_tx(tx, *record_id)? as i64;
    }

    let mut deleted_debt_linked_records = 0_i64;
    for record_id in debt_linked_record_ids {
        deleted_debt_linked_records += delete_operation_record_in_tx(tx, *record_id)? as i64;
    }

    let mut deleted_transfers = 0_i64;
    for transfer_id in transfer_ids {
        let commission_marker = format!("[transfer:{transfer_id}]");
        tx.execute(
            "DELETE FROM record_tags
             WHERE record_id IN (
                 SELECT id FROM records
                 WHERE transfer_id = ?1
                    OR (
                        transfer_id IS NULL
                        AND related_debt_id IS NULL
                        AND category = 'Commission'
                        AND note = ?2
                    )
             )",
            (transfer_id, commission_marker.as_str()),
        )
        .map_err(sqlite_err)?;
        tx.execute("DELETE FROM records WHERE transfer_id = ?1", [transfer_id])
            .map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM records
             WHERE transfer_id IS NULL
               AND related_debt_id IS NULL
               AND category = 'Commission'
               AND note = ?1",
            [commission_marker.as_str()],
        )
        .map_err(sqlite_err)?;
        deleted_transfers += tx
            .execute("DELETE FROM transfers WHERE id = ?1", [transfer_id])
            .map_err(sqlite_err)? as i64;
    }

    refresh_tag_metrics_in_tx(tx)?;
    prune_orphan_tags_in_tx(tx)?;
    Ok(OperationDeleteResult {
        deleted_records,
        deleted_transfers,
        deleted_debt_linked_records,
        skipped_records,
    })
}

pub(crate) fn delete_operation_record_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id: i64,
) -> StorageResult<usize> {
    let row = tx
        .query_row(
            "SELECT type, transfer_id, related_debt_id, note
             FROM records
             WHERE id = ?1",
            [record_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(sqlite_err)?;
    let Some((record_type, transfer_id, related_debt_id, note)) = row else {
        return Err(format!("Record not found: {record_id}"));
    };
    if let Some(transfer_id) = transfer_id {
        return Err(format!(
            "Select transfer #{transfer_id} instead of linked record #{record_id}"
        ));
    }
    if record_type != "income" && record_type != "expense" && record_type != "mandatory_expense" {
        return Err(
            "Only income, expense, and mandatory_expense records can be deleted from Operations"
                .to_owned(),
        );
    }
    if related_debt_id.is_none() && transfer_marker_id(&note).is_some() {
        return Err("Transfer commission must be deleted with its transfer".to_owned());
    }

    match related_debt_id {
        Some(debt_id) => delete_debt_linked_operation_record_in_tx(tx, record_id, debt_id),
        None => {
            tx.execute("DELETE FROM record_tags WHERE record_id = ?1", [record_id])
                .map_err(sqlite_err)?;
            tx.execute("DELETE FROM records WHERE id = ?1", [record_id])
                .map_err(sqlite_err)
        }
    }
}

pub(crate) fn debt_payment_for_record_in_tx(
    tx: &rusqlite::Transaction<'_>,
    debt_id: i64,
    record_id: i64,
) -> StorageResult<Option<i64>> {
    let mut stmt = tx
        .prepare(
            "SELECT id
             FROM debt_payments
             WHERE debt_id = ?1
               AND record_id = ?2
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map((debt_id, record_id), |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    let mut payment_ids = Vec::new();
    for row in rows {
        payment_ids.push(row.map_err(sqlite_err)?);
    }
    match payment_ids.as_slice() {
        [payment_id] => Ok(Some(*payment_id)),
        [] => Ok(None),
        _ => Err(format!(
            "Debt-linked record #{record_id} has multiple matching debt payments"
        )),
    }
}

pub(crate) fn delete_debt_linked_operation_record_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id: i64,
    debt_id: i64,
) -> StorageResult<usize> {
    let Some(payment_id) = debt_payment_for_record_in_tx(tx, debt_id, record_id)? else {
        tx.execute("DELETE FROM record_tags WHERE record_id = ?1", [record_id])
            .map_err(sqlite_err)?;
        return tx
            .execute("DELETE FROM records WHERE id = ?1", [record_id])
            .map_err(sqlite_err);
    };
    let principal_paid_minor: i64 = tx
        .query_row(
            "SELECT principal_paid_minor
             FROM debt_payments
             WHERE id = ?1",
            [payment_id],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    let debt_row = tx
        .query_row(
            "SELECT total_amount_minor, remaining_amount_minor, status, closed_at
             FROM debts
             WHERE id = ?1",
            [debt_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(sqlite_err)?;
    let Some((total_amount_minor, remaining_amount_minor, status, closed_at)) = debt_row else {
        return Err(format!("Debt not found: {debt_id}"));
    };

    tx.execute("DELETE FROM record_tags WHERE record_id = ?1", [record_id])
        .map_err(sqlite_err)?;
    let deleted = tx
        .execute("DELETE FROM records WHERE id = ?1", [record_id])
        .map_err(sqlite_err)?;
    tx.execute("DELETE FROM debt_payments WHERE id = ?1", [payment_id])
        .map_err(sqlite_err)?;
    let restored_remaining =
        (remaining_amount_minor + principal_paid_minor).min(total_amount_minor);
    let next_status = if restored_remaining > 0 {
        "open".to_owned()
    } else {
        status
    };
    let next_closed_at = if restored_remaining > 0 {
        None
    } else {
        closed_at
    };
    tx.execute(
        "UPDATE debts
         SET remaining_amount_minor = ?1,
             status = ?2,
             closed_at = ?3
         WHERE id = ?4",
        (
            restored_remaining,
            next_status.as_str(),
            next_closed_at.as_deref(),
            debt_id,
        ),
    )
    .map_err(sqlite_err)?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;

    #[test]
    fn overdrafts_after_delete_name_the_strict_wallets_left_below_zero() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        // Cash: 200 to start with, then +200, -50 and -300 by the transfer to Card.
        conn.execute_batch(
            "UPDATE wallets SET initial_balance = 200, initial_balance_minor = 20000 WHERE id = 1;
             UPDATE wallets SET initial_balance = 0, initial_balance_minor = 0, allow_negative = 0
             WHERE id = 2;
             INSERT INTO records (id, type, date, wallet_id, amount_original, amount_original_minor,
                                  amount_base, amount_base_minor, category, note)
             VALUES (6, 'expense', '2026-01-05', 1, 10, 1000, 10, 1000, 'Commission', '[transfer:1]');",
        )
        .unwrap();
        let overdraft = |name: &str, balance_after_minor| WalletOverdraft {
            wallet_name: name.to_owned(),
            currency: "KZT".to_owned(),
            balance_after_minor,
        };
        let after = |records: &[i64], transfers: &[i64]| {
            overdrafts_after_delete(&db_path, records, transfers).unwrap()
        };

        // Cash holds 40, Card 275.
        assert_eq!(after(&[1], &[]), [overdraft("Cash", -16_000)]);
        assert!(after(&[2], &[]).is_empty(), "deleting an expense brings money back");
        assert_eq!(after(&[], &[1]), [overdraft("Card", -2_500)]);
        // The transfer and its commission bring 310 back, which covers the income.
        assert_eq!(after(&[1], &[1]), [overdraft("Card", -2_500)]);
        assert!(after(&[3], &[1]).is_empty(), "to zero is not below zero");

        conn.execute("UPDATE wallets SET allow_negative = 1 WHERE id = 1", [])
            .unwrap();
        assert!(after(&[1], &[]).is_empty());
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
}
