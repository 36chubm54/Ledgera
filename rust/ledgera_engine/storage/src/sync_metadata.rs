//! Sync metadata (migration 003): global identity, hybrid logical clock and a
//! change log for peer-to-peer sync.
//!
//! Every synced table gets, next to its local `INTEGER` id:
//!
//! * `uuid`            global identity (UUIDv7), stable across devices and
//!   across local id renumbering;
//! * `created_at_utc`  ISO-8601 UTC time the row was first stored;
//! * `updated_at`      hybrid logical clock (HLC) of the last content change,
//!   `<ms:13 digits>-<counter:4 hex>-<device_id>`, so that plain string
//!   comparison orders changes;
//! * `updated_by`      device id that made the last content change;
//! * `deleted_at`      reserved for soft delete. Ledgera still deletes rows
//!   physically; every delete leaves a tombstone in `sync_outbox`
//!   (`op = 'delete'`), the "deletion journal" keyed by uuid.
//!
//! Changes are captured by SQLite triggers into `sync_outbox`, so every write
//! path (Rust storage, the frozen Python app, import tools) is covered without
//! touching it. Columns derived from other rows ([`DERIVED_COLUMNS`]) do not
//! count as content changes.
//!
//! The metadata is opt-in: [`ensure_sync_metadata`] runs when sync is switched
//! on for a database, not on every open, so ledgers that never sync keep the
//! exact v2.6 schema (and the frozen Tkinter app sees no difference).
//! Technical rewrites such as local id renumbering run with capture paused
//! ([`pause_capture_in_tx`]), so they never look like edits to peers.

use rusqlite::{Connection, OptionalExtension, Transaction};

use crate::{StorageResult, ledger_identity};

fn sqlite_err(error: rusqlite::Error) -> String {
    error.to_string()
}

pub const SYNC_SCHEMA_ID: &str = "003";

/// Tables that carry their own sync identity.
pub const SYNCED_TABLES: &[&str] = &[
    "wallets",
    "transfers",
    "records",
    "tags",
    "debts",
    "debt_payments",
    "assets",
    "asset_snapshots",
    "goals",
    "mandatory_expenses",
    "mandatory_decisions",
    "budgets",
    "distribution_items",
    "distribution_subitems",
    "distribution_snapshots",
];

/// Child tables without identity of their own: a change is logged as an update
/// of the parent. `(child, child fk column, parent, parent key)`.
pub const CHILD_TABLES: &[(&str, &str, &str, &str)] = &[
    ("record_tags", "record_id", "records", "id"),
    ("goal_sources", "goal_id", "goals", "id"),
    (
        "distribution_snapshot_values",
        "snapshot_month",
        "distribution_snapshots",
        "month",
    ),
];

/// Columns recomputed from other rows; changing them alone is not a sync change.
pub const DERIVED_COLUMNS: &[(&str, &[&str])] = &[
    ("debts", &["remaining_amount_minor", "status", "closed_at"]),
    ("tags", &["usage_count", "last_used_at"]),
];

pub const SYNC_COLUMNS: &[&str] = &[
    "uuid",
    "created_at_utc",
    "updated_at",
    "updated_by",
    "deleted_at",
];

pub fn derived_columns(table: &str) -> &'static [&'static str] {
    DERIVED_COLUMNS
        .iter()
        .find(|(name, _)| *name == table)
        .map(|(_, columns)| *columns)
        .unwrap_or(&[])
}

pub fn is_sync_column(column: &str) -> bool {
    SYNC_COLUMNS.contains(&column)
}

pub const NOW_ISO_SQL: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
const NOW_MS_SQL: &str = "CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)";
const CAPTURE_ON_SQL: &str =
    "COALESCE((SELECT value FROM sync_state WHERE key = 'capture_changes'), '1') = '1'";
const DEVICE_ID_SQL: &str = "(SELECT value FROM sync_state WHERE key = 'device_id')";

