//! Id sequences: dense, ordered local ids rewritten with their links (see CONTEXT.md).

use super::*;

// Import replacement may remap logical IDs, but normal CRUD must preserve
// persisted transfer IDs because records, markers, backups, and callers refer to them.
/// Local id renumbering is technical: peers address rows by uuid, so the
/// rewrite runs with sync change capture paused.
pub(crate) fn normalize_transfer_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<HashMap<i64, i64>> {
    let pause = crate::sync_metadata::pause_capture_in_tx(tx)?;
    let result = normalize_transfer_ids_in_tx_unpaused(tx);
    crate::sync_metadata::resume_capture_in_tx(tx, pause)?;
    result
}

pub(crate) fn normalize_transfer_ids_in_tx_unpaused(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<HashMap<i64, i64>> {
    let mut stmt = tx
        .prepare("SELECT id FROM transfers ORDER BY date, id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    let ordered_ids = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
    let transfer_id_map: HashMap<i64, i64> = ordered_ids
        .iter()
        .enumerate()
        .map(|(index, old_id)| (*old_id, i64::try_from(index + 1).unwrap_or(i64::MAX)))
        .collect();
    if transfer_id_map
        .iter()
        .all(|(old_id, new_id)| old_id == new_id)
    {
        return Ok(transfer_id_map);
    }

    {
        let mut update_transfer = tx
            .prepare_cached("UPDATE transfers SET id = ?1 WHERE id = ?2")
            .map_err(sqlite_err)?;
        let mut update_records = tx
            .prepare_cached("UPDATE records SET transfer_id = ?1 WHERE transfer_id = ?2")
            .map_err(sqlite_err)?;
        let mut update_markers = tx
            .prepare_cached(
                "UPDATE records
                 SET note = ?1
                 WHERE transfer_id IS NULL
                   AND related_debt_id IS NULL
                   AND note = ?2",
            )
            .map_err(sqlite_err)?;
        for (from, to) in two_phase_remap_steps(&transfer_id_map) {
            update_transfer.execute((to, from)).map_err(sqlite_err)?;
            update_records.execute((to, from)).map_err(sqlite_err)?;
            update_markers
                .execute((format!("[transfer:{to}]"), format!("[transfer:{from}]")))
                .map_err(sqlite_err)?;
        }
    }

    let max_id = i64::try_from(ordered_ids.len()).unwrap_or(0);
    let has_sequence = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence'",
            [],
            |_row| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if has_sequence {
        tx.execute(
            "UPDATE sqlite_sequence SET seq = ?1 WHERE name = 'transfers'",
            [max_id],
        )
        .map_err(sqlite_err)?;
    }
    Ok(transfer_id_map)
}

/// Local id renumbering is technical: peers address rows by uuid, so the
/// rewrite runs with sync change capture paused.
pub(crate) fn normalize_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<HashMap<i64, i64>> {
    let pause = crate::sync_metadata::pause_capture_in_tx(tx)?;
    let result = normalize_record_ids_in_tx_unpaused(tx);
    crate::sync_metadata::resume_capture_in_tx(tx, pause)?;
    result
}

pub(crate) fn normalize_record_ids_in_tx_unpaused(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<HashMap<i64, i64>> {
    let mut stmt = tx
        .prepare("SELECT id FROM records ORDER BY date, id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    let ordered_ids = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
    let record_id_map: HashMap<i64, i64> = ordered_ids
        .iter()
        .enumerate()
        .map(|(index, old_id)| (*old_id, i64::try_from(index + 1).unwrap_or(i64::MAX)))
        .collect();
    if record_id_map
        .iter()
        .all(|(old_id, new_id)| old_id == new_id)
    {
        return Ok(record_id_map);
    }

    {
        let mut update_record = tx
            .prepare_cached("UPDATE records SET id = ?1 WHERE id = ?2")
            .map_err(sqlite_err)?;
        let mut update_tags = tx
            .prepare_cached("UPDATE record_tags SET record_id = ?1 WHERE record_id = ?2")
            .map_err(sqlite_err)?;
        let mut update_payments = tx
            .prepare_cached("UPDATE debt_payments SET record_id = ?1 WHERE record_id = ?2")
            .map_err(sqlite_err)?;
        for (from, to) in two_phase_remap_steps(&record_id_map) {
            update_record.execute((to, from)).map_err(sqlite_err)?;
            update_tags.execute((to, from)).map_err(sqlite_err)?;
            update_payments.execute((to, from)).map_err(sqlite_err)?;
        }
    }

    reset_sqlite_sequence_to_max_id_in_tx(tx, "records")?;
    Ok(record_id_map)
}

/// Local id renumbering is technical: peers address rows by uuid, so the
/// rewrite runs with sync change capture paused.
pub(crate) fn normalize_mandatory_template_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<HashMap<i64, i64>> {
    let pause = crate::sync_metadata::pause_capture_in_tx(tx)?;
    let result = normalize_mandatory_template_ids_in_tx_unpaused(tx);
    crate::sync_metadata::resume_capture_in_tx(tx, pause)?;
    result
}

pub(crate) fn normalize_mandatory_template_ids_in_tx_unpaused(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<HashMap<i64, i64>> {
    let mut stmt = tx
        .prepare("SELECT id FROM mandatory_expenses ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    let ordered_ids = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
    let id_map: HashMap<i64, i64> = ordered_ids
        .iter()
        .enumerate()
        .map(|(index, old_id)| (*old_id, i64::try_from(index + 1).unwrap_or(i64::MAX)))
        .collect();
    if id_map.iter().all(|(old_id, new_id)| old_id == new_id) {
        reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
        return Ok(id_map);
    }
    {
        let mut update_template = tx
            .prepare_cached("UPDATE mandatory_expenses SET id = ?1 WHERE id = ?2")
            .map_err(sqlite_err)?;
        for (from, to) in two_phase_remap_steps(&id_map) {
            update_template.execute((to, from)).map_err(sqlite_err)?;
        }
    }
    reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
    Ok(id_map)
}

/// `(from, to)` id updates that apply an `old -> new` renumbering without
/// primary-key collisions: every moved row first parks on `-new`, then lands
/// on `new`. The map is a bijection, so a row whose id does not change can
/// never collide with a moved one and is skipped entirely; that keeps
/// appending or deleting near the end of a large table from rewriting it.
pub(crate) fn two_phase_remap_steps(id_map: &HashMap<i64, i64>) -> Vec<(i64, i64)> {
    let mut moved: Vec<(i64, i64)> = id_map
        .iter()
        .filter(|(old_id, new_id)| old_id != new_id)
        .map(|(old_id, new_id)| (*old_id, *new_id))
        .collect();
    moved.sort_unstable();
    let mut steps = Vec::with_capacity(moved.len() * 2);
    steps.extend(moved.iter().map(|&(old_id, new_id)| (old_id, -new_id)));
    steps.extend(moved.iter().map(|&(_, new_id)| (-new_id, new_id)));
    steps
}

pub(crate) fn reset_sqlite_sequence_to_max_id_in_tx(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
) -> StorageResult<()> {
    let has_sequence = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence'",
            [],
            |_row| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if !has_sequence {
        return Ok(());
    }
    let max_id_sql = format!("SELECT COALESCE(MAX(id), 0) FROM {table}");
    let max_id = tx
        .query_row(&max_id_sql, [], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    tx.execute("DELETE FROM sqlite_sequence WHERE name = ?1", [table])
        .map_err(sqlite_err)?;
    if max_id > 0 {
        tx.execute(
            "INSERT INTO sqlite_sequence(name, seq) VALUES(?1, ?2)",
            (table, max_id),
        )
        .map_err(sqlite_err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_phase_remap_skips_unchanged_ids_and_never_collides() {
        let id_map: HashMap<i64, i64> = [(1, 1), (2, 2), (4, 3), (5, 4)].into_iter().collect();
        let steps = two_phase_remap_steps(&id_map);
        assert_eq!(steps, vec![(4, -3), (5, -4), (-3, 3), (-4, 4)]);

        let mut ids: HashSet<i64> = id_map.keys().copied().collect();
        for (from, to) in steps {
            assert!(ids.remove(&from), "step source {from} must exist");
            assert!(ids.insert(to), "step target {to} must be free");
        }
        assert_eq!(ids, id_map.values().copied().collect());

        let identity: HashMap<i64, i64> = [(1, 1), (2, 2)].into_iter().collect();
        assert!(two_phase_remap_steps(&identity).is_empty());
    }
}
