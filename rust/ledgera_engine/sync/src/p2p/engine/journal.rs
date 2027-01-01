//! What this device changed: from the outbox of the ledger to the journal peers read.

use super::*;

impl SyncEngine {
    pub(super) fn set_last_lseq(&self, lseq: i64) -> P2pResult<()> {
        self.conn
            .run(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('lseq', ?1)",
                [lseq.to_string()],
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// The ledger is again what it was, while others may have read its journal
    /// up to `through` meanwhile. Every entry gets a number after that, in the
    /// same order, or the old ones would look as if they had been read.
    pub(crate) fn renumber_after(&self, through: i64) -> P2pResult<()> {
        self.in_tx(|this| {
            let base = this.last_lseq()?.max(through).max(hlc::wall_ms());
            let entries = this
                .conn
                .execute(
                    "UPDATE sync_entities SET lseq = ?1 + place.number
                     FROM (SELECT uuid, ROW_NUMBER() OVER (ORDER BY lseq) AS number
                           FROM sync_entities) AS place
                     WHERE place.uuid = sync_entities.uuid",
                    [base],
                )
                .map_err(sql_err)?;
            this.set_last_lseq(base + i64::try_from(entries).unwrap_or(0))?;
            this.conn
                .execute("UPDATE sync_peers SET sent_lseq = NULL", [])
                .map_err(sql_err)?;
            // The cloud's place is a number of this journal as well.
            crate::relay::position::send_all_again(this)
        })
    }

    /// Journals a version made here: its base is the version journaled before.
    pub(super) fn touch(&self, table: &str, uuid: &str, stamp: &str, deleted: bool) -> P2pResult<()> {
        let previous: Option<(String, String)> = self
            .conn
            .one(
                "SELECT hlc, fields FROM sync_entities WHERE uuid = ?1",
                [uuid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(sql_err)?;
        if previous.as_ref().is_some_and(|(hlc, _)| hlc == stamp) {
            // Already journaled (two outbox entries for one row): journaling
            // it again would make the version its own base.
            return Ok(());
        }
        let (base, old_hashes) = previous.unwrap_or_default();
        let mut hashes = String::new();
        let mut changed = String::new();
        if let Some(spec) = schema::spec(table).filter(|spec| spec.merge_fields && !deleted)
            && let Some(row) = self.row_by_uuid(spec, uuid)?
        {
            let new_hashes = field_hashes(&self.encode(spec, &row)?);
            if let Some(names) = changed_fields(&old_hashes, &new_hashes) {
                changed = serde_json::to_string(&names).map_err(|error| error.to_string())?;
            }
            hashes = encode_hashes(&new_hashes);
        }
        self.journal(
            table,
            uuid,
            stamp,
            deleted,
            Lineage {
                base: &base,
                hashes: &hashes,
                changed: &changed,
            },
        )
    }

    /// Journals a peer's version with the base its author had.
    pub(super) fn touch_remote(
        &self,
        table: &str,
        uuid: &str,
        change: &Change,
        deleted: bool,
    ) -> P2pResult<()> {
        let mut hashes = String::new();
        let mut changed = String::new();
        if !deleted
            && schema::spec(table).is_some_and(|spec| spec.merge_fields)
            && let Some(payload) = &change.payload
        {
            hashes = encode_hashes(&field_hashes(payload));
            if let Some(names) = &change.changed {
                changed = serde_json::to_string(names).map_err(|error| error.to_string())?;
            }
        }
        self.journal(
            table,
            uuid,
            &change.hlc,
            deleted,
            Lineage {
                base: change.base.as_deref().unwrap_or(""),
                hashes: &hashes,
                changed: &changed,
            },
        )
    }

    fn journal(
        &self,
        table: &str,
        uuid: &str,
        stamp: &str,
        deleted: bool,
        lineage: Lineage<'_>,
    ) -> P2pResult<()> {
        let Lineage {
            base,
            hashes,
            changed,
        } = lineage;
        let lseq = self.next_lseq()?;
        self.conn
            .run(
                "INSERT INTO sync_entities
                    (uuid, table_name, hlc, deleted, lseq, base, fields, changed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(uuid) DO UPDATE SET
                    table_name = excluded.table_name, hlc = excluded.hlc,
                    deleted = excluded.deleted, lseq = excluded.lseq, base = excluded.base,
                    fields = excluded.fields, changed = excluded.changed",
                (
                    uuid,
                    table,
                    stamp,
                    i64::from(deleted),
                    lseq,
                    base,
                    hashes,
                    changed,
                ),
            )
            .map_err(sql_err)?;
        Ok(())
    }

    /// Move local edits (`sync_outbox`) into the journal. Returns how many.
    pub fn ingest(&self) -> P2pResult<usize> {
        // Runs before every page of an exchange, and a commit waits for the
        // disk several times: a slow one makes a long feed wait for minutes.
        if self.journal_is_complete()? {
            return Ok(0);
        }
        self.in_tx(|this| {
            this.canonicalize_new_rows()?;
            let mut count = 0;
            let pending: Vec<(String, String, String, String)> = {
                let mut stmt = this
                    .conn
                    .prepare_cached(
                        "SELECT table_name, uuid, op, hlc FROM sync_outbox
                         WHERE synced_at IS NULL ORDER BY seq",
                    )
                    .map_err(sql_err)?;
                stmt.query_map([], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .map_err(sql_err)?
                .collect::<Result<_, _>>()
                .map_err(sql_err)?
            };
            for (table, uuid, op, stamp) in pending {
                let Some(spec) = schema::spec(&table) else {
                    continue;
                };
                if op == "delete" {
                    this.touch(spec.name, &uuid, &stamp, true)?;
                } else {
                    let current: Option<String> = this
                        .conn
                        .one(
                            &format!("SELECT updated_at FROM {} WHERE uuid = ?1", spec.name),
                            [&uuid],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(sql_err)?;
                    // Deleted later: the delete entry follows.
                    let Some(current) = current else { continue };
                    this.touch(spec.name, &uuid, &current, false)?;
                }
                count += 1;
            }
            this.conn
                .run(
                    &format!(
                        "UPDATE sync_outbox SET synced_at = {NOW_SQL} WHERE synced_at IS NULL"
                    ),
                    [],
                )
                .map_err(sql_err)?;
            count += this.enroll_unknown_rows()?;
            Ok(count)
        })
    }

    /// Whether this device gave out stamps that its peers refuse: its clock was
    /// more than a day ahead, or is now behind by as much.
    pub fn stamps_run_ahead(&self) -> P2pResult<bool> {
        Ok(self.state_int("hlc_ms")? > hlc::wall_ms() + hlc::MAX_DRIFT_MS)
    }

    /// Another device or the cloud server has just shown that the clock of this
    /// device is right. If it ran ahead before, stamps would stay there for as
    /// long, and peers would take none of the edits: what was stamped so gets
    /// new stamps in the same order, and the clock goes on from now.
    ///
    /// Never without such a witness: a clock that is behind looks the same from
    /// here, and edits with its stamps would lose to the versions they change.
    pub fn clock_is_right(&self) -> P2pResult<()> {
        if !self.stamps_run_ahead()? {
            return Ok(());
        }
        self.ingest()?;
        self.in_tx(|this| {
            if !this.journal_is_complete()? {
                // Edited this very moment: the next exchange sees to it.
                return Ok(());
            }
            let now = hlc::wall_ms();
            let limit = format!("{:013}", now + hlc::MAX_DRIFT_MS);
            type Entry = (String, String, bool, String, String, String);
            let ahead: Vec<Entry> = this
                .conn
                .prepare(
                    "SELECT uuid, table_name, deleted, base, fields, changed FROM sync_entities
                     WHERE hlc > ?1 ORDER BY hlc",
                )
                .map_err(sql_err)?
                .query_map([&limit], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get::<_, i64>(2)? != 0,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })
                .map_err(sql_err)?
                .collect::<Result<_, _>>()
                .map_err(sql_err)?;
            this.set_state("hlc_ms", &now.to_string())?;
            this.set_state("hlc_counter", "0")?;
            for (uuid, table, deleted, base, hashes, changed) in ahead {
                let Some(spec) = schema::spec(&table) else {
                    continue;
                };
                let stamp = hlc::tick(&this.conn, now)?;
                if !deleted {
                    this.conn
                        .run(
                            &format!(
                                "UPDATE {} SET updated_at = ?1, updated_by = ?2 WHERE uuid = ?3",
                                spec.name
                            ),
                            (&stamp, &this.device_id, &uuid),
                        )
                        .map_err(sql_err)?;
                }
                // Still made from the version it was made from.
                let lineage = Lineage {
                    base: &base,
                    hashes: &hashes,
                    changed: &changed,
                };
                this.journal(spec.name, &uuid, &stamp, deleted, lineage)?;
            }
            Ok(())
        })
    }

    /// Call once when this device joins devices that already sync.
    ///
    /// Rows that exist on every device by construction (the system wallet,
    /// tags and distribution items by name, auto-payments, monthly snapshots)
    /// get the lowest possible stamp, so the group's versions win over this
    /// device's defaults instead of resetting, say, an initial balance.
    pub fn join_existing_group(&self) -> P2pResult<usize> {
        let floor = format!("{}-{}", hlc::ZERO_PREFIX, self.device_id);
        self.in_tx(|this| {
            this.canonicalize_new_rows()?;
            let mut count = 0;
            for spec in TABLES.iter().filter(|spec| !spec.natural_key.is_empty()) {
                for (uuid, fields) in this.rows_with_fields(spec, None)? {
                    if schema::natural_uuid(spec, &fields).as_deref() != Some(uuid.as_str()) {
                        continue;
                    }
                    this.conn
                        .run(
                            &format!("UPDATE {} SET updated_at = ?1 WHERE uuid = ?2", spec.name),
                            (&floor, &uuid),
                        )
                        .map_err(sql_err)?;
                    this.conn
                        .run(
                            "UPDATE sync_outbox SET synced_at = 'join'
                             WHERE uuid = ?1 AND synced_at IS NULL",
                            [&uuid],
                        )
                        .map_err(sql_err)?;
                    this.touch(spec.name, &uuid, &floor, false)?;
                    count += 1;
                }
            }
            Ok(count)
        })
    }

    /// Whether the journal holds versions made on other devices.
    pub fn has_rows_of_others(&self) -> P2pResult<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_entities WHERE hlc NOT LIKE '%-' || ?1)",
                [&self.device_id],
                |row| row.get(0),
            )
            .map_err(sql_err)
    }

    /// Before merging with a group: its main wallet takes the place of this
    /// ledger's, so what this ledger keeps in its own goes to an ordinary
    /// wallet "<name> (<device>)", starting balance and operations alike.
    /// `origin` names the group this ledger was in: all its devices give the
    /// wallet the same identity. Returns whether there was anything to keep.
    pub fn set_main_wallet_aside(&self, device: &str, origin: Option<&str>) -> P2pResult<bool> {
        let Some((main, name, balance)) = self
            .conn
            .query_row(
                "SELECT id, name, initial_balance <> 0 OR COALESCE(initial_balance_minor, 0) <> 0
                 FROM wallets WHERE system = 1 ORDER BY id LIMIT 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(sql_err)?
        else {
            return Ok(false);
        };
        let references: Vec<(&str, &str)> = TABLES
            .iter()
            .flat_map(|spec| spec.fks.iter().map(move |fk| (spec.name, *fk)))
            .filter(|(_, (_, parent))| *parent == "wallets")
            .map(|(table, (column, _))| (table, column))
            .chain(
                TABLES
                    .iter()
                    .flat_map(|spec| spec.children)
                    .flat_map(|child| child.fks.iter().map(move |fk| (child.table, *fk)))
                    .filter(|(_, (_, parent))| *parent == "wallets")
                    .map(|(table, (column, _))| (table, column)),
            )
            .collect();
        let mut used = balance;
        for (table, column) in &references {
            used = used
                || self
                    .conn
                    .query_row(
                        &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE {column} = ?1)"),
                        [main],
                        |row| row.get(0),
                    )
                    .map_err(sql_err)?;
        }
        if !used {
            return Ok(false);
        }
        let origin = origin.map_or_else(
            || crypto::b64e(&crypto::random_bytes::<16>()),
            str::to_owned,
        );
        let uuid = Uuid::new_v5(
            &schema::NAMESPACE,
            format!("own-main-wallet\u{1f}{origin}").as_bytes(),
        )
        .to_string();
        let copied = self.columns["wallets"]
            .iter()
            .filter(|column| !["id", "name", "system"].contains(&column.as_str()))
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        // Unlike in `in_tx`, the triggers log every step: these are edits of
        // this device like any other.
        self.in_captured_tx(|this| {
            let known = this
                .conn
                .query_row("SELECT id FROM wallets WHERE uuid = ?1", [&uuid], |row| {
                    row.get::<_, i64>(0)
                })
                .optional()
                .map_err(sql_err)?;
            let own = if let Some(id) = known {
                id
            } else {
                this.conn
                    .execute(
                        &format!(
                            "INSERT INTO wallets (uuid, name, system, {copied})
                             SELECT ?1, ?2, 0, {copied} FROM wallets WHERE id = ?3"
                        ),
                        (&uuid, format!("{name} ({device})"), main),
                    )
                    .map_err(sql_err)?;
                this.conn
                    .query_row("SELECT id FROM wallets WHERE uuid = ?1", [&uuid], |row| {
                        row.get(0)
                    })
                    .map_err(sql_err)?
            };
            for (table, column) in &references {
                this.conn
                    .execute(
                        &format!("UPDATE OR IGNORE {table} SET {column} = ?1 WHERE {column} = ?2"),
                        (own, main),
                    )
                    .map_err(sql_err)?;
            }
            this.conn
                .execute(
                    "UPDATE wallets SET initial_balance = 0, initial_balance_minor = 0 WHERE id = ?1",
                    [main],
                )
                .map_err(sql_err)?;
            this.rename_moved_rows(own)
        })?;
        advance_ledger_revision(&self.db_path);
        Ok(true)
    }

    /// Rows whose identity follows from their wallet get the one of the new
    /// wallet: with the old one they would replace the group's own.
    fn rename_moved_rows(&self, wallet: i64) -> P2pResult<()> {
        self.set_capture(false)?;
        for spec in TABLES
            .iter()
            .filter(|spec| spec.natural_key.contains(&"wallet_id"))
        {
            let filter = format!(" WHERE wallet_id = {wallet}");
            for (old, fields) in self.rows_with_fields(spec, Some(&filter))? {
                let Some(mut uuid) =
                    schema::natural_uuid(spec, &fields).filter(|uuid| *uuid != old)
                else {
                    continue;
                };
                let taken: bool = self
                    .conn
                    .query_row(
                        &format!(
                            "SELECT EXISTS(SELECT 1 FROM {name} WHERE uuid = ?1
                             UNION SELECT 1 FROM sync_entities WHERE uuid = ?1)",
                            name = spec.name
                        ),
                        [&uuid],
                        |row| row.get(0),
                    )
                    .map_err(sql_err)?;
                if taken {
                    let twin = format!("{uuid}\u{1f}{old}");
                    uuid = Uuid::new_v5(&schema::NAMESPACE, twin.as_bytes()).to_string();
                }
                for sql in [
                    format!("UPDATE {} SET uuid = ?1 WHERE uuid = ?2", spec.name),
                    "UPDATE sync_outbox SET uuid = ?1 WHERE uuid = ?2".to_owned(),
                    // Forgotten without a tombstone: nothing was deleted.
                    "DELETE FROM sync_entities WHERE uuid = ?2 AND ?1 <> ?2".to_owned(),
                ] {
                    self.conn.execute(&sql, (&uuid, &old)).map_err(sql_err)?;
                }
            }
        }
        self.set_capture(true)
    }

    fn set_capture(&self, on: bool) -> P2pResult<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('capture_changes', ?1)",
                [if on { "1" } else { "0" }],
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    pub(super) fn in_captured_tx(&self, f: impl FnOnce(&Self) -> P2pResult<()>) -> P2pResult<()> {
        self.conn
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(sql_err)?;
        let done = f(self).and_then(|()| self.conn.execute_batch("COMMIT").map_err(sql_err));
        if done.is_err() {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
        done
    }

    /// Removes every synced row this device entered (the system wallet stays,
    /// it is shared by natural key) and forgets the journal, before joining a
    /// group whose data is to replace this ledger's. Change capture is off,
    /// so nothing of it reaches other devices as deletions.
    pub fn clear_for_replace(&self) -> P2pResult<()> {
        self.in_tx(|this| {
            for spec in TABLES.iter().rev() {
                for child in spec.children {
                    this.conn
                        .execute(&format!("DELETE FROM {}", child.table), [])
                        .map_err(sql_err)?;
                }
                let filter = if spec.name == "wallets" {
                    " WHERE system = 0"
                } else {
                    ""
                };
                this.conn
                    .execute(&format!("DELETE FROM {}{filter}", spec.name), [])
                    .map_err(sql_err)?;
            }
            this.conn
                .execute_batch(
                    "DELETE FROM sync_entities;
                     DELETE FROM sync_outbox;
                     DELETE FROM sync_pending;
                     DELETE FROM sync_aliases;
                     DELETE FROM sync_conflicts;",
                )
                .map_err(sql_err)
        })?;
        advance_ledger_revision(&self.db_path);
        Ok(())
    }

    /// `(uuid, payload fields)` of every row, or of the rows `filter` keeps.
    fn rows_with_fields(
        &self,
        spec: &TableSpec,
        filter: Option<&str>,
    ) -> P2pResult<Vec<(String, Row)>> {
        let rows = self.select_rows(spec, filter.unwrap_or_default(), &[])?;
        rows.into_iter()
            .map(|row| {
                let uuid = row
                    .get("uuid")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                Ok((uuid, self.fields(spec, &row)?))
            })
            .collect()
    }

    /// A `WHERE` clause that keeps the rows of `spec` outside the journal,
    /// or `None` when there are none.
    ///
    /// Runs on every ingest, and a scan of every row costs tens of
    /// milliseconds on a large ledger. So the counts decide: when the table
    /// has exactly as many rows as live journal entries plus new rows in
    /// the outbox, only those outbox rows are looked at. Rows that bypassed
    /// capture (sync just turned on, a ledger replaced) leave the counts
    /// apart, and then every row is checked.
    fn unknown_rows_filter(&self, spec: &TableSpec) -> P2pResult<Option<String>> {
        let name = spec.name;
        let outside =
            format!("NOT EXISTS (SELECT 1 FROM sync_entities e WHERE e.uuid = {name}.uuid)");
        let in_outbox = format!(
            "{name}.uuid IN (SELECT o.uuid FROM sync_outbox o \
             WHERE o.table_name = '{name}' AND o.synced_at IS NULL)"
        );
        let (rows, live, new): (i64, i64, i64) = self
            .conn
            .one(
                &format!(
                    "SELECT (SELECT COUNT(*) FROM {name}), \
                     (SELECT COUNT(*) FROM sync_entities WHERE table_name = '{name}' AND deleted = 0), \
                     (SELECT COUNT(DISTINCT o.uuid) FROM sync_outbox o \
                      WHERE o.synced_at IS NULL AND +o.table_name = '{name}' \
                      AND EXISTS (SELECT 1 FROM {name} WHERE {name}.uuid = o.uuid) \
                      AND NOT EXISTS (SELECT 1 FROM sync_entities e WHERE e.uuid = o.uuid))"
                ),
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(sql_err)?;
        Ok(if rows != live + new {
            Some(format!(" WHERE {outside}"))
        } else if new > 0 {
            Some(format!(" WHERE {in_outbox} AND {outside}"))
        } else {
            None
        })
    }

    /// Whether [`SyncEngine::ingest`] has nothing to write down.
    fn journal_is_complete(&self) -> P2pResult<bool> {
        let exists = |sql: &str| {
            self.conn
                .one(&format!("SELECT EXISTS({sql})"), [], |row| {
                    row.get::<_, bool>(0)
                })
                .map_err(sql_err)
        };
        if exists("SELECT 1 FROM sync_outbox WHERE synced_at IS NULL")? {
            return Ok(false);
        }
        for spec in TABLES {
            if let Some(filter) = self.unknown_rows_filter(spec)?
                && exists(&format!("SELECT 1 FROM {}{filter}", spec.name))?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Give rows with a natural key their deterministic uuid before peers see them.
    fn canonicalize_new_rows(&self) -> P2pResult<()> {
        for spec in TABLES.iter().filter(|spec| !spec.natural_key.is_empty()) {
            let Some(filter) = self.unknown_rows_filter(spec)? else {
                continue;
            };
            for (old, fields) in self.rows_with_fields(spec, Some(&filter))? {
                let Some(canonical) = schema::natural_uuid(spec, &fields) else {
                    continue;
                };
                if canonical == old {
                    continue;
                }
                let taken = self
                    .conn
                    .one(
                        &format!(
                            "SELECT 1 FROM {name} WHERE uuid = ?1
                             UNION SELECT 1 FROM sync_entities WHERE uuid = ?1",
                            name = spec.name
                        ),
                        [&canonical],
                        |_| Ok(()),
                    )
                    .optional()
                    .map_err(sql_err)?
                    .is_some();
                // A local twin already holds it: identical-looking rows stay distinct.
                if taken {
                    continue;
                }
                self.conn
                    .run(
                        &format!("UPDATE {} SET uuid = ?1 WHERE uuid = ?2", spec.name),
                        (&canonical, &old),
                    )
                    .map_err(sql_err)?;
                self.conn
                    .run(
                        "UPDATE sync_outbox SET uuid = ?1 WHERE uuid = ?2",
                        (&canonical, &old),
                    )
                    .map_err(sql_err)?;
            }
        }
        Ok(())
    }

    /// Rows that existed before sync was enabled enter the journal once.
    /// Runs after the outbox, so a row with a local edit is already in.
    fn enroll_unknown_rows(&self) -> P2pResult<usize> {
        let mut count = 0;
        for spec in TABLES {
            let Some(filter) = self.unknown_rows_filter(spec)? else {
                continue;
            };
            let rows: Vec<(String, String)> = {
                let mut stmt = self
                    .conn
                    .prepare_cached(&format!(
                        "SELECT uuid, updated_at FROM {}{filter}",
                        spec.name
                    ))
                    .map_err(sql_err)?;
                stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                    .map_err(sql_err)?
                    .collect::<Result<_, _>>()
                    .map_err(sql_err)?
            };
            for (uuid, stamp) in rows {
                self.touch(spec.name, &uuid, &stamp, false)?;
                count += 1;
            }
        }
        Ok(count)
    }

    // --- reading rows ------------------------------------------------------------

    fn select_rows(&self, spec: &TableSpec, filter: &str, params: &[&str]) -> P2pResult<Vec<Row>> {
        let mut columns: Vec<String> = self.columns[spec.name].clone();
        for extra in [spec.key, "uuid", "updated_at", "updated_by"] {
            if !columns.iter().any(|column| column == extra) {
                columns.push(extra.to_owned());
            }
        }
        let mut stmt = self
            .conn
            .prepare_cached(&format!(
                "SELECT {} FROM {}{filter}",
                columns.join(", "),
                spec.name
            ))
            .map_err(sql_err)?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |row| {
                let mut object = Map::new();
                for (index, column) in columns.iter().enumerate() {
                    object.insert(column.clone(), to_json(row.get_ref(index)?));
                }
                Ok(object)
            })
            .map_err(sql_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sql_err)
    }

    pub(super) fn row_by_uuid(&self, spec: &TableSpec, uuid: &str) -> P2pResult<Option<Row>> {
        Ok(self
            .select_rows(spec, " WHERE uuid = ?1", &[uuid])?
            .into_iter()
            .next())
    }

    pub(super) fn uuid_of(&self, table: &str, local_id: &Value) -> P2pResult<Value> {
        if local_id.is_null() {
            return Ok(Value::Null);
        }
        let uuid: Option<String> = self
            .conn
            .one(
                &format!("SELECT uuid FROM {table} WHERE id = ?1"),
                [to_sql(local_id)],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        Ok(uuid.map(Value::String).unwrap_or(Value::Null))
    }

    /// Content of a row as it travels: local ids become uuids.
    pub(super) fn fields(&self, spec: &TableSpec, row: &Row) -> P2pResult<Row> {
        let mut fields: Row = self.columns[spec.name]
            .iter()
            .map(|column| {
                (
                    column.clone(),
                    row.get(column).cloned().unwrap_or(Value::Null),
                )
            })
            .collect();
        for (column, target) in spec.fks {
            let local = fields.get(*column).cloned().unwrap_or(Value::Null);
            fields.insert((*column).to_owned(), self.uuid_of(target, &local)?);
        }
        if spec.name == "records" {
            self.encode_transfer_marker(&mut fields)?;
        }
        Ok(fields)
    }

    /// Commission records point at their transfer through `note = "[transfer:<id>]"`;
    /// local ids differ between devices, so the marker travels with the uuid.
    fn encode_transfer_marker(&self, fields: &mut Row) -> P2pResult<()> {
        let Some(note) = fields.get("note").and_then(Value::as_str) else {
            return Ok(());
        };
        let Some(id) = note
            .strip_prefix(TRANSFER_MARKER)
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|id| id.parse::<i64>().ok())
        else {
            return Ok(());
        };
        if let Value::String(uuid) = self.uuid_of("transfers", &Value::from(id))? {
            fields.insert(
                "note".to_owned(),
                Value::String(format!("{TRANSFER_UUID_MARKER}{uuid}]")),
            );
        }
        Ok(())
    }

    pub(super) fn encode(&self, spec: &TableSpec, row: &Row) -> P2pResult<Value> {
        let mut version = 1;
        let mut children = Map::new();
        for child in spec.children {
            let columns = &self.child_columns[child.table];
            let mut stmt = self
                .conn
                .prepare_cached(&format!(
                    "SELECT {} FROM {} WHERE {} = ?1",
                    columns.join(", "),
                    child.table,
                    child.parent_column
                ))
                .map_err(sql_err)?;
            let key = row.get(child.parent_key).cloned().unwrap_or(Value::Null);
            let rows = stmt
                .query_map([to_sql(&key)], |child_row| {
                    let mut object = Map::new();
                    for (index, column) in columns.iter().enumerate() {
                        object.insert(column.clone(), to_json(child_row.get_ref(index)?));
                    }
                    Ok(object)
                })
                .map_err(sql_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sql_err)?;
            let mut items = Vec::with_capacity(rows.len());
            for mut item in rows {
                for (column, target) in child.fks {
                    let local = item.get(*column).cloned().unwrap_or(Value::Null);
                    item.insert((*column).to_owned(), self.uuid_of(target, &local)?);
                }
                items.push(Value::Object(item));
            }
            items.sort_by_key(|item| item.to_string());
            if !items.is_empty() {
                version = version.max(child.since);
            }
            children.insert(child.table.to_owned(), Value::Array(items));
        }
        Ok(json!({
            "v": version,
            "by": row.get("updated_by").cloned().unwrap_or(Value::Null),
            "fields": Value::Object(self.fields(spec, row)?),
            "children": Value::Object(children),
        }))
    }

    // --- serving ---------------------------------------------------------------
}
