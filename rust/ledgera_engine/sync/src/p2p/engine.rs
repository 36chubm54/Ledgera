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

mod apply;
mod conflicts;
mod journal;
mod peers;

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
