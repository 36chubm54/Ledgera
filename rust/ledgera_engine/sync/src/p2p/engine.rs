//! Local side of the sync protocol: change journal, serving and applying changes.
//!
//! Every device keeps `sync_entities`: one row per entity it knows, with the
//! HLC of the version it holds, a tombstone flag and `lseq`, a local sequence
//! number bumped whenever the entity changes on this device, by a local edit
//! or by a change received from a peer. `lseq` is the cursor peers pull by, so
//! a change that reached this device from a third device is passed on as well.
//!
//! Conflicts are resolved row by row: the version with the greater HLC wins,
//! deletions included (last writer wins). See `docs/sync-p2p.md` for the
//! exceptions.

use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{Connection, OptionalExtension, Params, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uuid::Uuid;

use ledgera_engine_core::convert_minor_units_by_rate_ratio;
use ledgera_engine_storage::sync_metadata::{
    assign_new_device_id, column_names, derived_columns, ensure_sync_metadata, is_sync_column,
    sync_metadata_enabled,
};
use ledgera_engine_storage::{
    advance_ledger_revision, ensure_goal_sources_schema, ensure_mandatory_confirm_schema,
};

use super::P2pResult;
use super::crypto;
use super::hlc;
use super::schema::{self, PAYLOAD_VERSION, TABLES, TableSpec, TargetDeleted};
use crate::{ErrorCode, SyncError};

const ENGINE_DDL: &str = "
CREATE TABLE IF NOT EXISTS sync_entities (
    uuid TEXT PRIMARY KEY,
    table_name TEXT NOT NULL,
    hlc TEXT NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    lseq INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_sync_entities_lseq ON sync_entities(lseq);
CREATE INDEX IF NOT EXISTS idx_sync_entities_table ON sync_entities(table_name, deleted);

CREATE TABLE IF NOT EXISTS sync_peers (
    device_id TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    cursor INTEGER NOT NULL DEFAULT 0,
    address TEXT NOT NULL DEFAULT '',
    last_sync_at TEXT DEFAULT NULL,
    cert TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS sync_pending (
    uuid TEXT PRIMARY KEY,
    change TEXT NOT NULL,
    reason TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_conflicts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    table_name TEXT NOT NULL,
    uuid TEXT NOT NULL,
    lost_hlc TEXT NOT NULL,
    won_hlc TEXT NOT NULL,
    lost_payload TEXT NOT NULL,
    recorded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS sync_aliases (
    alias TEXT PRIMARY KEY,
    uuid TEXT NOT NULL
);
";

const NOW_SQL: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
const TRANSFER_MARKER: &str = "[transfer:";
const TRANSFER_UUID_MARKER: &str = "[transfer-uuid:";
const CONFLICT_RETENTION: &str = "-30 days";

/// The listed replaced edits, for [`KeptEdit::from_row`].
const KEPT_EDITS: &str = "SELECT id, table_name, uuid, lost_hlc, lost_payload
     FROM sync_conflicts WHERE dismissed_at IS NULL";
/// Transfers that two devices changed without seeing each other, until the end
/// of the feed, see [`SyncEngine::settle_transfers`].
const TRANSFERS_TO_SETTLE: &str = "transfers_to_settle";
const TRANSFERS_HASHED: &str = "transfers_hashed";
const MERGES_SENT_AGAIN: &str = "merges_sent_again";
/// How `hlc::observe` begins its refusal.
const CLOCK_AHEAD: &str = "a peer's clock%";
/// Devices that exchange may differ by five minutes, and each was off by them.
const CLOCKS_DIFFER_MS: i64 = 10 * 60 * 1000;
/// An edit of a transfer stamps its entries one after the other.
const SAME_STEP_MS: i64 = 2000;

/// An edit of this device that a later one from a peer replaced.
struct KeptEdit {
    id: i64,
    table: String,
    uuid: String,
    hlc: String,
    payload: Value,
}

impl KeptEdit {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let payload: String = row.get(4)?;
        Ok(Self {
            id: row.get(0)?,
            table: row.get(1)?,
            uuid: row.get(2)?,
            hlc: row.get(3)?,
            payload: serde_json::from_str(&payload).unwrap_or(Value::Null),
        })
    }

    fn same_step(&self, other: &Self) -> bool {
        match (
            hlc::Timestamp::parse(&self.hlc),
            hlc::Timestamp::parse(&other.hlc),
        ) {
            (Ok(own), Ok(other)) => (own.millis - other.millis).abs() <= SAME_STEP_MS,
            _ => false,
        }
    }
}

fn restore_deleted() -> SyncError {
    ErrorCode::RestoreDeleted
        .because("the replaced edit refers to an entry deleted since: it cannot be restored")
}

/// The transfer a payload is a part of: itself, one of its two operations or
/// its commission.
fn transfer_named_by(table: &str, uuid: &str, payload: &Value) -> Option<String> {
    let fields = payload.get("fields");
    let text = |column: &str| fields?.get(column)?.as_str();
    match table {
        "transfers" => Some(uuid.to_owned()),
        "records" => text("transfer_id")
            .or_else(|| {
                text("note")?
                    .strip_prefix(TRANSFER_UUID_MARKER)?
                    .strip_suffix(']')
            })
            .map(str::to_owned),
        _ => None,
    }
}

/// Gives an operation of a transfer what the transfer says of it, as editing
/// the transfer does. Returns which of the two sides it is; `None`: the
/// commission.
fn follow_transfer(operation: &mut Value, transfer: &Value) -> P2pResult<Option<String>> {
    let broken = || SyncError::from("a replaced edit of a transfer cannot be read");
    let from = transfer
        .get("fields")
        .and_then(Value::as_object)
        .ok_or_else(broken)?;
    let to = operation
        .get_mut("fields")
        .and_then(Value::as_object_mut)
        .ok_or_else(broken)?;
    let side = if to.get("transfer_id").is_some_and(Value::is_string) {
        let side = to.get("type").and_then(Value::as_str);
        Some(side.ok_or_else(broken)?.to_owned())
    } else {
        None
    };
    let mut take = |column: &str, source: &str| {
        if let Some(value) = from.get(source) {
            to.insert(column.to_owned(), value.clone());
        }
    };
    take("date", "date");
    if side.as_deref() == Some("income") {
        take("wallet_id", "to_wallet_id");
    } else {
        take("wallet_id", "from_wallet_id");
    }
    // The sides of a transfer between two currencies have sums of their own,
    // which no edit changes.
    if from.get("source_currency") != from.get("target_currency") {
        return Ok(side);
    }
    take("rate_at_operation", "rate_at_operation");
    take("rate_at_operation_text", "rate_at_operation_text");
    if side.is_some() {
        for column in [
            "note",
            "amount_original",
            "amount_original_minor",
            "currency",
            "amount_base",
            "amount_base_minor",
        ] {
            take(column, column);
        }
    } else if let (Some(minor), Some(rate)) = (
        to.get("amount_original_minor").and_then(Value::as_i64),
        from.get("rate_at_operation_text").and_then(Value::as_str),
    ) {
        // It keeps its amount; the base amount follows the rate of the day.
        let base = convert_minor_units_by_rate_ratio(minor, rate, "1")?;
        to.insert("amount_base_minor".to_owned(), Value::from(base));
        to.insert("amount_base".to_owned(), Value::from(base as f64 / 100.0));
    }
    Ok(side)
}

/// How the stamp of a placeholder ends: it only moves a peer's cursor.
pub(crate) const SKIP: &str = "-skip";

/// One entity version as it travels between devices (before encryption).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub table: String,
    pub uuid: String,
    pub hlc: String,
    pub deleted: bool,
    pub payload: Option<Value>,
    #[serde(default, skip_serializing)]
    pub lseq: i64,
    /// The version of the row the author had when making this one (its
    /// journal stamp before the edit). When it equals the receiver's version,
    /// the author saw that version: the edit replaces nothing behind anyone's
    /// back. `None` from builds before it, and for versions not made by an edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The fields this version changed relative to `base` (`"children"` for
    /// its child rows, such as a record's tags). `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Vec<String>>,
}

/// A table without rows says the same as one left out by an older build.
fn same_children(one: Option<&Value>, other: Option<&Value>) -> bool {
    let filled = |children: Option<&Value>| -> Vec<(String, Value)> {
        children
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter(|(_, rows)| rows.as_array().is_some_and(|rows| !rows.is_empty()))
            .map(|(table, rows)| (table.clone(), rows.clone()))
            .collect()
    };
    filled(one) == filled(other)
}

fn check_version(change: &Change) -> P2pResult<()> {
    let version = change
        .payload
        .as_ref()
        .and_then(|payload| payload.get("v"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if version > PAYLOAD_VERSION {
        return Err(ErrorCode::UpdateApp
            .because("a peer runs a newer Ledgera: update the app before syncing"));
    }
    Ok(())
}

/// Parents before children, then deletions the other way round. `None`: there
/// is nothing to apply (a table this build does not know, a placeholder).
fn apply_order(change: &Change) -> Option<usize> {
    schema::spec(&change.table)?;
    let order = schema::order(&change.table);
    if !change.deleted {
        Some(order)
    } else if change.hlc.ends_with(SKIP) {
        None
    } else {
        Some(2 * TABLES.len() - order)
    }
}

/// A change with its payload as text: parsed, a ledger of many years would
/// take several times the memory, and a phone has little.
#[derive(Debug)]
struct Packed {
    head: Change,
    payload: Option<String>,
}

impl Packed {
    fn open(&self) -> P2pResult<Change> {
        let payload = self
            .payload
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(Change {
            payload,
            ..self.head.clone()
        })
    }
}

/// Operations deleted at once by another device before a copy of the ledger is
/// made: so many, or half of a small ledger, but never for a few.
const MANY_DELETIONS: i64 = 50;
const FEW_DELETIONS: i64 = 5;
/// The feed whose deletion is being taken, and when a page of it last came.
const DELETION_FEED: &str = "deletion_feed";
const DELETION_AT: &str = "deletion_at";
/// A deletion broken off for this long (s) is over.
const DELETION_SILENCE_S: i64 = 600;
/// The last copy: where the journal ended then, and the time in its name.
const DELETION_COPY_LSEQ: &str = "deletion_copy_lseq";
const DELETION_COPY_AT: &str = "deletion_copy_at";

/// Versions by uuid: their stamps.
pub(crate) type Versions = HashMap<String, String>;

/// The changes of a feed read from its start, kept until all are here.
#[derive(Debug, Default)]
pub(crate) struct Load {
    changes: Vec<(usize, Packed)>,
}

impl Load {
    /// The changes without their contents.
    pub fn heads(&self) -> impl Iterator<Item = &Change> {
        self.changes.iter().map(|(_, packed)| &packed.head)
    }

    pub fn add(&mut self, changes: Vec<Change>) -> P2pResult<()> {
        for mut change in changes {
            check_version(&change)?;
            let Some(order) = apply_order(&change) else {
                continue;
            };
            let payload = change.payload.take().map(|payload| payload.to_string());
            self.changes.push((
                order,
                Packed {
                    head: change,
                    payload,
                },
            ));
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// The versions the feed brought: whoever sent it has them.
    pub fn versions(&self) -> Versions {
        self.changes
            .iter()
            .map(|(_, packed)| (packed.head.uuid.clone(), packed.head.hlc.clone()))
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyReport {
    pub applied: u32,
    pub skipped: u32,
    pub parked: u32,
    pub merged: u32,
    pub kept: u32,
    /// Changes that took effect here (applied or merged), by table: what the
    /// user sees as "received". Echoes of versions this device already holds
    /// are skipped and not counted.
    #[serde(default)]
    pub received_by_table: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Applied,
    Skipped,
    Parked,
    Merged,
    Kept,
}

impl ApplyReport {
    fn add(&mut self, status: Status) {
        match status {
            Status::Applied => self.applied += 1,
            Status::Skipped => self.skipped += 1,
            Status::Parked => self.parked += 1,
            Status::Merged => self.merged += 1,
            Status::Kept => self.kept += 1,
        }
    }

    fn add_change(&mut self, status: Status, table: &str) {
        self.add(status);
        if matches!(status, Status::Applied | Status::Merged) {
            *self.received_by_table.entry(table.to_owned()).or_default() += 1;
        }
    }

    /// How many changes took effect on this device.
    pub fn received(&self) -> u32 {
        self.received_by_table.values().sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRow {
    pub device_id: String,
    pub name: String,
    pub cursor: i64,
    pub address: String,
    pub last_sync_at: Option<String>,
    /// Pinned TLS fingerprint, empty while unknown.
    pub cert: String,
    /// The last entry of this device's journal the peer is known to hold;
    /// `None` until the first exchange after an upgrade.
    pub sent_lseq: Option<i64>,
    /// The last exchange with the peer, in either direction.
    pub last_exchange_at: Option<String>,
    pub last_received: i64,
    pub last_sent: i64,
    /// `{"received": {table: n}, "sent": {table: n}}` of the last exchange.
    pub last_breakdown: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictRow {
    pub id: i64,
    pub table_name: String,
    pub uuid: String,
    pub lost_hlc: String,
    pub won_hlc: String,
    pub lost_payload: String,
    pub recorded_at: String,
    /// Device whose later version replaced this device's edit.
    pub won_by: String,
    /// Short description of the replaced version ("Cafe · 450 KZT · 2026-12-15").
    pub lost_label: String,
    /// Short description of the version in the ledger now; `None` when the
    /// entry was deleted.
    pub won_label: Option<String>,
}

fn sql_err(error: rusqlite::Error) -> SyncError {
    error.to_string().into()
}

/// `sync_peers` columns added after the first beta.1 builds: the pinned TLS
/// fingerprint, then what the last exchange carried and what the peer holds.
const PEER_COLUMNS: &[(&str, &str)] = &[
    ("cert", "TEXT NOT NULL DEFAULT ''"),
    ("sent_lseq", "INTEGER DEFAULT NULL"),
    ("last_exchange_at", "TEXT DEFAULT NULL"),
    ("last_received", "INTEGER NOT NULL DEFAULT 0"),
    ("last_sent", "INTEGER NOT NULL DEFAULT 0"),
    ("last_breakdown", "TEXT NOT NULL DEFAULT ''"),
];

/// A replaced edit the user restored or chose to keep as it is.
const CONFLICT_COLUMNS: &[(&str, &str)] = &[("dismissed_at", "TEXT DEFAULT NULL")];
/// `base`: the version an edit was made from. `fields`: short hashes of the
/// fields of the journaled version (tables with `merge_fields`), to tell
/// which fields the next local edit changes. `changed`: the fields this version
/// changed relative to `base`, a JSON list, empty when unknown.
const ENTITY_COLUMNS: &[(&str, &str)] = &[
    ("base", "TEXT NOT NULL DEFAULT ''"),
    ("fields", "TEXT NOT NULL DEFAULT ''"),
    ("changed", "TEXT NOT NULL DEFAULT ''"),
];

/// When a change was held back here (ms), 0 before this was written down.
const PENDING_COLUMNS: &[(&str, &str)] = &[("parked_ms", "INTEGER NOT NULL DEFAULT 0")];

fn add_missing_columns(conn: &Connection, table: &str, wanted: &[(&str, &str)]) -> P2pResult<()> {
    let existing = column_names(conn, table)?;
    for (column, definition) in wanted {
        if !existing.iter().any(|name| name == column) {
            conn.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} {definition}"
            ))
            .map_err(sql_err)?;
        }
    }
    Ok(())
}

/// The device part of an HLC stamp (`<ms>-<counter>-<device>`).
pub fn stamp_device(stamp: &str) -> &str {
    let newest = stamp.split(MERGE_MARK).next().unwrap_or_default();
    newest.splitn(3, '-').nth(2).unwrap_or_default()
}

/// Whether `peer` has the version because it made it. A merge with an edit of
/// its own has the stamp of that edit in front, and is news to it all the same.
pub(crate) fn made_by(stamp: &str, peer: &str) -> bool {
    stamp_device(stamp) == peer && !stamp.contains(MERGE_MARK)
}

/// Joins the stamps of a field-by-field merge: `<newer>~<older>`. Sorts after
/// the newer stamp, and every device that merges the same two versions
/// builds the same one.
const MERGE_MARK: char = '~';

/// Whether `stamp` is, or was merged from, every version in `other`.
fn merges(stamp: &str, other: &str) -> bool {
    let parts: HashSet<&str> = stamp.split(MERGE_MARK).collect();
    other.split(MERGE_MARK).all(|part| parts.contains(part))
}

/// Where a journaled version comes from: the version it was made from, the
/// hashes of its fields and the fields it changed (see `ENTITY_COLUMNS`).
#[derive(Clone, Copy)]
struct Lineage<'a> {
    base: &'a str,
    hashes: &'a str,
    changed: &'a str,
}

/// A short, stable hash (FNV-1a folded to 32 bits).
fn short_hash(text: &str) -> u32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash ^ (hash >> 32)) as u32
}

/// A payload's fields (its child rows as `"children"`) by name, each with a
/// hash of its value.
fn field_hashes(payload: &Value) -> Vec<(String, u32)> {
    let mut hashes: Vec<(String, u32)> = payload
        .get("fields")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(name, value)| (name.clone(), short_hash(&value.to_string())))
        .collect();
    if let Some(children) = payload.get("children") {
        hashes.push(("children".to_owned(), short_hash(&children.to_string())));
    }
    hashes.sort();
    hashes
}

/// The hashes as they are journaled: a hash of the field names, then one
/// 8-digit hash per field in name order (about 140 bytes for a record, where
/// names would triple it).
fn encode_hashes(hashes: &[(String, u32)]) -> String {
    let names: Vec<&str> = hashes.iter().map(|(name, _)| name.as_str()).collect();
    let mut text = format!("{:08x}:", short_hash(&names.join(",")));
    for (_, hash) in hashes {
        text.push_str(&format!("{hash:08x}"));
    }
    text
}

/// The fields whose hashes differ from the journaled ones; `None` when the
/// journaled hashes are missing or have other fields (another schema).
fn changed_fields(journaled: &str, hashes: &[(String, u32)]) -> Option<Vec<String>> {
    let current = encode_hashes(hashes);
    let (layout, old) = journaled.split_once(':')?;
    let (current_layout, new) = current.split_once(':')?;
    if layout != current_layout || old.len() != new.len() {
        return None;
    }
    Some(
        hashes
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                old.get(index * 8..index * 8 + 8) != new.get(index * 8..index * 8 + 8)
            })
            .map(|(_, (name, _))| name.clone())
            .collect(),
    )
}

fn parse_changed(text: &str) -> Option<Vec<String>> {
    serde_json::from_str(text).ok()
}

/// Changes per table, as the counters of an exchange are kept.
pub type TableCounts = BTreeMap<String, u32>;

/// A short, human-readable description of an entity's fields for the list
/// of replaced edits: its name or category, amount and date.
pub fn describe_fields(fields: &Map<String, Value>) -> String {
    let text = |key: &str| {
        fields
            .get(key)
            .and_then(|value| match value {
                Value::String(text) => Some(text.trim().to_owned()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .filter(|text| !text.is_empty())
    };
    let mut parts = Vec::new();
    if let Some(title) = ["name", "title", "category", "description", "note"]
        .iter()
        .find_map(|key| text(key))
    {
        parts.push(title);
    }
    if let Some(amount) = ["amount_original", "amount", "target_amount", "amount_base"]
        .iter()
        .find_map(|key| text(key))
    {
        parts.push(match text("currency") {
            Some(currency) => format!("{amount} {currency}"),
            None => amount,
        });
    }
    if let Some(date) = ["date", "due_date", "start_date"]
        .iter()
        .find_map(|key| text(key))
    {
        parts.push(date);
    }
    parts.join(" · ")
}

fn to_json(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(value) => Value::from(value),
        ValueRef::Real(value) => serde_json::Number::from_f64(value)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        ValueRef::Text(value) => Value::String(String::from_utf8_lossy(value).into_owned()),
        ValueRef::Blob(value) => {
            Value::String(value.iter().map(|byte| format!("{byte:02x}")).collect())
        }
    }
}

fn to_sql(value: &Value) -> SqlValue {
    match value {
        Value::Null => SqlValue::Null,
        Value::Bool(flag) => SqlValue::Integer(i64::from(*flag)),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => SqlValue::Integer(integer),
            None => SqlValue::Real(number.as_f64().unwrap_or(0.0)),
        },
        Value::String(text) => SqlValue::Text(text.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

type Row = Map<String, Value>;

/// Statements run for every change are compiled once per connection: the sync
/// triggers make compiling one cost several times more than running it.
pub(super) trait Cached {
    fn run(&self, sql: &str, params: impl Params) -> rusqlite::Result<usize>;

    fn one<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T>;
}

impl Cached for Connection {
    fn run(&self, sql: &str, params: impl Params) -> rusqlite::Result<usize> {
        self.prepare_cached(sql)?.execute(params)
    }

    fn one<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        self.prepare_cached(sql)?.query_row(params, read)
    }
}

/// More than the engine has: a table has a handful of statements of its own.
const STATEMENTS: usize = 256;

pub struct SyncEngine {
    db_path: String,
    conn: Connection,
    device_id: String,
    columns: HashMap<&'static str, Vec<String>>,
    child_columns: HashMap<&'static str, Vec<String>>,
    /// See [`SyncEngine::deletes_can_be_refused`].
    guarded: OnceCell<HashSet<String>>,
    /// See [`SyncEngine::settle_waiting`].
    settling: Cell<bool>,
}

static ATTACHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Columns of `assets` that builds before 3.0.0-beta.2 do not have.
const ASSET_DATES: [&str; 2] = ["deactivated_on", "deleted_on"];
const ASSET_DATES_READ_KEY: &str = "asset_dates_read";
/// "1" once the feeds of the peers were read again, see `read_peers_once`.
const PEERS_READ_KEY: &str = "peer_feeds_read";
/// The furthest place in this journal, beyond its end, that a peer has named.
const PLACE_AHEAD_KEY: &str = "place_ahead";

impl SyncEngine {
    /// Open a ledger for sync, enabling (or refreshing) sync metadata — migration 003.
    pub fn open(db_path: &str) -> P2pResult<Self> {
        Self::connect(db_path, true)
    }

    /// Open a ledger whose sync metadata is already enabled (cheap: no DDL
    /// on the ledger tables). Used per request by the sync server.
    pub fn attach(db_path: &str) -> P2pResult<Self> {
        ATTACHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self::connect(db_path, false)
    }

    /// Engines attached in this process so far (tests of connection reuse).
    #[doc(hidden)]
    pub fn attach_count() -> u64 {
        ATTACHES.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn connect(db_path: &str, ensure: bool) -> P2pResult<Self> {
        let mut conn = ledgera_engine_storage::open_ledger(db_path).map_err(sql_err)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))
            .map_err(sql_err)?;
        conn.set_prepared_statement_cache_capacity(STATEMENTS);
        // As in the storage: a write that starts by reading takes the write lock
        // first, or it fails at once when another thread is writing.
        conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(sql_err)?;
        let mut decisions_are_new = false;
        if ensure || !sync_metadata_enabled(&conn)? {
            ensure_mandatory_confirm_schema(&conn)?;
            ensure_goal_sources_schema(&conn)?;
            decisions_are_new = !column_names(&conn, schema::DECISIONS)?
                .iter()
                .any(|column| column == "uuid");
            ensure_sync_metadata(&mut conn)?;
        }
        conn.execute_batch(ENGINE_DDL).map_err(sql_err)?;
        if decisions_are_new {
            // A build without this table skipped the decisions of its peers and
            // moved on: read their journals once more from the start.
            conn.execute("UPDATE sync_peers SET cursor = 0", [])
                .map_err(sql_err)?;
            // The same for the cloud feed.
            crate::relay::position::read_feed_again(&conn)?;
        }
        // Columns added after the first beta.1 builds.
        add_missing_columns(&conn, "sync_peers", PEER_COLUMNS)?;
        add_missing_columns(&conn, "sync_conflicts", CONFLICT_COLUMNS)?;
        add_missing_columns(&conn, "sync_entities", ENTITY_COLUMNS)?;
        add_missing_columns(&conn, "sync_pending", PENDING_COLUMNS)?;
        let device_id = hlc::device_id(&conn)?;
        let mut columns = HashMap::new();
        let mut child_columns = HashMap::new();
        for spec in TABLES {
            let derived = derived_columns(spec.name);
            let names = column_names(&conn, spec.name)?
                .into_iter()
                .filter(|column| {
                    (column != "id" || spec.key != "id")
                        && !is_sync_column(column)
                        && !derived.contains(&column.as_str())
                })
                .collect();
            columns.insert(spec.name, names);
            for child in spec.children {
                let names = column_names(&conn, child.table)?
                    .into_iter()
                    .filter(|column| column != "id" && column != child.parent_column)
                    .collect();
                child_columns.insert(child.table, names);
            }
        }
        let engine = Self {
            db_path: db_path.to_owned(),
            conn,
            device_id,
            columns,
            child_columns,
            guarded: OnceCell::new(),
            settling: Cell::new(false),
        };
        engine.read_asset_dates_once()?;
        engine.read_peers_once()?;
        engine.hash_transfers_once()?;
        engine.send_merges_once()?;
        Ok(engine)
    }

    /// Earlier builds took a merge for a version of the device whose edit was
    /// the newer one and did not send it there, so that device kept its own. All
    /// of them enter the journal again; who has them changes nothing.
    fn send_merges_once(&self) -> P2pResult<()> {
        if self.state_int(MERGES_SENT_AGAIN)? == 1 {
            return Ok(());
        }
        self.in_captured_tx(|this| {
            let merges: Vec<String> = this
                .conn
                .prepare("SELECT uuid FROM sync_entities WHERE instr(hlc, ?1) > 0 ORDER BY lseq")
                .map_err(sql_err)?
                .query_map([MERGE_MARK.to_string()], |row| row.get(0))
                .map_err(sql_err)?
                .collect::<Result<_, _>>()
                .map_err(sql_err)?;
            for uuid in merges {
                let lseq = this.next_lseq()?;
                this.conn
                    .run(
                        "UPDATE sync_entities SET lseq = ?1 WHERE uuid = ?2",
                        (lseq, &uuid),
                    )
                    .map_err(sql_err)?;
            }
            this.set_state(MERGES_SENT_AGAIN, "1")
        })
    }

    /// Never lower than a number given out before, also when the file is an
    /// older copy put back by hand and its counter has gone back: the others
    /// remember how far they have read and ask for nothing below that.
    fn next_lseq(&self) -> P2pResult<i64> {
        let lseq = self.state_int("lseq")?.max(hlc::wall_ms()) + 1;
        self.set_last_lseq(lseq)?;
        Ok(lseq)
    }

    /// Transfers journaled before they were merged field by field have no
    /// hashes, and what their next edit changes could not be told.
    fn hash_transfers_once(&self) -> P2pResult<()> {
        if self.state_int(TRANSFERS_HASHED)? == 1 {
            return Ok(());
        }
        let spec = schema::spec("transfers").ok_or("unknown table")?;
        let uuids: Vec<String> = self
            .conn
            .prepare(
                "SELECT t.uuid FROM transfers t JOIN sync_entities e ON e.uuid = t.uuid
                 WHERE e.deleted = 0 AND e.hlc = t.updated_at AND COALESCE(e.fields, '') = ''",
            )
            .map_err(sql_err)?
            .query_map([], |row| row.get(0))
            .map_err(sql_err)?
            .collect::<Result<_, _>>()
            .map_err(sql_err)?;
        let tx = self.conn.unchecked_transaction().map_err(sql_err)?;
        for uuid in uuids {
            let Some(row) = self.row_by_uuid(spec, &uuid)? else {
                continue;
            };
            let hashes = encode_hashes(&field_hashes(&self.encode(spec, &row)?));
            // Edited since: these are not the fields of the journaled version.
            tx.execute(
                "UPDATE sync_entities SET fields = ?1 WHERE uuid = ?2
                    AND hlc = (SELECT updated_at FROM transfers WHERE uuid = ?2)",
                (&hashes, &uuid),
            )
            .map_err(sql_err)?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, '1')",
            [TRANSFERS_HASHED],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)
    }

    /// Earlier builds did not check which device of the group answered at a
    /// remembered address, and wrote the place in one feed down as the place in
    /// another. Entries before it were never asked for again. Which places are
    /// wrong cannot be told, so every feed is read once more from the start:
    /// versions already here change nothing.
    fn read_peers_once(&self) -> P2pResult<()> {
        if self.state_int(PEERS_READ_KEY)? == 1 {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction().map_err(sql_err)?;
        tx.execute("UPDATE sync_peers SET cursor = 0, sent_lseq = NULL", [])
            .map_err(sql_err)?;
        tx.execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, '1')",
            [PEERS_READ_KEY],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)
    }

    /// A build without [`ASSET_DATES`] took the versions of its peers without
    /// them and moved on. Their journals are read once more from the start, and
    /// the others are asked to send theirs to the cloud, which keeps nothing
    /// that every device has: `fill_asset_dates` takes what was left out.
    ///
    /// Remembered by a mark and not told by the absence of the columns: they
    /// are added before the engine opens the ledger.
    fn read_asset_dates_once(&self) -> P2pResult<()> {
        let known = &self.columns["assets"];
        if !ASSET_DATES
            .iter()
            .all(|date| known.iter().any(|column| column == date))
            || self.state_int(ASSET_DATES_READ_KEY)? == 1
        {
            return Ok(());
        }
        // Without assets, or without a version from another device, nothing
        // can have been left out.
        let shared: bool = self
            .conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM sync_entities WHERE table_name = 'assets')
                    AND EXISTS (SELECT 1 FROM sync_entities WHERE hlc NOT LIKE ?1)",
                [format!("%-{}", self.device_id)],
                |row| row.get(0),
            )
            .map_err(sql_err)?;
        if shared {
            self.conn
                .execute("UPDATE sync_peers SET cursor = 0", [])
                .map_err(sql_err)?;
            crate::relay::position::read_feed_again(&self.conn)?;
            crate::relay::position::ask_for_all(self)?;
        }
        self.conn
            .execute(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, '1')",
                [ASSET_DATES_READ_KEY],
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    // --- transactions ----------------------------------------------------------

    fn in_tx<T>(&self, f: impl FnOnce(&Self) -> P2pResult<T>) -> P2pResult<T> {
        self.conn
            .execute_batch(
                "BEGIN IMMEDIATE;
                 INSERT OR REPLACE INTO sync_state (key, value) VALUES ('capture_changes', '0');
                 PRAGMA defer_foreign_keys = ON;",
            )
            .map_err(|error| {
                // BEGIN may have succeeded before a later statement failed.
                if !self.conn.is_autocommit() {
                    let _ = self.conn.execute_batch("ROLLBACK");
                }
                sql_err(error)
            })?;
        match f(self) {
            Ok(value) => {
                let committed = self.conn.execute_batch(
                    "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('capture_changes', '1');
                     COMMIT;",
                );
                if let Err(error) = committed {
                    let _ = self.conn.execute_batch("ROLLBACK");
                    return Err(sql_err(error));
                }
                Ok(value)
            }
            Err(error) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    // --- journal ---------------------------------------------------------------

    fn state_int(&self, key: &str) -> P2pResult<i64> {
        Ok(self
            .conn
            .one(
                "SELECT value FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sql_err)?
            .and_then(|value| value.parse().ok())
            .unwrap_or(0))
    }

    fn state_text(&self, key: &str) -> P2pResult<Option<String>> {
        self.conn
            .one(
                "SELECT value FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)
    }

    fn set_state(&self, key: &str, value: &str) -> P2pResult<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
                [key, value],
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// Entries of the journal after `lseq`: what a peer there still has to take.
    pub fn left_after(&self, lseq: i64) -> P2pResult<u64> {
        self.conn
            .one(
                "SELECT COUNT(*) FROM sync_entities WHERE lseq > ?1",
                [lseq],
                |row| row.get::<_, i64>(0),
            )
            .map(i64::unsigned_abs)
            .map_err(sql_err)
    }

    /// How many journal entries come after `lseq`, up to `through`.
    pub(crate) fn left_between(&self, lseq: i64, through: i64) -> P2pResult<u64> {
        self.conn
            .one(
                "SELECT COUNT(*) FROM sync_entities WHERE lseq > ?1 AND lseq <= ?2",
                [lseq, through],
                |row| row.get::<_, i64>(0),
            )
            .map(i64::unsigned_abs)
            .map_err(sql_err)
    }

    /// Where the edits made on this device end. What an exchange or a join
    /// writes does not count.
    pub(crate) fn last_edit(&self) -> Option<i64> {
        self.conn
            .one("SELECT MAX(seq) FROM sync_outbox", [], |row| row.get(0))
            .ok()
            .flatten()
    }

    pub fn last_lseq(&self) -> P2pResult<i64> {
        self.state_int("lseq")
    }

    /// Whether a placeholder stands for a version made here that this journal
    /// does not know.
    pub(crate) fn has_lost(&self, changes: &[Change]) -> P2pResult<bool> {
        for change in changes {
            if !change.hlc.ends_with(SKIP) || schema::spec(&change.table).is_none() {
                continue;
            }
            let known: i64 = self
                .conn
                .one(
                    "SELECT EXISTS (SELECT 1 FROM sync_entities WHERE uuid = ?1)",
                    [&self.resolve_alias(&change.uuid)?],
                    |row| row.get(0),
                )
                .map_err(sql_err)?;
            if known == 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `peer` asks for what comes after `since`, a number this journal has not
    /// reached: the file is an older copy. The feed of the peer, which holds
    /// what was lost, is then read from its start. Once for a number: a peer
    /// may also hold a place that an earlier build got wrong.
    pub(crate) fn notice_older_copy(&self, peer: &str, since: i64) -> P2pResult<()> {
        if since <= self.last_lseq()?.max(self.state_int(PLACE_AHEAD_KEY)?) {
            return Ok(());
        }
        self.in_tx(|this| {
            this.conn
                .run(
                    "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
                    (PLACE_AHEAD_KEY, since.to_string()),
                )
                .map_err(sql_err)?;
            this.read_peer_again(peer)
        })
    }

    fn set_last_lseq(&self, lseq: i64) -> P2pResult<()> {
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
    fn touch(&self, table: &str, uuid: &str, stamp: &str, deleted: bool) -> P2pResult<()> {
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
    fn touch_remote(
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

    fn in_captured_tx(&self, f: impl FnOnce(&Self) -> P2pResult<()>) -> P2pResult<()> {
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

    fn row_by_uuid(&self, spec: &TableSpec, uuid: &str) -> P2pResult<Option<Row>> {
        Ok(self
            .select_rows(spec, " WHERE uuid = ?1", &[uuid])?
            .into_iter()
            .next())
    }

    fn uuid_of(&self, table: &str, local_id: &Value) -> P2pResult<Value> {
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
    fn fields(&self, spec: &TableSpec, row: &Row) -> P2pResult<Row> {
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

    fn encode(&self, spec: &TableSpec, row: &Row) -> P2pResult<Value> {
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
    fn operations_of(&self, transfer: &str) -> P2pResult<Vec<String>> {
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

    fn resolve_alias(&self, uuid: &str) -> P2pResult<String> {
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
    fn deletes_can_be_refused(&self, table: &str) -> P2pResult<bool> {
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
    fn resolve_fields(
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

    pub fn peer_cursor(&self, device_id: &str) -> P2pResult<i64> {
        Ok(self
            .conn
            .query_row(
                "SELECT cursor FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?
            .unwrap_or(0))
    }

    /// `address` does not lead to this peer; a newer one it has got stays.
    pub(crate) fn forget_address(&self, device_id: &str, address: &str) -> P2pResult<()> {
        self.conn
            .execute(
                "UPDATE sync_peers SET address = '' WHERE device_id = ?1 AND address = ?2",
                (device_id, address),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// The feed of the peer is read from its start next time.
    pub(crate) fn read_peer_again(&self, device_id: &str) -> P2pResult<()> {
        self.conn
            .execute("UPDATE sync_peers SET cursor = 0 WHERE device_id = ?1", [device_id])
            .map(|_| ())
            .map_err(sql_err)
    }

    pub fn save_peer(
        &self,
        device_id: &str,
        name: Option<&str>,
        cursor: Option<i64>,
        address: Option<&str>,
    ) -> P2pResult<()> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO sync_peers (device_id) VALUES (?1)",
                [device_id],
            )
            .map_err(sql_err)?;
        if let Some(name) = name {
            self.conn
                .execute(
                    "UPDATE sync_peers SET name = ?1 WHERE device_id = ?2",
                    (name, device_id),
                )
                .map_err(sql_err)?;
        }
        if let Some(address) = address {
            self.conn
                .execute(
                    "UPDATE sync_peers SET address = ?1 WHERE device_id = ?2",
                    (address, device_id),
                )
                .map_err(sql_err)?;
        }
        if let Some(cursor) = cursor {
            self.conn
                .execute(
                    &format!(
                        "UPDATE sync_peers SET cursor = ?1, last_sync_at = {NOW_SQL} WHERE device_id = ?2"
                    ),
                    (cursor, device_id),
                )
                .map_err(sql_err)?;
        }
        Ok(())
    }

    /// The TLS fingerprint pinned for a peer, `None` while it has never
    /// been reached over TLS.
    pub fn peer_cert(&self, device_id: &str) -> P2pResult<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT cert FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sql_err)?
            .filter(|cert| !cert.is_empty()))
    }

    /// Pin a peer's TLS fingerprint. From then on this device talks to it only
    /// over TLS with this certificate, or one the group signature vouches for.
    pub fn save_peer_cert(&self, device_id: &str, cert: &str) -> P2pResult<()> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO sync_peers (device_id) VALUES (?1)",
                [device_id],
            )
            .map_err(sql_err)?;
        self.conn
            .execute(
                "UPDATE sync_peers SET cert = ?1 WHERE device_id = ?2",
                (cert, device_id),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// Ties this ledger file to the installation that syncs it. `install_id`
    /// is kept by the app outside the database (user settings), so a copy of
    /// the file opened on another computer arrives with a different one. Then
    /// the copy becomes a new device: a new device id and TLS identity, and no
    /// paired devices (the group key stayed on the original computer).
    /// Returns true when that happened. The first claim only records the id.
    pub fn claim_install(&self, install_id: &str) -> P2pResult<bool> {
        let install_id = install_id.trim();
        if install_id.is_empty() {
            return Ok(false);
        }
        self.in_tx(|engine| {
            let stored: Option<String> = engine
                .conn
                .query_row(
                    "SELECT value FROM sync_state WHERE key = 'install_id'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(sql_err)?;
            let copied = stored.as_deref().is_some_and(|stored| stored != install_id);
            if copied {
                assign_new_device_id(&engine.conn).map_err(|error| error.to_string())?;
                engine
                    .conn
                    .execute_batch(
                        "DELETE FROM sync_state WHERE key IN ('tls_cert', 'tls_key');
                         DELETE FROM sync_peers;",
                    )
                    .map_err(sql_err)?;
            }
            if copied || stored.is_none() {
                engine
                    .conn
                    .execute(
                        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('install_id', ?1)",
                        [install_id],
                    )
                    .map_err(sql_err)?;
            }
            Ok(copied)
        })
    }

    /// Whether this device has synced (or paired) with `device_id`.
    pub fn knows_peer(&self, device_id: &str) -> P2pResult<bool> {
        self.conn
            .query_row(
                "SELECT 1 FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |_| Ok(()),
            )
            .optional()
            .map(|found| found.is_some())
            .map_err(sql_err)
    }

    pub fn forget_peer(&self, device_id: &str) -> P2pResult<()> {
        self.conn
            .execute("DELETE FROM sync_peers WHERE device_id = ?1", [device_id])
            .map(|_| ())
            .map_err(sql_err)
    }

    pub fn peers(&self) -> P2pResult<Vec<PeerRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT device_id, name, cursor, address, last_sync_at, cert, sent_lseq,
                        last_exchange_at, last_received, last_sent, last_breakdown
                 FROM sync_peers ORDER BY name",
            )
            .map_err(sql_err)?;
        stmt.query_map([], |row| {
            Ok(PeerRow {
                device_id: row.get(0)?,
                name: row.get(1)?,
                cursor: row.get(2)?,
                address: row.get(3)?,
                last_sync_at: row.get(4)?,
                cert: row.get(5)?,
                sent_lseq: row.get(6)?,
                last_exchange_at: row.get(7)?,
                last_received: row.get(8)?,
                last_sent: row.get(9)?,
                last_breakdown: row.get(10)?,
            })
        })
        .map_err(sql_err)?
        .collect::<Result<_, _>>()
        .map_err(sql_err)
    }

    /// Remember what one exchange with a peer carried, in both directions.
    pub fn save_exchange(
        &self,
        device_id: &str,
        received: &TableCounts,
        sent: &TableCounts,
    ) -> P2pResult<()> {
        let total = |counts: &TableCounts| i64::from(counts.values().sum::<u32>());
        let breakdown = json!({"received": received, "sent": sent}).to_string();
        self.conn
            .execute(
                "INSERT OR IGNORE INTO sync_peers (device_id) VALUES (?1)",
                [device_id],
            )
            .map_err(sql_err)?;
        self.conn
            .execute(
                &format!(
                    "UPDATE sync_peers SET last_exchange_at = {NOW_SQL}, last_received = ?1,
                        last_sent = ?2, last_breakdown = ?3 WHERE device_id = ?4"
                ),
                (total(received), total(sent), breakdown, device_id),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// The peer holds this device's journal up to `lseq` (it pulled or
    /// accepted a push up to there).
    pub fn mark_sent(&self, device_id: &str, lseq: i64) -> P2pResult<()> {
        self.conn
            .execute(
                "UPDATE sync_peers SET sent_lseq = MAX(COALESCE(sent_lseq, 0), ?1)
                 WHERE device_id = ?2",
                (lseq, device_id),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// Changes of this ledger the peer does not have yet: journal entries
    /// after what it holds (except its own versions coming back) and local
    /// edits not in the journal yet. `None` while that is unknown.
    pub fn pending_for(&self, device_id: &str) -> P2pResult<Option<i64>> {
        self.pending_after(device_id, None)
    }

    /// The same while an exchange runs in which it came to `reached`: that is
    /// written down only at the end.
    pub(crate) fn pending_after(
        &self,
        device_id: &str,
        reached: Option<i64>,
    ) -> P2pResult<Option<i64>> {
        let sent: Option<i64> = self
            .conn
            .query_row(
                "SELECT sent_lseq FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?
            .flatten();
        let Some(sent) = sent.max(reached) else {
            return Ok(None);
        };
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM (
                    SELECT uuid FROM sync_entities WHERE lseq > ?1 AND hlc NOT LIKE ?2
                    UNION
                    SELECT uuid FROM sync_outbox WHERE synced_at IS NULL
                 )",
                (sent, format!("%-{device_id}")),
                |row| row.get(0),
            )
            .map(Some)
            .map_err(sql_err)
    }

    /// Local edits waiting to enter the journal (cheap: an index lookup).
    pub fn unsent_edits(&self) -> P2pResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM sync_outbox WHERE synced_at IS NULL",
                [],
                |row| row.get(0),
            )
            .map_err(sql_err)
    }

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

    /// The payload version a device has to read to take this whole ledger.
    pub fn needs_version(&self) -> P2pResult<i64> {
        let mut needs = 1;
        for child in TABLES.iter().flat_map(|spec| spec.children) {
            if child.since > needs
                && self
                    .conn
                    .one(
                        &format!("SELECT EXISTS (SELECT 1 FROM {})", child.table),
                        [],
                        |row| row.get(0),
                    )
                    .map_err(sql_err)?
            {
                needs = child.since;
            }
        }
        Ok(needs)
    }

    /// The ledger's base currency (every synced amount is stored in it);
    /// `None` for a ledger without one recorded.
    pub fn base_currency(&self) -> P2pResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM schema_meta WHERE key = 'base_currency' LIMIT 1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map(|value| value.map(|code| code.trim().to_uppercase()))
            .or_else(|error| match error {
                // A ledger without schema_meta (tests, very old files).
                rusqlite::Error::SqliteFailure(_, Some(ref message))
                    if message.contains("no such table") =>
                {
                    Ok(None)
                }
                other => Err(sql_err(other)),
            })
    }

    /// Received changes waiting in `sync_pending`: all of them, and those
    /// held back because the sending device's clock is more than a day ahead
    /// (the user can fix that; the others wait for data they refer to).
    pub fn pending_summary(&self) -> P2pResult<(i64, i64)> {
        self.conn
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(reason LIKE ?1), 0) FROM sync_pending",
                [CLOCK_AHEAD],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(sql_err)
    }

    pub fn pending_count(&self) -> P2pResult<i64> {
        self.conn
            .one("SELECT COUNT(*) FROM sync_pending", [], |row| row.get(0))
            .map_err(sql_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checking a deletion eagerly is slow, so it is done only for tables whose
    /// rows another table may hold on to; operations are not among them.
    #[test]
    fn only_rows_that_others_hold_on_to_are_checked_before_deleting() {
        let dir = std::env::temp_dir().join(format!("ledgera-guarded-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ledger.db").to_string_lossy().into_owned();
        ledgera_engine_storage::initialize_database(&path).unwrap();
        let engine = SyncEngine::open(&path).unwrap();
        assert!(!engine.deletes_can_be_refused("records").unwrap());
        assert!(engine.deletes_can_be_refused("wallets").unwrap());
    }
}
