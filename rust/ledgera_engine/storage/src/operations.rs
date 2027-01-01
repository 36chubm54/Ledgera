//! Operations as a whole: bulk and selected deletion of records and transfers.

use super::*;
use crate::wallet_funds::{WalletMoney, planned_overdrafts};
use std::time::{SystemTime, UNIX_EPOCH};

/// [`delete_all_operations`] as a person asks for it: a copy of the ledger is
/// saved first, and without one nothing is deleted.
pub fn delete_all_operations_keeping_copy(db_path: &str) -> StorageResult<OperationDeleteResult> {
    if !crate::is_view_only(db_path) {
        let now_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| i64::try_from(now.as_secs()).unwrap_or(0));
        crate::back_up_before_deletion(db_path, now_s).map_err(crate::refusal::uncopied_ledger)?;
    }
    delete_all_operations(db_path)
}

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
/// Deleting stays allowed: this is what the person is told before confirming.
pub fn overdrafts_after_delete(
    db_path: &str,
    record_ids: &[i64],
    transfer_ids: &[i64],
) -> StorageResult<Vec<WalletOverdraft>> {
    let (record_ids, transfer_ids) = (
        serde_json::json!(record_ids).to_string(),
        serde_json::json!(transfer_ids).to_string(),
    );
    with_cached_read_connection(db_path, |conn| {
        // A transfer goes with both its records and its commission.
        let deleted = WalletMoney::of_records(
            conn,
            "id IN (SELECT value FROM json_each(?1))
             OR transfer_id IN (SELECT value FROM json_each(?2))
             OR (transfer_id IS NULL
                 AND related_debt_id IS NULL
                 AND category = 'Commission'
                 AND note IN (SELECT '[transfer:' || value || ']' FROM json_each(?2)))",
            (&record_ids, &transfer_ids),
        )?;
        let overdrafts = planned_overdrafts(conn, &deleted, &WalletMoney::none())?;
        Ok(overdrafts.into_iter().map(WalletOverdraft::from).collect())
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

/// What is left to pay once a payment is deleted. The payments that stay may still cover the
/// debt: two devices can each pay it off while apart, and the extra one is deleted here.
pub(crate) fn remaining_without_payment_in_tx(
    tx: &rusqlite::Transaction<'_>,
    debt_id: i64,
    total_minor: i64,
    restored_minor: i64,
) -> StorageResult<i64> {
    let paid_minor: i64 = tx
        .query_row(
            "SELECT COALESCE(SUM(principal_paid_minor), 0) FROM debt_payments
             WHERE debt_id = ?1 AND operation_type NOT IN ('debt_take', 'loan_give')",
            [debt_id],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    Ok(restored_minor.min((total_minor - paid_minor).max(0)))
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
    let restored_remaining = remaining_without_payment_in_tx(
        tx,
        debt_id,
        total_amount_minor,
        remaining_amount_minor + principal_paid_minor,
    )?;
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
    fn deleting_all_operations_keeps_a_copy_or_deletes_nothing() {
        let folder = std::env::temp_dir().join(format!("ledgera-delete-all-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let ledger = folder.join("ledger.db").to_string_lossy().into_owned();
        crate::initialize_database(&ledger).unwrap();
        Connection::open(&ledger)
            .unwrap()
            .execute(
                "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor,
                                      currency, rate_at_operation, amount_base, amount_base_minor,
                                      category)
                 VALUES ('income', '2026-01-05', 1, 10, 1000, 'KZT', 1, 10, 1000, 'Gift')",
                [],
            )
            .unwrap();
        let records = || {
            filtered_record_list_rows(&ledger, &RecordFilterPayload::default())
                .unwrap()
                .len()
        };

        // No folder can be made where a file stands.
        let backups = crate::automatic_backup_folder(&ledger);
        std::fs::write(&backups, "").unwrap();
        let refusal = delete_all_operations_keeping_copy(&ledger).unwrap_err();
        assert!(refusal.starts_with("Nothing was deleted: a copy of the ledger could not be saved\n"));
        assert_eq!(records(), 1);

        std::fs::remove_file(&backups).unwrap();
        assert_eq!(delete_all_operations_keeping_copy(&ledger).unwrap().deleted_records, 1);
        assert_eq!(records(), 0);
        let copies = crate::automatic_backups(&ledger).unwrap();
        assert_eq!(copies.len(), 1);
        crate::import_backup(&ledger, &copies[0].path, None).unwrap();
        assert_eq!(records(), 1);
        // Windows keeps the folder while this thread's read connection is open.
        let _ = std::fs::remove_dir_all(folder);
    }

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