fn uuid7_sql() -> String {
    format!(
        "lower(substr(printf('%012x', {ms}), 1, 8) || '-' || \
         substr(printf('%012x', {ms}), 9, 4) || '-7' || \
         substr(hex(randomblob(2)), 2) || '-' || \
         substr('89ab', 1 + (abs(random()) % 4), 1) || substr(hex(randomblob(2)), 2) || '-' || \
         hex(randomblob(6)))",
        ms = NOW_MS_SQL
    )
}

/// SQL expression with the current local HLC (does not advance it).
pub fn current_hlc_sql() -> String {
    format!(
        "(SELECT printf('%013d-%04x-%s', \
         (SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'hlc_ms'), \
         (SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'hlc_counter'), \
         {DEVICE_ID_SQL}))"
    )
}

/// Statements that advance the local HLC (usable inside a trigger body).
fn hlc_tick_sql() -> String {
    let hlc_ms = "(SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'hlc_ms')";
    format!(
        "
        UPDATE sync_state
        SET value = CASE WHEN {NOW_MS_SQL} > {hlc_ms} THEN 0 ELSE CAST(value AS INTEGER) + 1 END
        WHERE key = 'hlc_counter';
        UPDATE sync_state
        SET value = MAX({NOW_MS_SQL}, CAST(value AS INTEGER))
        WHERE key = 'hlc_ms';
        UPDATE sync_state
        SET value = CAST(value AS INTEGER) + 1
        WHERE key = 'hlc_ms'
          AND (SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'hlc_counter') > 65535;
        UPDATE sync_state
        SET value = 0
        WHERE key = 'hlc_counter' AND CAST(value AS INTEGER) > 65535;
        "
    )
}

const SYNC_TABLES_DDL: &str = "
CREATE TABLE IF NOT EXISTS sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_outbox (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    table_name TEXT NOT NULL,
    uuid TEXT NOT NULL,
    op TEXT NOT NULL CHECK(op IN ('insert', 'update', 'delete')),
    hlc TEXT NOT NULL,
    synced_at TEXT DEFAULT NULL
);

CREATE INDEX IF NOT EXISTS idx_sync_outbox_pending ON sync_outbox(synced_at, seq);
CREATE INDEX IF NOT EXISTS idx_sync_outbox_entity ON sync_outbox(table_name, uuid);
";

fn table_exists(conn: &Connection, table: &str) -> StorageResult<bool> {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |_| Ok(()),
    )
    .optional()
    .map_err(sqlite_err)
    .map(|value| value.is_some())
}

pub fn column_names(conn: &Connection, table: &str) -> StorageResult<Vec<String>> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

/// True once [`ensure_sync_metadata`] has run on this database.
pub fn sync_metadata_enabled(conn: &Connection) -> StorageResult<bool> {
    table_exists(conn, "sync_state")
}

fn new_device_id() -> String {
    // UUIDv4 from SQLite's CSPRNG keeps this crate free of extra dependencies.
    "lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || \
     substr(hex(randomblob(2)), 2) || '-' || \
     substr('89ab', 1 + (abs(random()) % 4), 1) || substr(hex(randomblob(2)), 2) || '-' || \
     hex(randomblob(6)))"
        .to_owned()
}

/// A random UUID, from the same source as the device ids.
pub(crate) fn new_random_id(conn: &Connection) -> StorageResult<String> {
    conn.query_row(&format!("SELECT {}", new_device_id()), [], |row| row.get(0))
        .map_err(sqlite_err)
}

