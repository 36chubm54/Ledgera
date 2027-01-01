//! Changes of other devices: how they are taken, merged and written.

use super::*;

impl SyncEngine {
    /// Changes after a peer's cursor, oldest first; `true` when more remain.
    ///
    /// `echo_of` is the peer they go to: versions it wrote itself only came
    /// back here through it, so they go as placeholders that move its cursor
    /// without the payload (no echo of every change to its author). An asset
    /// with a day is the exception, see `fill_asset_dates`.
    pub fn changes_since(
        &self,
        lseq: i64,
        limit: usize,
        echo_of: Option<&str>,
    ) -> P2pResult<(Vec<Change>, bool)> {
        self.changes_unknown_to(lseq, limit, &|_, stamp| {
            echo_of.is_some_and(|peer| made_by(stamp, peer))
        })
    }

    /// [`SyncEngine::changes_since`] for a peer that has the versions `known`
    /// names by uuid and stamp.
    pub(crate) fn changes_unknown_to(
        &self,
        lseq: i64,
        limit: usize,
        known: &dyn Fn(&str, &str) -> bool,
    ) -> P2pResult<(Vec<Change>, bool)> {
        type Entry = (String, String, String, bool, i64, String, String);
        let rows: Vec<Entry> = {
            let mut stmt = self
                .conn
                .prepare_cached(
                    "SELECT uuid, table_name, hlc, deleted, lseq, base, changed FROM sync_entities
                     WHERE lseq > ?1 ORDER BY lseq LIMIT ?2",
                )
                .map_err(sql_err)?;
            stmt.query_map(
                (lseq, i64::try_from(limit + 1).unwrap_or(i64::MAX)),
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get::<_, i64>(3)? != 0,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                },
            )
            .map_err(sql_err)?
            .collect::<Result<_, _>>()
            .map_err(sql_err)?
        };
        let has_more = rows.len() > limit;
        let mut changes = Vec::new();
        for (uuid, table, stamp, deleted, row_lseq, base, changed) in rows.into_iter().take(limit) {
            let base = (!base.is_empty()).then_some(base);
            let changed = parse_changed(&changed);
            let Some(spec) = schema::spec(&table) else {
                // Unknown table (written by a newer build): send a placeholder
                // so the peer's cursor still moves past this entry.
                changes.push(Change {
                    table,
                    uuid,
                    hlc: String::new(),
                    deleted: true,
                    payload: None,
                    lseq: row_lseq,
                    base: None,
                    changed: None,
                });
                continue;
            };
            let mut change = Change {
                table,
                uuid,
                hlc: stamp,
                deleted,
                payload: None,
                lseq: row_lseq,
                base,
                changed: None,
            };
            if !deleted {
                // Deleted locally and not ingested yet: the tombstone comes later,
                // but the cursor must still move past this entry.
                let Some(local) = self.row_by_uuid(spec, &change.uuid)? else {
                    change.deleted = true;
                    change.hlc = String::new();
                    changes.push(change);
                    continue;
                };
                match local.get("updated_at") {
                    Some(Value::String(updated_at)) if *updated_at != change.hlc => {
                        change.hlc = updated_at.clone();
                    }
                    // What changed is known only for the journaled version.
                    _ => change.changed = changed,
                }
                // Its author may be a build that knew no days of an asset, or be
                // updated since: with a day the version goes back to it too.
                let has_a_day = spec.name == "assets"
                    && ASSET_DATES
                        .iter()
                        .any(|column| local.get(*column).is_some_and(Value::is_string));
                if !has_a_day && known(&change.uuid, &change.hlc) {
                    change.hlc = String::new();
                    change.deleted = true;
                    change.base = None;
                    change.changed = None;
                    changes.push(change);
                    continue;
                }
                change.payload = Some(self.encode(spec, &local)?);
            } else if known(&change.uuid, &change.hlc) {
                change.hlc = String::new();
                change.base = None;
            }
            changes.push(change);
        }
        // Placeholders only advance the cursor; peers never see them.
        let changes = changes
            .into_iter()
            .map(|change| {
                if change.hlc.is_empty() {
                    Change {
                        hlc: format!("{}{SKIP}", hlc::ZERO_PREFIX),
                        ..change
                    }
                } else {
                    change
                }
            })
            .collect();
        Ok((changes, has_more))
    }

    // --- applying ----------------------------------------------------------------

    /// Apply a page of remote changes atomically.
    ///
    /// `parked` counts changes that wait for a row they reference; they are
    /// retried with every later page and counted again once they land.
    pub fn apply(&self, changes: &[Change]) -> P2pResult<ApplyReport> {
        for change in changes {
            check_version(change)?;
        }
        let mut ordered: Vec<(usize, &Change)> = changes
            .iter()
            .filter_map(|change| Some((apply_order(change)?, change)))
            .collect();
        ordered.sort_by_key(|(order, _)| *order);
        let tables = changes.iter().map(|change| change.table.as_str()).collect();
        self.apply_ordered(
            &tables,
            ordered
                .into_iter()
                .map(|(_, change)| Ok(Cow::Borrowed(change))),
        )
    }

    /// Before `changes` of `feed`, with `left` more to come, delete many
    /// operations here, as after a restore on another device: a copy of the
    /// ledger next to it. Without room for a copy the exchange goes on all the
    /// same. `more`: this was not the last page. `left` is `None` when the
    /// sender does not tell, as an older build through the cloud: then a page
    /// that ends among deletions is taken for the beginning of many.
    ///
    /// One deletion over many pages makes one copy, before its first page. The
    /// next one makes another if anything was added or changed since, by this
    /// deletion too: what the journal numbers tell, not a clock.
    pub(crate) fn keep_before_deletion<'a>(
        &self,
        feed: &str,
        changes: impl IntoIterator<Item = &'a Change>,
        left: Option<u64>,
        more: bool,
    ) -> P2pResult<()> {
        // The cloud hands on what it has, and the rest may still be on its way there.
        let more = more || left.is_some_and(|left| left > 0);
        let copied = self.state_int(DELETION_COPY_LSEQ)?;
        let mut deleted = 0;
        let mut uncopied = false;
        let mut in_the_middle = false;
        for change in changes {
            // A placeholder deletes nothing.
            in_the_middle = change.deleted && !change.hlc.ends_with(SKIP);
            if in_the_middle && change.table == "records" {
                let held: Option<i64> = self
                    .conn
                    .one(
                        "SELECT COALESCE(e.lseq, 0) FROM records r
                         LEFT JOIN sync_entities e ON e.uuid = r.uuid WHERE r.uuid = ?1",
                        [&change.uuid],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(sql_err)?;
                deleted += i64::from(held.is_some());
                uncopied |= held.is_some_and(|lseq| lseq > copied);
            }
        }
        // A page that ends among deletions may hold only the first of them.
        if in_the_middle {
            let untold = if more { u64::MAX } else { 0 };
            deleted += i64::try_from(left.unwrap_or(untold)).unwrap_or(i64::MAX / 4);
        }
        let now = hlc::wall_ms() / 1000;
        let began = (self.state_text(DELETION_FEED)?.as_deref() == Some(feed))
            .then(|| self.state_int(DELETION_AT))
            .transpose()?
            .filter(|at| (0..DELETION_SILENCE_S).contains(&(now - at)));
        let needs_copy = match began {
            Some(_) => uncopied,
            None if self.deletes_many(deleted)? => self.changed_since_copy(copied)?,
            None => return Ok(()),
        };
        if needs_copy {
            let through = self.last_lseq()?;
            if let Ok(at) = ledgera_engine_storage::back_up_before_deletion(&self.db_path, now) {
                self.set_state(DELETION_COPY_LSEQ, &through.to_string())?;
                self.set_state(DELETION_COPY_AT, &at.to_string())?;
            }
        }
        if !more {
            self.set_state(DELETION_FEED, "")?;
        } else if began.is_none_or(|at| now - at > DELETION_SILENCE_S / 10) {
            self.set_state(DELETION_FEED, feed)?;
            self.set_state(DELETION_AT, &now.to_string())?;
        }
        Ok(())
    }

    fn deletes_many(&self, deleted: i64) -> P2pResult<bool> {
        if deleted < FEW_DELETIONS {
            return Ok(false);
        }
        let all: i64 = self
            .conn
            .one("SELECT COUNT(*) FROM records", [], |row| row.get(0))
            .map_err(sql_err)?;
        Ok(all > 0 && (deleted >= MANY_DELETIONS || deleted * 2 >= all))
    }

    /// Whether the ledger has something that the last copy, made when the
    /// journal ended at `copied`, does not.
    fn changed_since_copy(&self, copied: i64) -> P2pResult<bool> {
        let made_at = self.state_int(DELETION_COPY_AT)?;
        if made_at == 0 || !ledgera_engine_storage::has_deletion_backup(&self.db_path, made_at) {
            return Ok(true);
        }
        self.conn
            .one(
                "SELECT EXISTS (SELECT 1 FROM sync_entities WHERE lseq > ?1 AND deleted = 0)",
                [copied],
                |row| row.get(0),
            )
            .map_err(sql_err)
    }

    /// Apply a whole feed at once: all of it or, if anything breaks off,
    /// nothing. Rows come after those they refer to whatever the order they
    /// were sent in, so none has to wait for another. `written` hears how many
    /// are in after each.
    pub(crate) fn apply_load(
        &self,
        load: &Load,
        written: &dyn Fn(usize) -> P2pResult<()>,
    ) -> P2pResult<ApplyReport> {
        let mut ordered: Vec<&(usize, Packed)> = load.changes.iter().collect();
        ordered.sort_by_key(|(order, _)| *order);
        let tables = ordered
            .iter()
            .map(|(_, packed)| packed.head.table.as_str())
            .collect();
        // Pages written before the commit would lock out the screens, which read
        // the ledger meanwhile: a whole load stays in memory until then.
        self.spill(false)?;
        let done = self.apply_ordered(
            &tables,
            ordered.iter().enumerate().map(|(index, (_, packed))| {
                written(index)?;
                packed.open().map(Cow::Owned)
            }),
        );
        self.spill(true)?;
        done
    }

    fn spill(&self, on: bool) -> P2pResult<()> {
        self.conn
            .pragma_update(None, "cache_spill", on)
            .map_err(sql_err)
    }

    /// `changes` come in [`apply_order`]; `tables` are those the page named.
    fn apply_ordered<'a>(
        &self,
        tables: &HashSet<&str>,
        changes: impl Iterator<Item = P2pResult<Cow<'a, Change>>>,
    ) -> P2pResult<ApplyReport> {
        let now = hlc::wall_ms();
        let report = self.in_tx(|this| {
            let mut report = ApplyReport::default();
            let had_pending = this.pending_count()? > 0;
            for change in changes {
                let change = change?;
                let change = change.as_ref();
                if let Err(reason) = hlc::observe(&this.conn, &change.hlc, now) {
                    // A stamp far in the future (a peer with a wrong clock) waits
                    // in sync_pending until it is no longer ahead; the rest of
                    // the page still applies and the cursor moves on.
                    report.add(this.park(change, &reason.detail)?);
                    continue;
                }
                if had_pending {
                    this.forget_overtaken(change)?;
                }
                let status = this.apply_one(change)?;
                report.add_change(status, &change.table);
            }
            // Parked changes of any table may land in the retry below.
            let had_pending = this.pending_count()? > 0;
            this.retry_pending(&mut report)?;
            let touched =
                |names: &[&str]| had_pending || names.iter().any(|name| tables.contains(*name));
            this.recompute_derived(
                touched(&["debts", "debt_payments"]),
                touched(&["tags", "records"]),
            )?;
            this.conn
                .execute(
                    &format!(
                        "DELETE FROM sync_conflicts WHERE recorded_at < \
                         strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{CONFLICT_RETENTION}')"
                    ),
                    [],
                )
                .map_err(sql_err)?;
            Ok(report)
        })?;
        // Echoes of what this device already holds change nothing on screen.
        if !report.received_by_table.is_empty() {
            advance_ledger_revision(&self.db_path);
        }
        Ok(report)
    }

    /// At the end of a feed: what still waits for something deleted here waits
    /// in vain. It goes into the ledger without it, as the ledger of its author
    /// has it once the deletion gets there: an operation keeps neither the
    /// deleted tag nor the deleted debt, and a payment goes with its debt.
    /// Returns what took effect, by table.
    pub fn settle_waiting(&self) -> P2pResult<TableCounts> {
        let in_doubt = self.transfers_to_settle()?;
        if self.pending_count()? == 0 && in_doubt.is_empty() {
            return Ok(TableCounts::new());
        }
        self.settling.set(true);
        let settled = self.in_tx(|this| {
            let mut report = ApplyReport::default();
            this.retry_pending(&mut report)?;
            // What waited until now may have brought more of them.
            let in_doubt = this.transfers_to_settle()?;
            this.settle_transfers(&in_doubt, &mut report)?;
            this.recompute_derived(true, true)?;
            Ok(report.received_by_table)
        });
        self.settling.set(false);
        let settled = settled?;
        if !settled.is_empty() {
            advance_ledger_revision(&self.db_path);
        }
        Ok(settled)
    }

    fn transfers_to_settle(&self) -> P2pResult<BTreeSet<String>> {
        Ok(self
            .state_text(TRANSFERS_TO_SETTLE)?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    /// Two devices changed a transfer or its operations without seeing each
    /// other. Each entry has found its version, but not always the same way:
    /// fields of one may be merged where another was replaced as a whole. The
    /// transfer decides, and its operations say what it says.
    fn settle_transfers(
        &self,
        in_doubt: &BTreeSet<String>,
        report: &mut ApplyReport,
    ) -> P2pResult<()> {
        if in_doubt.is_empty() {
            return Ok(());
        }
        let transfers = schema::spec("transfers").ok_or("unknown table")?;
        let records = schema::spec("records").ok_or("unknown table")?;
        for transfer in in_doubt {
            let Some(row) = self.row_by_uuid(transfers, transfer)? else {
                continue;
            };
            let main = self.encode(transfers, &row)?;
            for uuid in self.operations_of(transfer)? {
                let Some(row) = self.row_by_uuid(records, &uuid)? else {
                    continue;
                };
                let now = self.encode(records, &row)?;
                let mut wanted = now.clone();
                let side = follow_transfer(&mut wanted, &main)?;
                // The base amount of a commission is only a consequence.
                let same = if side.is_some() {
                    wanted == now
                } else {
                    ["date", "wallet_id", "rate_at_operation_text"]
                        .iter()
                        .all(|column| wanted["fields"][column] == now["fields"][column])
                };
                if same {
                    continue;
                }
                wanted["by"] = Value::String(self.device_id.clone());
                let change = Change {
                    table: records.name.to_owned(),
                    uuid: uuid.clone(),
                    hlc: hlc::tick(&self.conn, hlc::wall_ms())?,
                    deleted: false,
                    payload: Some(wanted),
                    lseq: 0,
                    base: row
                        .get("updated_at")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    changed: None,
                };
                report.add_change(
                    self.apply_upsert(records, &uuid, &change, Some(row))?,
                    records.name,
                );
            }
        }
        self.set_state(TRANSFERS_TO_SETTLE, "[]")
    }

    /// The operations of a transfer, its commission too.
    pub(super) fn operations_of(&self, transfer: &str) -> P2pResult<Vec<String>> {
        self.conn
            .prepare_cached(
                "SELECT r.uuid FROM records r JOIN transfers t
                     ON r.transfer_id = t.id OR r.note = ?2 || t.id || ']'
                 WHERE t.uuid = ?1",
            )
            .map_err(sql_err)?
            .query_map([transfer, TRANSFER_MARKER], |row| row.get(0))
            .map_err(sql_err)?
            .collect::<Result<_, _>>()
            .map_err(sql_err)
    }

    /// Notes the transfer of a version made without seeing the one held here.
    fn doubt_transfer(
        &self,
        spec: &TableSpec,
        uuid: &str,
        local: &Row,
        change: &Change,
    ) -> P2pResult<()> {
        let Some(transfer) = change
            .payload
            .as_ref()
            .and_then(|payload| transfer_named_by(spec.name, uuid, payload))
        else {
            return Ok(());
        };
        let held = local
            .get("updated_at")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if merges(held, &change.hlc) || change.base.as_deref() == Some(held) {
            return Ok(());
        }
        let made_from: Option<String> = self
            .conn
            .one(
                "SELECT base FROM sync_entities WHERE uuid = ?1",
                [uuid],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        if made_from.as_ref() == Some(&change.hlc) {
            return Ok(());
        }
        let mut in_doubt = self.transfers_to_settle()?;
        if in_doubt.insert(self.resolve_alias(&transfer)?) {
            let text = serde_json::to_string(&in_doubt).map_err(|error| error.to_string())?;
            self.set_state(TRANSFERS_TO_SETTLE, &text)?;
        }
        Ok(())
    }

    /// A version held back for its stamp, when its author has sent another
    /// since: it put its clock right (see `clock_is_right`). Left here, the old
    /// one would take its place once its time comes.
    fn forget_overtaken(&self, change: &Change) -> P2pResult<()> {
        let held: Option<(String, i64)> = self
            .conn
            .one(
                "SELECT change, parked_ms FROM sync_pending WHERE uuid = ?1 AND reason LIKE ?2",
                [change.uuid.as_str(), CLOCK_AHEAD],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(sql_err)?;
        let Some((held, parked_ms)) = held else {
            return Ok(());
        };
        let same_author = serde_json::from_str::<Change>(&held)
            .is_ok_and(|held| stamp_device(&held.hlc) == stamp_device(&change.hlc));
        // Not one from before that another device hands on.
        let later = hlc::Timestamp::parse(&change.hlc)
            .is_ok_and(|stamp| stamp.millis + CLOCKS_DIFFER_MS > parked_ms);
        if same_author && later {
            self.conn
                .run("DELETE FROM sync_pending WHERE uuid = ?1", [&change.uuid])
                .map_err(sql_err)?;
        }
        Ok(())
    }

    fn retry_pending(&self, report: &mut ApplyReport) -> P2pResult<()> {
        loop {
            let mut parked: Vec<Change> = {
                let mut stmt = self
                    .conn
                    .prepare_cached("SELECT change FROM sync_pending")
                    .map_err(sql_err)?;
                stmt.query_map([], |row| row.get::<_, String>(0))
                    .map_err(sql_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(sql_err)?
                    .into_iter()
                    .filter_map(|text| serde_json::from_str(&text).ok())
                    .collect()
            };
            parked.sort_by_key(|change| schema::order(&change.table));
            let mut progress = false;
            for change in &parked {
                if hlc::observe(&self.conn, &change.hlc, hlc::wall_ms()).is_err() {
                    continue;
                }
                self.conn
                    .run("DELETE FROM sync_pending WHERE uuid = ?1", [&change.uuid])
                    .map_err(sql_err)?;
                let status = self.apply_one(change)?;
                if status != Status::Parked {
                    progress = true;
                    report.add_change(status, &change.table);
                }
            }
            if !progress {
                return Ok(());
            }
        }
    }

    fn park(&self, change: &Change, reason: &str) -> P2pResult<Status> {
        let text = serde_json::to_string(change).map_err(|error| error.to_string())?;
        self.conn
            .run(
                "INSERT OR REPLACE INTO sync_pending (uuid, change, reason, parked_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                (&change.uuid, text, reason, hlc::wall_ms()),
            )
            .map_err(sql_err)?;
        Ok(Status::Parked)
    }

    pub(super) fn resolve_alias(&self, uuid: &str) -> P2pResult<String> {
        Ok(self
            .conn
            .one(
                "SELECT uuid FROM sync_aliases WHERE alias = ?1",
                [uuid],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sql_err)?
            .unwrap_or_else(|| uuid.to_owned()))
    }

    /// Local id of a referenced row: `Ok(None)` for a null reference,
    /// `Err(waiting)` when the row has not arrived yet.
    fn local_id(&self, table: &str, uuid: &Value) -> P2pResult<Result<Value, String>> {
        let Value::String(uuid) = uuid else {
            return Ok(Ok(Value::Null));
        };
        let resolved = self.resolve_alias(uuid)?;
        let id: Option<i64> = self
            .conn
            .one(
                &format!("SELECT id FROM {table} WHERE uuid = ?1"),
                [&resolved],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        Ok(id
            .map(Value::from)
            .ok_or_else(|| format!("waiting for {table} {uuid}")))
    }

    fn is_deleted(&self, uuid: &Value) -> P2pResult<bool> {
        let Value::String(uuid) = uuid else {
            return Ok(false);
        };
        let uuid = self.resolve_alias(uuid)?;
        self.conn
            .one(
                "SELECT EXISTS (SELECT 1 FROM sync_entities WHERE uuid = ?1 AND deleted = 1)",
                [&uuid],
                |row| row.get(0),
            )
            .map_err(sql_err)
    }

    fn apply_one(&self, change: &Change) -> P2pResult<Status> {
        let Some(spec) = schema::spec(&change.table) else {
            return Ok(Status::Skipped);
        };
        let uuid = self.resolve_alias(&change.uuid)?;
        if change.deleted && uuid != change.uuid {
            // A tombstone for the losing uuid of a merged duplicate. The row
            // lives on under the winning uuid, so it must not be deleted here.
            return Ok(Status::Skipped);
        }
        if spec.name == "wallets" && !self.take_group_system_wallet(change)? {
            return Ok(Status::Skipped);
        }
        let known: Option<String> = self
            .conn
            .one(
                "SELECT hlc FROM sync_entities WHERE uuid = ?1",
                [&uuid],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        let local = self.row_by_uuid(spec, &uuid)?;
        let mut local_hlc = local
            .as_ref()
            .and_then(|row| row.get("updated_at"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let Some(known) = known
            && local_hlc.as_ref().is_none_or(|current| known > *current)
        {
            local_hlc = Some(known);
        }
        if let Some(local) = &local {
            self.doubt_transfer(spec, &uuid, local, change)?;
        }
        if let Some(local) = &local
            && let Some(merged) = self.merge_fields(spec, &uuid, local, change)?
        {
            return self.apply_upsert(spec, &uuid, &merged, Some(local.clone()));
        }
        if let Some(local) = &local
            && local_hlc.as_ref() == Some(&change.hlc)
        {
            return self.fill_asset_dates(spec, &uuid, change, local);
        }
        if local_hlc.is_some_and(|current| current >= change.hlc || merges(&current, &change.hlc)) {
            return Ok(Status::Skipped);
        }
        if spec.name == schema::DECISIONS && !change.deleted {
            return self.apply_decision(spec, &uuid, change, local);
        }
        if change.deleted {
            if let Some(local) = &local {
                self.keep_replaced(spec, &uuid, local, change)?;
            }
            self.apply_delete(spec, &uuid, change, local.is_some())
        } else {
            self.apply_upsert(spec, &uuid, change, local)
        }
    }

    /// A device that joins has a system wallet of its own, still with the floor
    /// stamp of `join_existing_group`. It becomes the group's, whatever uuid that
    /// has: restoring a backup used to give it a new one, with a tombstone for the
    /// old. Nobody else has seen this row yet, so it is renamed without a trace.
    /// `false` when the change is that tombstone, which must not take it away.
    fn take_group_system_wallet(&self, change: &Change) -> P2pResult<bool> {
        let own: Option<String> = self
            .conn
            .one(
                "SELECT uuid FROM wallets WHERE system = 1 AND updated_at LIKE ?1 || '%'",
                [hlc::ZERO_PREFIX],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        let Some(own) = own else { return Ok(true) };
        if change.deleted {
            return Ok(change.uuid != own);
        }
        let is_system = change
            .payload
            .as_ref()
            .and_then(|payload| payload.get("fields")?.get("system")?.as_i64())
            == Some(1);
        if is_system && change.uuid != own {
            self.conn
                .run(
                    "UPDATE wallets SET uuid = ?1 WHERE uuid = ?2",
                    (&change.uuid, &own),
                )
                .map_err(sql_err)?;
            for journal in ["sync_entities", "sync_outbox"] {
                self.conn
                    .run(&format!("DELETE FROM {journal} WHERE uuid = ?1"), [&own])
                    .map_err(sql_err)?;
            }
        }
        Ok(true)
    }

    /// The version this device already holds, which a build without
    /// [`ASSET_DATES`] took without them: the days it had to leave out are
    /// taken now. Not an edit, so the version keeps its stamp; it enters the
    /// journal again for the peers that read this device's copy before.
    fn fill_asset_dates(
        &self,
        spec: &TableSpec,
        uuid: &str,
        change: &Change,
        local: &Row,
    ) -> P2pResult<Status> {
        if spec.name != "assets" || change.deleted {
            return Ok(Status::Skipped);
        }
        let fields = change
            .payload
            .as_ref()
            .and_then(|payload| payload.get("fields"));
        let mut filled = false;
        for column in ASSET_DATES {
            let Some(day) = fields
                .and_then(|fields| fields.get(column))
                .and_then(Value::as_str)
            else {
                continue;
            };
            if local.get(column).is_some_and(Value::is_null) {
                self.conn
                    .execute(
                        &format!("UPDATE assets SET {column} = ?1 WHERE uuid = ?2"),
                        (day, uuid),
                    )
                    .map_err(sql_err)?;
                filled = true;
            }
        }
        if !filled {
            return Ok(Status::Skipped);
        }
        self.touch_remote(spec.name, uuid, change, false)?;
        Ok(Status::Applied)
    }

    /// A newer decision about a planned auto-payment.
    ///
    /// * A payment booked here is not undone by "skip" on another device.
    /// * Booked on both devices as two records (another date or wallet): the
    ///   later one stays and this device's record goes, so it is paid once.
    /// * A template or record that is already deleted never arrives, so the
    ///   decision must not wait for it.
    fn apply_decision(
        &self,
        spec: &TableSpec,
        uuid: &str,
        change: &Change,
        local: Option<Row>,
    ) -> P2pResult<Status> {
        let mut change = change.clone();
        let incoming = change
            .payload
            .as_mut()
            .and_then(|payload| payload.get_mut("fields"))
            .and_then(Value::as_object_mut);
        let Some(incoming) = incoming else {
            return Ok(Status::Skipped);
        };
        if self.is_tombstoned(incoming.get("template_id"))? {
            return Ok(Status::Skipped);
        }
        if self.is_tombstoned(incoming.get("record_id"))? {
            incoming.insert("record_id".to_owned(), Value::Null);
        }
        let text = |row: &Row, column: &str| {
            row.get(column)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let paid_here = local
            .as_ref()
            .is_some_and(|row| text(row, "status") == "paid");
        if paid_here && text(incoming, "status") == "skipped" {
            self.restamp(spec, uuid)?;
            return Ok(Status::Kept);
        }
        let replaced = match local.as_ref().and_then(|row| row.get("record_id")) {
            Some(record_id) if incoming.get("record_id").is_some_and(Value::is_string) => {
                self.uuid_of("records", record_id)?
            }
            _ => Value::Null,
        };
        let status = self.apply_upsert(spec, uuid, &change, local)?;
        if status == Status::Applied
            && let Value::String(replaced) = replaced
        {
            let current = self
                .row_by_uuid(spec, uuid)?
                .and_then(|row| row.get("record_id").cloned())
                .unwrap_or(Value::Null);
            if self.uuid_of("records", &current)? != Value::String(replaced.clone()) {
                self.delete_local("records", &replaced)?;
            }
        }
        Ok(status)
    }

    /// Whether a referenced row is known to be deleted.
    fn is_tombstoned(&self, uuid: Option<&Value>) -> P2pResult<bool> {
        let Some(Value::String(uuid)) = uuid else {
            return Ok(false);
        };
        Ok(self
            .conn
            .one(
                "SELECT deleted FROM sync_entities WHERE uuid = ?1",
                [self.resolve_alias(uuid)?],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sql_err)?
            == Some(1))
    }

    /// Re-publishes a row as it is here under a newer stamp, so that peers
    /// with another version take this one.
    fn restamp(&self, spec: &TableSpec, uuid: &str) -> P2pResult<()> {
        let stamp = hlc::tick(&self.conn, hlc::wall_ms())?;
        self.conn
            .run(
                &format!(
                    "UPDATE {} SET updated_at = ?1, updated_by = ?2 WHERE uuid = ?3",
                    spec.name
                ),
                (&stamp, &self.device_id, uuid),
            )
            .map_err(sql_err)?;
        self.touch(spec.name, uuid, &stamp, false)
    }

    /// Deletes a row as this device's own change, with a tombstone for peers.
    fn delete_local(&self, table: &str, uuid: &str) -> P2pResult<()> {
        self.conn
            .run(&format!("DELETE FROM {table} WHERE uuid = ?1"), [uuid])
            .map_err(sql_err)?;
        let stamp = hlc::tick(&self.conn, hlc::wall_ms())?;
        self.touch(table, uuid, &stamp, true)
    }

    /// Whether a row of another table may forbid deleting one of `table`,
    /// directly or through rows that go together with it.
    pub(super) fn deletes_can_be_refused(&self, table: &str) -> P2pResult<bool> {
        if let Some(guarded) = self.guarded.get() {
            return Ok(guarded.contains(table));
        }
        let keys: Vec<(String, String, String)> = self
            .conn
            .prepare(
                "SELECT child.name, key.\"table\", key.on_delete
                 FROM sqlite_master AS child, pragma_foreign_key_list(child.name) AS key
                 WHERE child.type = 'table'",
            )
            .map_err(sql_err)?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(sql_err)?
            .collect::<Result<_, _>>()
            .map_err(sql_err)?;
        let mut guarded = HashSet::new();
        loop {
            let before = guarded.len();
            for (child, parent, action) in &keys {
                let refuses = match action.as_str() {
                    "SET NULL" => false,
                    "CASCADE" => guarded.contains(child),
                    _ => true,
                };
                if refuses {
                    guarded.insert(parent.clone());
                }
            }
            if guarded.len() == before {
                break;
            }
        }
        Ok(self.guarded.get_or_init(|| guarded).contains(table))
    }

    fn apply_delete(
        &self,
        spec: &TableSpec,
        uuid: &str,
        change: &Change,
        exists: bool,
    ) -> P2pResult<Status> {
        if exists && spec.name == "mandatory_expenses" {
            // A trigger drops the template's decisions while capture is off;
            // delete them here so that the journal knows.
            let decisions: Vec<String> = self
                .conn
                .prepare_cached(&format!(
                    "SELECT d.uuid FROM {} d JOIN mandatory_expenses m ON m.id = d.template_id
                     WHERE m.uuid = ?1",
                    schema::DECISIONS
                ))
                .map_err(sql_err)?
                .query_map([uuid], |row| row.get(0))
                .map_err(sql_err)?
                .collect::<Result<_, _>>()
                .map_err(sql_err)?;
            for decision in decisions {
                self.delete_local(schema::DECISIONS, &decision)?;
            }
        }
        if exists {
            // RESTRICT must fire now, not at commit: check this delete eagerly.
            // Only where there is one: every change of the pragma makes SQLite
            // prepare all statements anew, for each of thousands of operations.
            let eager = self.deletes_can_be_refused(spec.name)?;
            if eager {
                self.conn
                    .execute_batch("PRAGMA defer_foreign_keys = OFF;")
                    .map_err(sql_err)?;
            }
            self.conn.run("SAVEPOINT sync_delete", []).map_err(sql_err)?;
            let deleted = self.conn.run(
                &format!("DELETE FROM {} WHERE uuid = ?1", spec.name),
                [uuid],
            );
            match deleted {
                Ok(_) => {
                    self.conn.run("RELEASE sync_delete", []).map_err(sql_err)?;
                    if eager {
                        self.conn
                            .execute_batch("PRAGMA defer_foreign_keys = ON;")
                            .map_err(sql_err)?;
                    }
                }
                Err(rusqlite::Error::SqliteFailure(error, _))
                    if error.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    // Still referenced here (a wallet that got records offline):
                    // keep the row and re-publish it with a newer stamp, so the
                    // peer restores it too. Money never silently disappears.
                    self.conn
                        .execute_batch(
                            "ROLLBACK TO sync_delete; RELEASE sync_delete;
                             PRAGMA defer_foreign_keys = ON;",
                        )
                        .map_err(sql_err)?;
                    self.restamp(spec, uuid)?;
                    return Ok(Status::Kept);
                }
                Err(error) => {
                    let _ = self
                        .conn
                        .execute_batch("ROLLBACK TO sync_delete; RELEASE sync_delete;");
                    return Err(sql_err(error));
                }
            }
        }
        self.touch_remote(spec.name, uuid, change, true)?;
        Ok(Status::Applied)
    }

    /// Payload fields and children with uuids turned into local ids.
    #[allow(clippy::type_complexity)]
    pub(super) fn resolve_fields(
        &self,
        spec: &TableSpec,
        change: &Change,
    ) -> P2pResult<Result<(Row, Map<String, Value>), String>> {
        let empty = Map::new();
        let payload = change.payload.as_ref();
        let mut fields = payload
            .and_then(|payload| payload.get("fields"))
            .and_then(Value::as_object)
            .unwrap_or(&empty)
            .clone();
        for (column, target) in spec.fks {
            let reference = fields.get(*column).cloned().unwrap_or(Value::Null);
            match self.local_id(target, &reference)? {
                Ok(local) => {
                    fields.insert((*column).to_owned(), local);
                }
                Err(_)
                    if self.settling.get()
                        && spec.outlives.contains(column)
                        && self.is_deleted(&reference)? =>
                {
                    fields.insert((*column).to_owned(), Value::Null);
                }
                Err(waiting) => return Ok(Err(waiting)),
            }
        }
        if spec.name == "records"
            && let Some(uuid) = fields
                .get("note")
                .and_then(Value::as_str)
                .and_then(|note| note.strip_prefix(TRANSFER_UUID_MARKER))
                .and_then(|rest| rest.strip_suffix(']'))
                .map(str::to_owned)
        {
            match self.local_id("transfers", &Value::String(uuid))? {
                Ok(id) => {
                    fields.insert(
                        "note".to_owned(),
                        Value::String(format!("{TRANSFER_MARKER}{id}]")),
                    );
                }
                Err(waiting) => return Ok(Err(waiting)),
            }
        }
        let mut children = Map::new();
        let payload_children = payload
            .and_then(|payload| payload.get("children"))
            .and_then(Value::as_object);
        for child in spec.children {
            let mut items = Vec::new();
            let incoming = payload_children
                .and_then(|map| map.get(child.table))
                .and_then(Value::as_array);
            'items: for item in incoming.into_iter().flatten() {
                let Some(item) = item.as_object() else {
                    continue;
                };
                let mut item = item.clone();
                for (column, target) in child.fks {
                    let reference = item.get(*column).cloned().unwrap_or(Value::Null);
                    match self.local_id(target, &reference)? {
                        Ok(local) => {
                            item.insert((*column).to_owned(), local);
                        }
                        Err(_)
                            if self.lets_go(child.target_deleted)
                                && self.is_deleted(&reference)? =>
                        {
                            continue 'items;
                        }
                        Err(waiting) => return Ok(Err(waiting)),
                    }
                }
                items.push(Value::Object(item));
            }
            if incoming.is_some() || child.since == 1 {
                children.insert(child.table.to_owned(), Value::Array(items));
            }
        }
        let known = &self.columns[spec.name];
        fields.retain(|column, _| known.contains(column));
        Ok(Ok((fields, children)))
    }

    fn lets_go(&self, target_deleted: TargetDeleted) -> bool {
        match target_deleted {
            TargetDeleted::Waits => false,
            TargetDeleted::Goes => true,
            TargetDeleted::GoesAtEnd => self.settling.get(),
        }
    }

    /// Whether the row goes together with something deleted here.
    fn gone_with_target(&self, spec: &TableSpec, change: &Change) -> P2pResult<bool> {
        if !self.settling.get() {
            return Ok(false);
        }
        let fields = change
            .payload
            .as_ref()
            .and_then(|payload| payload.get("fields"));
        for column in spec.goes_with {
            if let Some(target) = fields.and_then(|fields| fields.get(column))
                && self.is_deleted(target)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn find_duplicate(
        &self,
        spec: &TableSpec,
        change: &Change,
        fields: &Row,
        exclude_uuid: &str,
    ) -> P2pResult<Option<Row>> {
        if !spec.merge_duplicates {
            return Ok(None);
        }
        let payload_fields = change
            .payload
            .as_ref()
            .and_then(|payload| payload.get("fields"))
            .and_then(Value::as_object);
        if payload_fields.is_none_or(|fields| schema::natural_uuid(spec, fields).is_none()) {
            return Ok(None);
        }
        let mut conditions = Vec::new();
        let mut params: Vec<SqlValue> = Vec::new();
        for column in spec.natural_key {
            let value = fields.get(*column).cloned().unwrap_or(Value::Null);
            if *column == "name" && value.is_string() {
                conditions.push(format!(
                    "lower(trim(name)) = lower(trim(?{}))",
                    params.len() + 1
                ));
            } else {
                conditions.push(format!("{column} IS ?{}", params.len() + 1));
            }
            params.push(to_sql(&value));
        }
        params.push(SqlValue::Text(exclude_uuid.to_owned()));
        let mut columns: Vec<String> = self.columns[spec.name].clone();
        for extra in [spec.key, "uuid", "updated_at", "updated_by"] {
            if !columns.iter().any(|column| column == extra) {
                columns.push(extra.to_owned());
            }
        }
        let sql = format!(
            "SELECT {} FROM {} WHERE {} AND uuid <> ?{}",
            columns.join(", "),
            spec.name,
            conditions.join(" AND "),
            params.len()
        );
        self.conn
            .one(&sql, params_from_iter(params.iter()), |row| {
                let mut object = Map::new();
                for (index, column) in columns.iter().enumerate() {
                    object.insert(column.clone(), to_json(row.get_ref(index)?));
                }
                Ok(object)
            })
            .optional()
            .map_err(sql_err)
    }

    /// A peer's version and the local one were both made from the same
    /// version and changed different fields: the merge of the two, which
    /// every device that holds both builds the same (fields, author, stamp).
    /// `None` when they cannot be merged and the newer one wins as a whole.
    fn merge_fields(
        &self,
        spec: &TableSpec,
        uuid: &str,
        local: &Row,
        change: &Change,
    ) -> P2pResult<Option<Change>> {
        if !spec.merge_fields || change.deleted {
            return Ok(None);
        }
        let (Some(base), Some(theirs), Some(payload)) =
            (&change.base, &change.changed, &change.payload)
        else {
            return Ok(None);
        };
        let Some(local_hlc) = local.get("updated_at").and_then(Value::as_str) else {
            return Ok(None);
        };
        if base.is_empty()
            || theirs.is_empty()
            || local_hlc == change.hlc
            || merges(local_hlc, &change.hlc)
            || merges(&change.hlc, local_hlc)
        {
            return Ok(None);
        }
        let journaled: Option<(String, String, String)> = self
            .conn
            .one(
                "SELECT hlc, base, changed FROM sync_entities WHERE uuid = ?1 AND deleted = 0",
                [uuid],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(sql_err)?;
        let Some((hlc, local_base, ours)) = journaled else {
            return Ok(None);
        };
        let Some(ours) = parse_changed(&ours) else {
            return Ok(None);
        };
        if hlc != local_hlc || local_base != *base || ours.is_empty() {
            return Ok(None);
        }
        if ours.iter().any(|name| theirs.contains(name)) {
            return Ok(None);
        }
        let mut merged = self.encode(spec, local)?;
        for name in theirs {
            if name == "children" {
                merged["children"] = payload.get("children").cloned().unwrap_or(Value::Null);
            } else if let Some(value) = payload.get("fields").and_then(|fields| fields.get(name)) {
                merged["fields"][name] = value.clone();
            }
        }
        // One moved the money out of a wallet, the other into it.
        if spec.name == "transfers"
            && merged["fields"]["from_wallet_id"] == merged["fields"]["to_wallet_id"]
        {
            return Ok(None);
        }
        let theirs_newer = change.hlc.as_str() > local_hlc;
        let (newer, older) = if theirs_newer {
            (change.hlc.as_str(), local_hlc)
        } else {
            (local_hlc, change.hlc.as_str())
        };
        if theirs_newer {
            merged["by"] = payload.get("by").cloned().unwrap_or(Value::Null);
        }
        let mut names: Vec<String> = ours.into_iter().chain(theirs.iter().cloned()).collect();
        names.sort();
        names.dedup();
        Ok(Some(Change {
            table: change.table.clone(),
            uuid: change.uuid.clone(),
            hlc: format!("{newer}{MERGE_MARK}{older}"),
            deleted: false,
            payload: Some(merged),
            lseq: 0,
            base: Some(base.clone()),
            changed: Some(names),
        }))
    }

    /// A peer replaces (or deletes) an edit made on this device: keep the old
    /// version for 30 days so the user can see it and restore it.
    fn keep_replaced(
        &self,
        spec: &TableSpec,
        uuid: &str,
        local: &Row,
        change: &Change,
    ) -> P2pResult<()> {
        if spec.name == schema::DECISIONS {
            // Not an entry the user could look at or restore.
            return Ok(());
        }
        let local_by = local.get("updated_by").and_then(Value::as_str);
        if local_by != Some(self.device_id.as_str()) {
            return Ok(());
        }
        let local_hlc = local.get("updated_at").and_then(Value::as_str);
        if local_hlc.is_some_and(|stamp| stamp.starts_with(hlc::ZERO_PREFIX)) {
            // A default this device had before it joined (the floor stamp of
            // `join_existing_group`): it exists to give way to the group's.
            return Ok(());
        }
        if local_hlc.is_some_and(|stamp| merges(&change.hlc, stamp)) {
            // Merged field by field from this device's version: nothing lost.
            return Ok(());
        }
        if change.base.is_some() && change.base.as_deref() == local_hlc {
            // The author had this device's version and changed it later on
            // purpose: an ordinary edit, not one made without seeing ours.
            return Ok(());
        }
        let lost = self.encode(spec, local)?;
        if !change.deleted {
            let incoming = change.payload.clone().unwrap_or(Value::Null);
            if lost.get("fields") == incoming.get("fields")
                && same_children(lost.get("children"), incoming.get("children"))
            {
                return Ok(());
            }
        }
        let lost_hlc = local
            .get("updated_at")
            .and_then(Value::as_str)
            .unwrap_or_default();
        self.conn
            .run(
                "INSERT INTO sync_conflicts
                    (table_name, uuid, lost_hlc, won_hlc, lost_payload)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                (spec.name, uuid, lost_hlc, &change.hlc, lost.to_string()),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    fn apply_upsert(
        &self,
        spec: &TableSpec,
        uuid: &str,
        change: &Change,
        local: Option<Row>,
    ) -> P2pResult<Status> {
        if self.gone_with_target(spec, change)? {
            return Ok(Status::Skipped);
        }
        let (fields, children) = match self.resolve_fields(spec, change)? {
            Ok(resolved) => resolved,
            Err(waiting) => return self.park(change, &waiting),
        };
        let incoming_by = change
            .payload
            .as_ref()
            .and_then(|payload| payload.get("by"))
            .and_then(Value::as_str);
        match &local {
            None => {
                if let Some(duplicate) = self.find_duplicate(spec, change, &fields, &change.uuid)? {
                    return self.merge_duplicate(spec, change, &fields, &children, &duplicate);
                }
            }
            Some(_) if spec.merge_duplicates && spec.children.is_empty() => {
                // A rename that lands on another local row's natural key (tag
                // "trip" renamed to "food" while "food" was created here): the
                // two rows are one logical row now, merge them like new ones.
                if let Some(duplicate) = self.find_duplicate(spec, change, &fields, uuid)? {
                    return self.merge_renamed_duplicate(spec, uuid, change, &fields, &duplicate);
                }
            }
            Some(_) => {}
        }
        if let Some(local) = &local
            && incoming_by != Some(&self.device_id)
        {
            self.keep_replaced(spec, uuid, local, change)?;
        }
        self.conn
            .run("SAVEPOINT sync_upsert", [])
            .map_err(sql_err)?;
        let written = self
            .write_row(spec, uuid, change, &fields, local.is_some())
            .and_then(|()| self.write_children(spec, uuid, &children));
        match written {
            Ok(()) => {
                self.conn
                    .run("RELEASE sync_upsert", [])
                    .map_err(sql_err)?;
            }
            Err(error) => {
                self.conn
                    .execute_batch("ROLLBACK TO sync_upsert; RELEASE sync_upsert;")
                    .map_err(sql_err)?;
                return self.park(change, &format!("constraint: {error}"));
            }
        }
        self.touch_remote(spec.name, uuid, change, false)?;
        if self.keeps_unsent_children(spec, uuid, &children)? {
            // The author knows nothing of the rows that stayed: a version of
            // their own carries them there once that build is updated.
            self.restamp(spec, uuid)?;
        }
        Ok(Status::Applied)
    }

    /// Child rows here that the payload was too old to speak of.
    fn keeps_unsent_children(
        &self,
        spec: &TableSpec,
        uuid: &str,
        sent: &Map<String, Value>,
    ) -> P2pResult<bool> {
        for child in spec.children {
            if sent.contains_key(child.table) {
                continue;
            }
            let kept: bool = self
                .conn
                .one(
                    &format!(
                        "SELECT EXISTS (SELECT 1 FROM {} WHERE {} =
                            (SELECT {} FROM {} WHERE uuid = ?1))",
                        child.table, child.parent_column, child.parent_key, spec.name
                    ),
                    [uuid],
                    |row| row.get(0),
                )
                .map_err(sql_err)?;
            if kept {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn author(change: &Change) -> String {
        change
            .payload
            .as_ref()
            .and_then(|payload| payload.get("by"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                change
                    .hlc
                    .splitn(3, '-')
                    .nth(2)
                    .unwrap_or_default()
                    .to_owned()
            })
    }

    fn write_row(
        &self,
        spec: &TableSpec,
        uuid: &str,
        change: &Change,
        fields: &Row,
        exists: bool,
    ) -> P2pResult<()> {
        let by = Self::author(change);
        let mut values: Vec<SqlValue> = fields.values().map(to_sql).collect();
        if exists {
            let assignments: Vec<String> = fields
                .keys()
                .enumerate()
                .map(|(index, column)| format!("{column} = ?{}", index + 1))
                .collect();
            let base = values.len();
            values.push(SqlValue::Text(change.hlc.clone()));
            values.push(SqlValue::Text(by));
            values.push(SqlValue::Text(uuid.to_owned()));
            let mut sql = format!("UPDATE {} SET ", spec.name);
            if !assignments.is_empty() {
                sql.push_str(&assignments.join(", "));
                sql.push_str(", ");
            }
            sql.push_str(&format!(
                "updated_at = ?{}, updated_by = ?{} WHERE uuid = ?{}",
                base + 1,
                base + 2,
                base + 3
            ));
            self.conn
                .run(&sql, params_from_iter(values.iter()))
                .map_err(sql_err)?;
            return Ok(());
        }
        let mut columns: Vec<String> = fields.keys().cloned().collect();
        if spec.name == "debts" {
            // Derived columns: seeded here, recomputed after the page.
            if !columns
                .iter()
                .any(|column| column == "remaining_amount_minor")
            {
                columns.push("remaining_amount_minor".to_owned());
                values.push(to_sql(
                    fields.get("total_amount_minor").unwrap_or(&Value::from(0)),
                ));
            }
            if !columns.iter().any(|column| column == "status") {
                columns.push("status".to_owned());
                values.push(SqlValue::Text("open".to_owned()));
            }
        }
        columns.extend(["uuid", "updated_at", "updated_by"].map(str::to_owned));
        values.push(SqlValue::Text(uuid.to_owned()));
        values.push(SqlValue::Text(change.hlc.clone()));
        values.push(SqlValue::Text(by));
        let marks: Vec<String> = (1..=values.len())
            .map(|index| format!("?{index}"))
            .collect();
        self.conn
            .run(
                &format!(
                    "INSERT INTO {} ({}) VALUES ({})",
                    spec.name,
                    columns.join(", "),
                    marks.join(", ")
                ),
                params_from_iter(values.iter()),
            )
            .map_err(sql_err)?;
        Ok(())
    }

    fn write_children(
        &self,
        spec: &TableSpec,
        uuid: &str,
        children: &Map<String, Value>,
    ) -> P2pResult<()> {
        if spec.children.is_empty() {
            return Ok(());
        }
        let Some(parent) = self.row_by_uuid(spec, uuid)? else {
            return Err(format!("{} {uuid} vanished while writing", spec.name).into());
        };
        for child in spec.children {
            // Left out by a build that does not know the table.
            if !children.contains_key(child.table) {
                continue;
            }
            let key = to_sql(parent.get(child.parent_key).unwrap_or(&Value::Null));
            self.conn
                .run(
                    &format!(
                        "DELETE FROM {} WHERE {} = ?1",
                        child.table, child.parent_column
                    ),
                    [&key],
                )
                .map_err(sql_err)?;
            let items = children
                .get(child.table)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let known = &self.child_columns[child.table];
            for item in items {
                let Some(item) = item.as_object() else {
                    continue;
                };
                let mut columns = vec![child.parent_column.to_owned()];
                let mut values = vec![key.clone()];
                for (column, value) in item {
                    if known.contains(column) {
                        columns.push(column.clone());
                        values.push(to_sql(value));
                    }
                }
                let marks: Vec<String> = (1..=values.len())
                    .map(|index| format!("?{index}"))
                    .collect();
                self.conn
                    .run(
                        &format!(
                            "INSERT INTO {} ({}) VALUES ({})",
                            child.table,
                            columns.join(", "),
                            marks.join(", ")
                        ),
                        params_from_iter(values.iter()),
                    )
                    .map_err(sql_err)?;
            }
        }
        Ok(())
    }

    /// Two devices created the same logical row: keep the smaller uuid everywhere.
    fn merge_duplicate(
        &self,
        spec: &TableSpec,
        change: &Change,
        fields: &Row,
        children: &Map<String, Value>,
        duplicate: &Row,
    ) -> P2pResult<Status> {
        let local_uuid = duplicate
            .get("uuid")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let (winner, loser) = if change.uuid < local_uuid {
            let winner = change.uuid.clone();
            self.conn
                .execute_batch("SAVEPOINT sync_merge")
                .map_err(sql_err)?;
            let written = self
                .conn
                .run(
                    &format!("UPDATE {} SET uuid = ?1 WHERE uuid = ?2", spec.name),
                    (&winner, &local_uuid),
                )
                .map_err(sql_err)
                .and_then(|_| self.write_row(spec, &winner, change, fields, true))
                .and_then(|()| self.write_children(spec, &winner, children));
            if let Err(error) = written {
                // Same as apply_upsert: park the change instead of failing the
                // whole page, or this peer would stay stuck on it forever.
                self.conn
                    .execute_batch("ROLLBACK TO sync_merge; RELEASE sync_merge;")
                    .map_err(sql_err)?;
                return self.park(change, &format!("constraint: {error}"));
            }
            self.conn
                .execute_batch("RELEASE sync_merge")
                .map_err(sql_err)?;
            self.touch_remote(spec.name, &winner, change, false)?;
            (winner, local_uuid)
        } else {
            (local_uuid, change.uuid.clone())
        };
        self.conn
            .run(
                "INSERT OR REPLACE INTO sync_aliases (alias, uuid) VALUES (?1, ?2)",
                (&loser, &winner),
            )
            .map_err(sql_err)?;
        // A newer tombstone for the losing uuid makes every peer drop its copy.
        let stamp = hlc::tick(&self.conn, hlc::wall_ms())?;
        self.touch(spec.name, &loser, &stamp, true)?;
        Ok(Status::Merged)
    }

    /// Merge two existing local rows that now share a natural key: references
    /// to the losing row move to the winner (smaller uuid), the loser is
    /// deleted, aliased and tombstoned so every peer converges.
    fn merge_renamed_duplicate(
        &self,
        spec: &TableSpec,
        uuid: &str,
        change: &Change,
        fields: &Row,
        duplicate: &Row,
    ) -> P2pResult<Status> {
        let other_uuid = duplicate
            .get("uuid")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let incoming_wins = uuid < other_uuid.as_str();
        let (winner, loser) = if incoming_wins {
            (uuid.to_owned(), other_uuid.clone())
        } else {
            (other_uuid.clone(), uuid.to_owned())
        };
        self.conn
            .execute_batch("SAVEPOINT sync_merge_rename")
            .map_err(sql_err)?;
        let merged = (|| -> P2pResult<()> {
            let id_of = |row_uuid: &str| -> P2pResult<Value> {
                self.conn
                    .query_row(
                        &format!("SELECT {} FROM {} WHERE uuid = ?1", spec.key, spec.name),
                        [row_uuid],
                        |row| Ok(to_json(row.get_ref(0)?)),
                    )
                    .map_err(sql_err)
            };
            let winner_id = to_sql(&id_of(&winner)?);
            let loser_id = to_sql(&id_of(&loser)?);
            self.repoint_references(spec.name, &loser_id, &winner_id)?;
            self.conn
                .execute(
                    &format!("DELETE FROM {} WHERE uuid = ?1", spec.name),
                    [&loser],
                )
                .map_err(sql_err)?;
            let winner_stamp: Option<String> = self
                .conn
                .query_row(
                    &format!("SELECT updated_at FROM {} WHERE uuid = ?1", spec.name),
                    [&winner],
                    |row| row.get(0),
                )
                .map_err(sql_err)?;
            if incoming_wins || winner_stamp.is_none_or(|stamp| stamp < change.hlc) {
                self.write_row(spec, &winner, change, fields, true)?;
                self.touch_remote(spec.name, &winner, change, false)?;
            }
            Ok(())
        })();
        if let Err(error) = merged {
            self.conn
                .execute_batch("ROLLBACK TO sync_merge_rename; RELEASE sync_merge_rename;")
                .map_err(sql_err)?;
            return self.park(change, &format!("constraint: {error}"));
        }
        self.conn
            .execute_batch("RELEASE sync_merge_rename")
            .map_err(sql_err)?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO sync_aliases (alias, uuid) VALUES (?1, ?2)",
                (&loser, &winner),
            )
            .map_err(sql_err)?;
        let stamp = hlc::tick(&self.conn, hlc::wall_ms())?;
        self.touch(spec.name, &loser, &stamp, true)?;
        Ok(Status::Merged)
    }

    /// Point every synced reference to `table` row `from` at row `to`.
    fn repoint_references(&self, table: &str, from: &SqlValue, to: &SqlValue) -> P2pResult<()> {
        for spec in schema::TABLES {
            for (column, target) in spec.fks {
                if *target == table {
                    self.conn
                        .execute(
                            &format!("UPDATE {} SET {column} = ?1 WHERE {column} = ?2", spec.name),
                            [to, from],
                        )
                        .map_err(sql_err)?;
                }
            }
            for child in spec.children {
                for (column, target) in child.fks {
                    if *target == table {
                        // A parent linked to both rows keeps one link.
                        self.conn
                            .execute(
                                &format!(
                                    "UPDATE OR IGNORE {} SET {column} = ?1 WHERE {column} = ?2",
                                    child.table
                                ),
                                [to, from],
                            )
                            .map_err(sql_err)?;
                        self.conn
                            .execute(
                                &format!("DELETE FROM {} WHERE {column} = ?1", child.table),
                                [from],
                            )
                            .map_err(sql_err)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Derived columns never travel: recompute them from the synced rows.
    /// Only the parts a page touched: rewriting every debt and tag on each
    /// page made a long first sync slower with every page.
    fn recompute_derived(&self, debts: bool, tags: bool) -> P2pResult<()> {
        let paid = "COALESCE((SELECT SUM(p.principal_paid_minor) FROM debt_payments p \
                    WHERE p.debt_id = debts.id \
                      AND p.operation_type NOT IN ('debt_take', 'loan_give')), 0)";
        let last_payment =
            "(SELECT MAX(p.payment_date) FROM debt_payments p WHERE p.debt_id = debts.id)";
        if debts {
            self.conn
            .execute(
                &format!(
                    "UPDATE debts SET
                        remaining_amount_minor = MAX(0, MIN(total_amount_minor, total_amount_minor - {paid})),
                        status = CASE WHEN total_amount_minor - {paid} <= 0 THEN 'closed' ELSE 'open' END,
                        closed_at = CASE WHEN total_amount_minor - {paid} <= 0
                            THEN COALESCE(closed_at, {last_payment}, created_at) ELSE NULL END"
                ),
                [],
            )
            .map_err(sql_err)?;
        }
        if tags {
            self.conn
                .execute(
                    "UPDATE tags SET
                    usage_count = COALESCE(
                        (SELECT COUNT(*) FROM record_tags rt WHERE rt.tag_id = tags.id), 0),
                    last_used_at = COALESCE(
                        (SELECT MAX(r.date) FROM record_tags rt
                         JOIN records r ON r.id = rt.record_id WHERE rt.tag_id = tags.id), '')",
                    [],
                )
                .map_err(sql_err)?;
        }
        Ok(())
    }

    // --- peers -------------------------------------------------------------------
}
