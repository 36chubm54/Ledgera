//! Edits that a later one has replaced, kept so that the person can have them back.

use super::*;

impl SyncEngine {
    /// This device's edits that a later version from a peer replaced in the
    /// last 30 days, newest first, without the ones restored or dismissed.
    pub fn conflicts(&self) -> P2pResult<Vec<ConflictRow>> {
        let rows: Vec<(i64, String, String, String, String, String, String)> = {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, table_name, uuid, lost_hlc, won_hlc, lost_payload, recorded_at
                     FROM sync_conflicts WHERE dismissed_at IS NULL ORDER BY id DESC LIMIT 100",
                )
                .map_err(sql_err)?;
            stmt.query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })
            .map_err(sql_err)?
            .collect::<Result<_, _>>()
            .map_err(sql_err)?
        };
        let mut conflicts = Vec::with_capacity(rows.len());
        for (id, table_name, uuid, lost_hlc, won_hlc, lost_payload, recorded_at) in rows {
            let lost_label = serde_json::from_str::<Value>(&lost_payload)
                .ok()
                .and_then(|payload| payload.get("fields").cloned())
                .and_then(|fields| fields.as_object().map(describe_fields))
                .unwrap_or_default();
            let won_label = match schema::spec(&table_name) {
                Some(spec) => self
                    .row_by_uuid(spec, &self.resolve_alias(&uuid)?)?
                    .map(|row| {
                        self.fields(spec, &row)
                            .map(|fields| describe_fields(&fields))
                    })
                    .transpose()?,
                None => None,
            };
            conflicts.push(ConflictRow {
                id,
                won_by: stamp_device(&won_hlc).to_owned(),
                table_name,
                uuid,
                lost_hlc,
                won_hlc,
                lost_payload,
                recorded_at,
                lost_label,
                won_label,
            });
        }
        Ok(conflicts)
    }

    /// Put this device's replaced version back as a new edit: it gets a fresh
    /// stamp, so it wins on every device at the next exchange. Refused when
    /// the version refers to an entry that no longer exists here (a deleted
    /// wallet or category), because the ledger must stay consistent.
    ///
    /// A transfer is three entries or more, and the list may have any of them:
    /// they come back together.
    pub fn restore_conflict(&self, id: i64) -> P2pResult<()> {
        let kept = self.kept_edit(id)?.ok_or_else(|| {
            ErrorCode::RestoreExpired.because("this replaced edit is no longer kept")
        })?;
        self.restore_kept(kept).map(|_| ())
    }

    /// A replaced edit while it is listed.
    fn kept_edit(&self, id: i64) -> P2pResult<Option<KeptEdit>> {
        self.conn
            .query_row(
                &format!("{KEPT_EDITS} AND id = ?1"),
                [id],
                KeptEdit::from_row,
            )
            .optional()
            .map_err(sql_err)
    }

    /// Returns how many listed edits came back.
    fn restore_kept(&self, kept: KeptEdit) -> P2pResult<usize> {
        self.ingest()?;
        let (wanted, used) = match transfer_named_by(&kept.table, &kept.uuid, &kept.payload) {
            Some(transfer) => self.whole_transfer(&transfer, kept)?,
            None => (vec![(kept.table, kept.uuid, kept.payload)], vec![kept.id]),
        };
        let mut changes = Vec::with_capacity(wanted.len());
        for (table, uuid, mut payload) in wanted {
            let spec = schema::spec(&table).ok_or_else(|| {
                ErrorCode::RestoreExpired.because("this replaced edit is no longer kept")
            })?;
            payload["by"] = Value::String(self.device_id.clone());
            let change = Change {
                table,
                uuid: self.resolve_alias(&uuid)?,
                hlc: hlc::tick(&self.conn, hlc::wall_ms())?,
                deleted: false,
                payload: Some(payload),
                lseq: 0,
                base: None,
                changed: None,
            };
            // Its transfer comes back in the same step.
            let mut alone = change.clone();
            if let Some(payload) = &mut alone.payload
                && transfer_named_by("records", "", payload).is_some()
            {
                payload["fields"]["transfer_id"] = Value::Null;
                payload["fields"]["note"] = Value::from("");
            }
            if self.resolve_fields(spec, &alone)?.is_err() {
                return Err(restore_deleted());
            }
            changes.push(change);
        }
        let report = self.apply(&changes)?;
        if (report.applied + report.merged) < u32::try_from(changes.len()).unwrap_or(u32::MAX) {
            return Err("the replaced edit could not be restored".into());
        }
        for id in &used {
            self.dismiss_conflict(*id)?;
        }
        Ok(used.len())
    }

    /// The transfer and its operations as they were after the edit `kept`
    /// belongs to, and the listed edits that were used. An operation that was
    /// not replaced (only merged, or nobody else touched it) follows the
    /// transfer, so that its sides never say different sums or days.
    #[allow(clippy::type_complexity)]
    fn whole_transfer(
        &self,
        transfer: &str,
        kept: KeptEdit,
    ) -> P2pResult<(Vec<(String, String, Value)>, Vec<i64>)> {
        let mut edits: HashMap<String, KeptEdit> = HashMap::new();
        {
            let mut stmt = self.conn.prepare(KEPT_EDITS).map_err(sql_err)?;
            let listed = stmt
                .query_map([], KeptEdit::from_row)
                .map_err(sql_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sql_err)?;
            for edit in listed {
                if edit.uuid != kept.uuid
                    && edit.same_step(&kept)
                    && transfer_named_by(&edit.table, &edit.uuid, &edit.payload).as_deref()
                        == Some(transfer)
                {
                    edits.insert(edit.uuid.clone(), edit);
                }
            }
        }
        edits.insert(kept.uuid.clone(), kept);

        let current = |table: &str, uuid: &str| -> P2pResult<Option<Value>> {
            let spec = schema::spec(table).ok_or("unknown table")?;
            self.row_by_uuid(spec, uuid)?
                .map(|row| self.encode(spec, &row))
                .transpose()
        };
        let main = match edits.get(transfer) {
            Some(edit) => edit.payload.clone(),
            None => current("transfers", transfer)?.ok_or_else(restore_deleted)?,
        };
        let mut operations: BTreeMap<String, Value> = BTreeMap::new();
        for uuid in self.operations_of(transfer)? {
            if let Some(payload) = current("records", &uuid)? {
                operations.insert(uuid, payload);
            }
        }
        for edit in edits.values().filter(|edit| edit.table == "records") {
            operations.insert(edit.uuid.clone(), edit.payload.clone());
        }
        let mut sides = HashSet::new();
        for operation in operations.values_mut() {
            sides.extend(follow_transfer(operation, &main)?);
        }
        if sides.len() != 2 {
            return Err(restore_deleted());
        }
        let used = edits.values().map(|edit| edit.id).collect();
        let mut wanted = vec![("transfers".to_owned(), transfer.to_owned(), main)];
        wanted.extend(
            operations
                .into_iter()
                .map(|(uuid, payload)| ("records".to_owned(), uuid, payload)),
        );
        Ok((wanted, used))
    }

    /// Replaced edits still listed (the list itself shows the newest 100).
    pub fn conflict_count(&self) -> P2pResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM sync_conflicts WHERE dismissed_at IS NULL",
                [],
                |row| row.get(0),
            )
            .map_err(sql_err)
    }

    /// "Keep all as is": every listed replaced edit leaves the list.
    pub fn dismiss_all_conflicts(&self) -> P2pResult<usize> {
        self.conn
            .execute(
                &format!(
                    "UPDATE sync_conflicts SET dismissed_at = {NOW_SQL} WHERE dismissed_at IS NULL"
                ),
                [],
            )
            .map_err(sql_err)
    }

    /// "Restore all mine": puts back the newest replaced version of every
    /// entry (older ones of the same entry leave the list). Returns how many
    /// came back and how many could not (they refer to entries deleted since
    /// and stay listed).
    pub fn restore_all_conflicts(&self) -> P2pResult<(usize, usize)> {
        let listed: Vec<(i64, String)> = {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, uuid FROM sync_conflicts WHERE dismissed_at IS NULL ORDER BY id DESC",
                )
                .map_err(sql_err)?;
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(sql_err)?
                .collect::<Result<_, _>>()
                .map_err(sql_err)?
        };
        let mut seen = std::collections::HashSet::new();
        let (mut restored, mut failed) = (0, 0);
        for (id, uuid) in listed {
            if !seen.insert(uuid) {
                self.dismiss_conflict(id)?;
                continue;
            }
            // It came back with the transfer it is a part of.
            let Some(kept) = self.kept_edit(id)? else {
                continue;
            };
            match self.restore_kept(kept) {
                Ok(edits) => restored += edits,
                Err(_) => failed += 1,
            }
        }
        Ok((restored, failed))
    }

    /// Hide a replaced edit from the list: the user keeps the version as it is.
    pub fn dismiss_conflict(&self, id: i64) -> P2pResult<()> {
        self.conn
            .execute(
                &format!("UPDATE sync_conflicts SET dismissed_at = {NOW_SQL} WHERE id = ?1"),
                [id],
            )
            .map(|_| ())
            .map_err(sql_err)
    }
}