fn ensure_sync_state(conn: &Connection) -> StorageResult<()> {
    conn.execute_batch(SYNC_TABLES_DDL).map_err(sqlite_err)?;
    // The device this ledger shares with the other ledgers of the installation.
    for (from, to) in [
        (ledger_identity::DEVICE_KEY, "device_id"),
        (ledger_identity::INSTALL_KEY, "install_id"),
    ] {
        if let Some(value) = ledger_identity::read(conn, from)? {
            conn.execute(
                "INSERT OR IGNORE INTO sync_state (key, value) VALUES (?1, ?2)",
                [to, &value],
            )
            .map_err(sqlite_err)?;
        }
    }
    conn.execute(
        &format!(
            "INSERT OR IGNORE INTO sync_state (key, value) VALUES ('device_id', {})",
            new_device_id()
        ),
        [],
    )
    .map_err(sqlite_err)?;
    conn.execute_batch(
        "INSERT OR IGNORE INTO sync_state (key, value) VALUES ('hlc_ms', '0');
         INSERT OR IGNORE INTO sync_state (key, value) VALUES ('hlc_counter', '0');
         INSERT OR REPLACE INTO sync_state (key, value) VALUES ('capture_changes', '1');",
    )
    .map_err(sqlite_err)
}

fn ensure_sync_columns(conn: &Connection, table: &str) -> StorageResult<()> {
    let existing = column_names(conn, table)?;
    for column in SYNC_COLUMNS {
        if !existing.iter().any(|name| name == column) {
            // SQLite cannot add a column with a non-constant default: values
            // are backfilled below and kept filled by the insert trigger.
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN {column} TEXT DEFAULT NULL"),
                [],
            )
            .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

fn backfill(conn: &Connection, table: &str) -> StorageResult<()> {
    let missing = conn
        .query_row(
            &format!("SELECT 1 FROM {table} WHERE uuid IS NULL OR updated_at IS NULL LIMIT 1"),
            [],
            |_| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if missing {
        conn.execute_batch(&hlc_tick_sql()).map_err(sqlite_err)?;
        conn.execute(
            &format!(
                "UPDATE {table} SET uuid = {} WHERE uuid IS NULL",
                uuid7_sql()
            ),
            [],
        )
        .map_err(sqlite_err)?;
        conn.execute(
            &format!(
                "UPDATE {table} SET created_at_utc = {NOW_ISO_SQL} WHERE created_at_utc IS NULL"
            ),
            [],
        )
        .map_err(sqlite_err)?;
        conn.execute(
            &format!(
                "UPDATE {table} SET updated_at = {}, \
                 updated_by = COALESCE(updated_by, {DEVICE_ID_SQL}) WHERE updated_at IS NULL",
                current_hlc_sql()
            ),
            [],
        )
        .map_err(sqlite_err)?;
    }
    conn.execute(
        &format!("CREATE UNIQUE INDEX IF NOT EXISTS idx_{table}_uuid ON {table}(uuid)"),
        [],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

fn log_sql(table: &str, op: &str, uuid_expr: &str, condition: &str) -> String {
    format!(
        "INSERT INTO sync_outbox (table_name, uuid, op, hlc) \
         SELECT '{table}', {uuid_expr}, '{op}', {} \
         WHERE {condition} AND {CAPTURE_ON_SQL};",
        current_hlc_sql()
    )
}

fn create_entity_triggers(conn: &Connection, table: &str) -> StorageResult<()> {
    let derived = derived_columns(table);
    let content: Vec<String> = column_names(conn, table)?
        .into_iter()
        .filter(|column| {
            column != "id" && !is_sync_column(column) && !derived.contains(&column.as_str())
        })
        .collect();
    let changed = if content.is_empty() {
        "0".to_owned()
    } else {
        content
            .iter()
            .map(|column| format!("OLD.{column} IS NOT NEW.{column}"))
            .collect::<Vec<_>>()
            .join(" OR ")
    };
    let tick = hlc_tick_sql();
    let hlc = current_hlc_sql();
    let uuid7 = uuid7_sql();
    let row_uuid = format!("(SELECT uuid FROM {table} WHERE rowid = NEW.rowid)");
    let insert_log = log_sql(table, "insert", &row_uuid, "1");
    let update_log = log_sql(table, "update", "NEW.uuid", "NEW.uuid IS NOT NULL");
    let delete_log = log_sql(table, "delete", "OLD.uuid", "1");
    conn.execute_batch(&format!(
        "
        DROP TRIGGER IF EXISTS trg_{table}_sync_insert;
        DROP TRIGGER IF EXISTS trg_{table}_sync_update;
        DROP TRIGGER IF EXISTS trg_{table}_sync_delete;

        CREATE TRIGGER trg_{table}_sync_insert AFTER INSERT ON {table}
        BEGIN
            {tick}
            UPDATE {table}
            SET uuid = COALESCE(NEW.uuid, {uuid7}),
                created_at_utc = COALESCE(NEW.created_at_utc, {NOW_ISO_SQL}),
                updated_at = COALESCE(NEW.updated_at, {hlc}),
                updated_by = COALESCE(NEW.updated_by, {DEVICE_ID_SQL})
            WHERE rowid = NEW.rowid
              AND (NEW.uuid IS NULL OR NEW.created_at_utc IS NULL
                   OR NEW.updated_at IS NULL OR NEW.updated_by IS NULL);
            {insert_log}
        END;

        CREATE TRIGGER trg_{table}_sync_update AFTER UPDATE ON {table}
        WHEN ({changed}) AND {CAPTURE_ON_SQL}
        BEGIN
            {tick}
            UPDATE {table}
            SET updated_at = {hlc}, updated_by = {DEVICE_ID_SQL}
            WHERE rowid = NEW.rowid AND NEW.updated_at IS OLD.updated_at;
            {update_log}
        END;

        CREATE TRIGGER trg_{table}_sync_delete AFTER DELETE ON {table}
        WHEN OLD.uuid IS NOT NULL AND {CAPTURE_ON_SQL}
        BEGIN
            {tick}
            {delete_log}
        END;
        "
    ))
    .map_err(sqlite_err)
}

fn create_child_triggers(
    conn: &Connection,
    child: &str,
    fk_column: &str,
    parent: &str,
    parent_key: &str,
) -> StorageResult<()> {
    let tick = hlc_tick_sql();
    let hlc = current_hlc_sql();
    let body = |reference: &str| {
        let filter = format!("{parent_key} = {reference}.{fk_column}");
        let log = log_sql(
            parent,
            "update",
            &format!("(SELECT uuid FROM {parent} WHERE {filter})"),
            &format!("EXISTS (SELECT 1 FROM {parent} WHERE {filter} AND uuid IS NOT NULL)"),
        );
        format!(
            "{tick}
            UPDATE {parent} SET updated_at = {hlc}, updated_by = {DEVICE_ID_SQL} WHERE {filter};
            {log}"
        )
    };
    let when = |reference: &str| {
        format!(
            "EXISTS (SELECT 1 FROM {parent} WHERE {parent_key} = {reference}.{fk_column}) AND {CAPTURE_ON_SQL}"
        )
    };
    conn.execute_batch(&format!(
        "
        DROP TRIGGER IF EXISTS trg_{child}_sync_insert;
        DROP TRIGGER IF EXISTS trg_{child}_sync_delete;

        CREATE TRIGGER trg_{child}_sync_insert AFTER INSERT ON {child}
        WHEN {when_new}
        BEGIN
            {body_new}
        END;

        CREATE TRIGGER trg_{child}_sync_delete AFTER DELETE ON {child}
        WHEN {when_old}
        BEGIN
            {body_old}
        END;
        ",
        when_new = when("NEW"),
        body_new = body("NEW"),
        when_old = when("OLD"),
        body_old = body("OLD"),
    ))
    .map_err(sqlite_err)
}

/// Apply (or re-apply) migration 003. Idempotent: re-creates the triggers so
/// they stay correct when later migrations add columns.
pub fn ensure_sync_metadata(conn: &mut Connection) -> StorageResult<()> {
    let tx = conn.transaction().map_err(sqlite_err)?;
    ensure_sync_state(&tx)?;
    for table in SYNCED_TABLES {
        if !table_exists(&tx, table)? {
            continue;
        }
        ensure_sync_columns(&tx, table)?;
        backfill(&tx, table)?;
        create_entity_triggers(&tx, table)?;
    }
    for (child, fk_column, parent, parent_key) in CHILD_TABLES {
        if table_exists(&tx, child)? && table_exists(&tx, parent)? {
            create_child_triggers(&tx, child, fk_column, parent, parent_key)?;
        }
    }
    if table_exists(&tx, "schema_meta")? {
        tx.execute(
            "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('sync_schema', ?1)",
            [SYNC_SCHEMA_ID],
        )
        .map_err(sqlite_err)?;
    }
    tx.commit().map_err(sqlite_err)
}

/// Gives this database a new random device id (a copy of the file taken to
/// another computer must not sync under the original's id). Triggers read the
/// id from `sync_state`, so later edits carry the new one.
pub fn assign_new_device_id(conn: &Connection) -> StorageResult<String> {
    conn.execute(
        &format!(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('device_id', {})",
            new_device_id()
        ),
        [],
    )
    .map_err(sqlite_err)?;
    conn.query_row(
        "SELECT value FROM sync_state WHERE key = 'device_id'",
        [],
        |row| row.get::<_, String>(0),
    )
    .map_err(sqlite_err)
}

/// Device id of this database, if sync metadata is enabled.
pub fn local_device_id(conn: &Connection) -> StorageResult<Option<String>> {
    if !sync_metadata_enabled(conn)? {
        return Ok(None);
    }
    conn.query_row(
        "SELECT value FROM sync_state WHERE key = 'device_id'",
        [],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(sqlite_err)
}

/// How many other devices this ledger syncs with, at least (0 when sync was
/// never enabled). A full restore replaces the data on all of them. Devices
/// met only through the cloud are not in `sync_peers`: a group that uses the
/// cloud counts as one device more than none.
pub fn paired_device_count(db_path: &str) -> StorageResult<i64> {
    let conn = crate::open_sqlite_connection(db_path)?;
    if !table_exists(&conn, "sync_peers")? {
        return Ok(0);
    }
    let paired: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_peers", [], |row| row.get(0))
        .map_err(sqlite_err)?;
    // The key of the group, and the one the relay heard this device use: both
    // go when the device leaves the group (`group::leave_stored`).
    let through_cloud: bool = conn
        .query_row(
            "SELECT COUNT(*) = 2 FROM sync_state
             WHERE key IN ('group_current_key', 'relay_key_fp') AND value <> ''",
            [],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    Ok(paired.max(i64::from(through_cloud)))
}

/// Previous capture flag, returned by [`pause_capture_in_tx`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapturePause {
    previous: Option<bool>,
}

/// Stop logging changes for the rest of this transaction (or until
/// [`resume_capture_in_tx`]). A no-op on databases without sync metadata.
pub fn pause_capture_in_tx(tx: &Transaction<'_>) -> StorageResult<CapturePause> {
    if !sync_metadata_enabled(tx)? {
        return Ok(CapturePause { previous: None });
    }
    let previous = tx
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'capture_changes'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_none_or(|value| value == "1");
    tx.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('capture_changes', '0')",
        [],
    )
    .map_err(sqlite_err)?;
    Ok(CapturePause {
        previous: Some(previous),
    })
}

pub fn resume_capture_in_tx(tx: &Transaction<'_>, pause: CapturePause) -> StorageResult<()> {
    if let Some(previous) = pause.previous {
        tx.execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('capture_changes', ?1)",
            [if previous { "1" } else { "0" }],
        )
        .map_err(sqlite_err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::initialize_database;

    fn temp_db(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!(
            "ledgera-sync-meta-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ledger.db").to_string_lossy().into_owned();
        initialize_database(&path).unwrap();
        path
    }

    fn outbox(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT table_name, op FROM sync_outbox ORDER BY seq")
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    #[test]
    fn untouched_database_has_no_sync_metadata() {
        let path = temp_db("untouched");
        let conn = Connection::open(&path).unwrap();
        assert!(!sync_metadata_enabled(&conn).unwrap());
        assert!(
            !column_names(&conn, "records")
                .unwrap()
                .contains(&"uuid".to_owned())
        );
    }

    #[test]
    fn migration_backfills_and_is_idempotent() {
        let path = temp_db("backfill");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute(
            "INSERT INTO wallets (name, currency, initial_balance) VALUES ('Cash', 'KZT', 0)",
            [],
        )
        .unwrap();
        ensure_sync_metadata(&mut conn).unwrap();
        ensure_sync_metadata(&mut conn).unwrap();
        let (uuid, updated_at, by): (String, String, String) = conn
            .query_row(
                "SELECT uuid, updated_at, updated_by FROM wallets WHERE name = 'Cash'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        let device = local_device_id(&conn).unwrap().unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(&uuid[14..15], "7");
        assert!(updated_at.ends_with(&device));
        assert_eq!(by, device);
        // Backfill is not a change: pre-existing rows enter the journal later.
        assert!(outbox(&conn).is_empty());
    }

    #[test]
    fn triggers_log_inserts_updates_and_deletes() {
        let path = temp_db("triggers");
        let mut conn = Connection::open(&path).unwrap();
        ensure_sync_metadata(&mut conn).unwrap();
        conn.execute(
            "INSERT INTO wallets (name, currency, initial_balance) VALUES ('Card', 'KZT', 0)",
            [],
        )
        .unwrap();
        let first: String = conn
            .query_row(
                "SELECT updated_at FROM wallets WHERE name = 'Card'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        conn.execute("UPDATE wallets SET name = 'Card 2' WHERE name = 'Card'", [])
            .unwrap();
        let second: String = conn
            .query_row(
                "SELECT updated_at FROM wallets WHERE name = 'Card 2'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(second > first, "{second} must be newer than {first}");
        conn.execute("DELETE FROM wallets WHERE name = 'Card 2'", [])
            .unwrap();
        assert_eq!(
            outbox(&conn),
            vec![
                ("wallets".to_owned(), "insert".to_owned()),
                ("wallets".to_owned(), "update".to_owned()),
                ("wallets".to_owned(), "delete".to_owned()),
            ]
        );
    }

    #[test]
    fn derived_columns_and_paused_capture_are_not_changes() {
        let path = temp_db("derived");
        let mut conn = Connection::open(&path).unwrap();
        ensure_sync_metadata(&mut conn).unwrap();
        conn.execute("INSERT INTO tags (name) VALUES ('food')", [])
            .unwrap();
        conn.execute("UPDATE tags SET usage_count = 5", []).unwrap();
        assert_eq!(outbox(&conn).len(), 1);

        let tx = conn.transaction().unwrap();
        let pause = pause_capture_in_tx(&tx).unwrap();
        tx.execute("UPDATE tags SET color = '#ffffff'", []).unwrap();
        resume_capture_in_tx(&tx, pause).unwrap();
        tx.commit().unwrap();
        assert_eq!(outbox(&conn).len(), 1);
        conn.execute("UPDATE tags SET color = '#000000'", [])
            .unwrap();
        assert_eq!(outbox(&conn).len(), 2);
    }

    #[test]
    fn child_rows_bump_the_parent() {
        let path = temp_db("children");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute(
            "INSERT INTO wallets (name, currency, initial_balance) VALUES ('Cash', 'KZT', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (type, date, wallet_id, amount_original, currency, rate_at_operation, amount_base, category)
             VALUES ('expense', '2026-12-01', 1, 10, 'KZT', 1, 10, 'Food')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO tags (name) VALUES ('food')", [])
            .unwrap();
        ensure_sync_metadata(&mut conn).unwrap();
        conn.execute(
            "INSERT INTO record_tags (record_id, tag_id) VALUES (1, 1)",
            [],
        )
        .unwrap();
        assert_eq!(
            outbox(&conn),
            vec![("records".to_owned(), "update".to_owned())]
        );
    }
}
