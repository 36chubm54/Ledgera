//! Write unit: the one way storage changes the database.
//!
//! A write unit is a single IMMEDIATE transaction. The operation body says
//! which local id sequences it disturbed; on commit the unit renumbers them
//! (with sync change capture paused, inside the same transaction, together
//! with the link remap), then drops the cached read connections and advances
//! the ledger revision. Callers get back the id maps so they can translate the ids they inserted.
//!
//! Nothing outside this module opens a connection for writing or calls
//! `storage_clear_read_connection_cache` after a write: the
//! `writes_go_through_the_write_unit` test keeps it that way.

use crate::{
    StorageResult, open_sqlite_connection, sqlite_err, storage_clear_read_connection_cache,
};
use crate::id_moves::IdMove;
use crate::ledger_revision::advance_with_moves;
use rusqlite::{Connection, Transaction};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::ops::Deref;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Shared by the write units that run, alone for [`hold_ledger_writes`].
static WRITES: RwLock<()> = RwLock::new(());

thread_local! {
    /// Whether this thread is the one that holds the others back.
    static HOLDS_WRITES: Cell<bool> = const { Cell::new(false) };
}

/// While it lives, the write units of other threads wait; those of its own
/// thread go on.
pub struct HeldWrites {
    _alone: RwLockWriteGuard<'static, ()>,
    /// Belongs to its thread.
    _here: PhantomData<*const ()>,
}

/// For a step that looks at a ledger and then puts another in its place: what a
/// person saves between the two would be lost. Not to be taken twice at once.
#[must_use]
pub fn hold_ledger_writes() -> HeldWrites {
    let alone = WRITES.write().unwrap_or_else(PoisonError::into_inner);
    HOLDS_WRITES.set(true);
    HeldWrites {
        _alone: alone,
        _here: PhantomData,
    }
}

impl Drop for HeldWrites {
    fn drop(&mut self) {
        HOLDS_WRITES.set(false);
    }
}

fn wait_for_turn() -> Option<RwLockReadGuard<'static, ()>> {
    (!HOLDS_WRITES.get()).then(|| WRITES.read().unwrap_or_else(PoisonError::into_inner))
}

/// A table whose local integer ids are kept dense and ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum IdSequence {
    Transfers,
    MandatoryTemplates,
    Debts,
    Records,
}

/// Renumbering order on commit. Records go last: the other sequences remap
/// `records` columns that point at them, and record ids depend on nothing.
const COMMIT_ORDER: [IdSequence; 4] = [
    IdSequence::Transfers,
    IdSequence::MandatoryTemplates,
    IdSequence::Debts,
    IdSequence::Records,
];

fn renumber_in_tx(tx: &Transaction<'_>, sequence: IdSequence) -> StorageResult<HashMap<i64, i64>> {
    match sequence {
        IdSequence::Transfers => crate::normalize_transfer_ids_in_tx(tx),
        IdSequence::MandatoryTemplates => crate::normalize_mandatory_template_ids_in_tx(tx),
        IdSequence::Debts => crate::planning::normalize_debt_ids_in_tx(tx),
        IdSequence::Records => crate::normalize_record_ids_in_tx(tx),
    }
}

/// The transaction handed to a write unit body. It dereferences to the
/// rusqlite transaction, so `*_in_tx` helpers take it as they are.
pub(crate) struct WriteTx<'c> {
    tx: Transaction<'c>,
    on_commit: Vec<IdSequence>,
    /// Told to `id_moves` once the unit is committed.
    moves: RefCell<Vec<IdMove>>,
}

impl<'c> Deref for WriteTx<'c> {
    type Target = Transaction<'c>;

    fn deref(&self) -> &Self::Target {
        &self.tx
    }
}

impl WriteTx<'_> {
    /// Renumber `sequence` when the unit commits.
    pub(crate) fn renumber_on_commit(&mut self, sequence: IdSequence) {
        if !self.on_commit.contains(&sequence) {
            self.on_commit.push(sequence);
        }
    }

    /// Renumber `sequence` now, for bodies that must rewrite rows that
    /// mention the new ids before commit (import remaps transfer markers).
    pub(crate) fn renumber_now(&self, sequence: IdSequence) -> StorageResult<HashMap<i64, i64>> {
        let map = renumber_in_tx(&self.tx, sequence)?;
        self.moves.borrow_mut().push(IdMove::renumbered(sequence, &map));
        Ok(map)
    }

    /// Say that the body puts other rows under the ids of whole tables: an id
    /// remembered from before must not lead to one of them.
    pub(crate) fn replaces_tables(&self) {
        self.moves.borrow_mut().push(IdMove::Replaced);
    }
}

/// Old id to new id for every sequence renumbered on commit.
#[derive(Debug, Default)]
pub(crate) struct IdMaps {
    maps: HashMap<IdSequence, HashMap<i64, i64>>,
}

impl IdMaps {
    /// The id `id` of `sequence` has after commit (unchanged when the
    /// sequence was not renumbered or the id did not move).
    pub(crate) fn resolve(&self, sequence: IdSequence, id: i64) -> i64 {
        self.maps
            .get(&sequence)
            .and_then(|map| map.get(&id))
            .copied()
            .unwrap_or(id)
    }
}

/// Connection setup that has to happen before the transaction begins:
/// `PRAGMA foreign_keys` is a no-op inside one, and lazy schema upgrades
/// run on the bare connection as they did before the write unit existed.
#[derive(Default)]
pub(crate) struct Setup {
    foreign_keys: bool,
    prepare: Vec<fn(&Connection) -> StorageResult<()>>,
}

impl Setup {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Enforce foreign keys for this unit.
    pub(crate) fn foreign_keys(mut self) -> Self {
        self.foreign_keys = true;
        self
    }

    /// Run `step` on the connection before the transaction begins.
    pub(crate) fn prepare(mut self, step: fn(&Connection) -> StorageResult<()>) -> Self {
        self.prepare.push(step);
        self
    }
}

/// What a committed write unit returns.
pub(crate) struct Committed<T> {
    pub(crate) value: T,
    pub(crate) ids: IdMaps,
}

/// Run `body` in one write unit on `db_path`.
///
/// If `body` fails, the transaction rolls back and the read cache is left
/// alone. On success the scheduled sequences are renumbered, the transaction
/// commits and the cached read connections are dropped.
pub(crate) fn write<T>(
    db_path: &str,
    body: impl FnOnce(&mut WriteTx<'_>) -> StorageResult<T>,
) -> StorageResult<Committed<T>> {
    write_with(db_path, Setup::new(), body)
}

/// [`write`] with connection [`Setup`] before the transaction.
pub(crate) fn write_with<T>(
    db_path: &str,
    setup: Setup,
    body: impl FnOnce(&mut WriteTx<'_>) -> StorageResult<T>,
) -> StorageResult<Committed<T>> {
    // SQLite refuses it as well; this says why.
    if crate::is_view_only(db_path) {
        return Err(crate::VIEW_ONLY.to_owned());
    }
    let _turn = wait_for_turn();
    let mut conn = open_sqlite_connection(db_path)?;
    for step in &setup.prepare {
        step(&conn)?;
    }
    if setup.foreign_keys {
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(sqlite_err)?;
    }
    let rows_changed_before = conn.total_changes();
    let tx = conn.transaction().map_err(sqlite_err)?;
    let mut unit = WriteTx {
        tx,
        on_commit: Vec::new(),
        moves: RefCell::default(),
    };
    let value = body(&mut unit)?;
    let WriteTx { tx, on_commit, moves } = unit;
    let mut moves = moves.into_inner();
    let mut ids = IdMaps::default();
    for sequence in COMMIT_ORDER {
        if on_commit.contains(&sequence) {
            let map = renumber_in_tx(&tx, sequence)?;
            moves.push(IdMove::renumbered(sequence, &map));
            ids.maps.insert(sequence, map);
        }
    }
    let changed_rows = tx.total_changes() != rows_changed_before;
    tx.commit().map_err(sqlite_err)?;
    storage_clear_read_connection_cache();
    // A write that touched no row (nothing left to delete, a tag already normal)
    // leaves every number on screen as it was.
    if changed_rows {
        advance_with_moves(db_path, moves);
    }
    Ok(Committed { value, ids })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Transactions and read-cache invalidation belong to the write unit.
    /// Schema migration and the read-only currency transfer quote are the
    /// only other places that open a transaction.
    #[test]
    fn writes_go_through_the_write_unit() {
        const ALLOWED_TRANSACTIONS: [(&str, &str); 2] = [
            ("sync_metadata.rs", "ensure_sync_metadata"),
            ("transfers.rs", "currency_transfer_quote"),
        ];
        let mut offenders = Vec::new();
        for (file, source) in sources_of_the_crate() {
            let mut function = String::new();
            for (index, line) in source.lines().enumerate() {
                if line.starts_with("#[cfg(test)]") || line.starts_with("mod tests") {
                    break;
                }
                let trimmed = line.trim_start();
                for prefix in ["pub fn ", "pub(crate) fn ", "fn "] {
                    if let Some(rest) = trimmed.strip_prefix(prefix) {
                        function = rest.split(['(', '<']).next().unwrap_or("").to_owned();
                    }
                }
                let opens_tx =
                    line.contains(".transaction()") || line.contains(".unchecked_transaction()");
                let allowed = ALLOWED_TRANSACTIONS
                    .iter()
                    .any(|(f, name)| *f == file && *name == function);
                if (opens_tx && !allowed) || line.contains("storage_clear_read_connection_cache();")
                {
                    offenders.push(format!("{file}:{} in {function}", index + 1));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "write outside the write unit: {offenders:?}"
        );
    }

    /// The same for writes without a transaction of their own: whoever opens a
    /// connection only reads on it. Schema upgrades (`ensure_*`) are lazy and
    /// belong to reading; the others here do not change what a ledger holds.
    #[test]
    fn a_connection_opened_elsewhere_only_reads() {
        const ALLOWED: [(&str, &str); 3] = [
            // The schema, before anyone uses the ledger.
            ("lib.rs", "initialize_database"),
            // Fills the new file that takes the place of the ledger.
            ("ledger_encryption.rs", "write_copy"),
            // Gives its transaction up.
            ("view_only.rs", "update_due"),
        ];
        let functions = functions_of_the_crate();
        let mentions = |body: &str, name: &str| {
            ["&conn", "&mut conn"].iter().any(|conn| {
                body.match_indices(&format!("{name}({conn}")).any(|(at, _)| {
                    !body[..at].ends_with(|before: char| before.is_alphanumeric() || before == '_')
                })
            })
        };
        let executes = |body: &str| body.contains(".execute(") || body.contains(".execute_batch(");
        let helpers: Vec<&str> = functions
            .iter()
            .filter(|(_, name, body)| executes(body) && !name.starts_with("ensure_"))
            .map(|(_, name, _)| name.as_str())
            .collect();
        let offenders: Vec<_> = functions
            .iter()
            .filter(|(_, _, body)| {
                body.contains("open_ledger(") || body.contains("open_sqlite_connection(")
            })
            .filter(|(_, _, body)| {
                body.contains("conn.execute")
                    || helpers.iter().any(|name| mentions(body, name))
            })
            .filter(|(file, name, _)| !ALLOWED.contains(&(file.as_str(), name.as_str())))
            .map(|(file, name, _)| format!("{name} in {file}"))
            .collect();
        assert!(offenders.is_empty(), "write outside the write unit: {offenders:?}");
    }

    /// (file, text) of everything but files of tests and this module.
    fn sources_of_the_crate() -> Vec<(String, String)> {
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut sources = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let file = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    folders.push(path);
                } else if file.ends_with(".rs")
                    && !file.ends_with("tests.rs")
                    && file != "write_unit.rs"
                {
                    sources.push((file, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        assert!(
            sources.iter().any(|(file, _)| file == "debts.rs"),
            "modules of a folder are read too"
        );
        sources
    }

    /// (file, name, body without line breaks) of every function outside tests and this module.
    fn functions_of_the_crate() -> Vec<(String, String, String)> {
        let mut functions = Vec::new();
        for (file, source) in sources_of_the_crate() {
            let code = source.split("\nmod tests {").next().unwrap();
            let mut current: Option<(String, String, String)> = None;
            for line in code.lines() {
                let trimmed = line.trim_start();
                let rest = ["pub fn ", "pub(crate) fn ", "fn "]
                    .iter()
                    .find_map(|prefix| trimmed.strip_prefix(prefix));
                if let Some(rest) = rest {
                    let name = rest.split(['(', '<']).next().unwrap_or("").to_owned();
                    functions.extend(current.replace((file.clone(), name, String::new())));
                } else if let Some((_, _, body)) = current.as_mut().filter(|_| !trimmed.starts_with("//")) {
                    body.push_str(trimmed);
                }
            }
            functions.extend(current);
        }
        functions
    }

    fn temp_db() -> String {
        let path = crate::test_support::temp_test_path("ledgera-write-unit", "db");
        let path = path.to_string_lossy().into_owned();
        crate::initialize_database(&path).unwrap();
        path
    }

    #[test]
    fn only_committed_changes_advance_the_revision() {
        let db = temp_db();
        let add_goal = |tx: &mut WriteTx<'_>| {
            tx.execute(
                "INSERT INTO goals (title, target_amount_minor, currency, created_at, note) VALUES ('x', 100, 'KZT', '2026-01-01', '')",
                [],
            )
            .map(|_| ())
            .map_err(sqlite_err)
        };
        let start = crate::ledger_revision(&db);
        write(&db, |tx| add_goal(tx)).map(|_| ()).unwrap();
        assert_eq!(crate::ledger_revision(&db), start + 1);

        let failed = write(&db, |tx| {
            add_goal(tx)?;
            Err::<(), _>("stop".to_owned())
        });
        assert!(failed.is_err());
        write(&db, |tx| {
            tx.execute("DELETE FROM goals WHERE id = 999", [])
                .map(|_| ())
                .map_err(sqlite_err)
        })
        .map(|_| ())
        .unwrap();
        assert_eq!(crate::ledger_revision(&db), start + 1);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn failed_body_rolls_back() {
        let db = temp_db();
        let result: StorageResult<()> = write(&db, |tx| {
            tx.execute(
                "INSERT INTO goals (title, target_amount_minor, currency, created_at, note) VALUES ('x', 100, 'KZT', '2026-01-01', '')",
                [],
            )
            .map_err(sqlite_err)?;
            Err("stop".to_owned())
        })
        .map(|committed| committed.value);
        assert_eq!(result, Err("stop".to_owned()));
        let count: i64 = open_sqlite_connection(&db)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM goals", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn a_write_waits_while_the_ledger_is_put_back() {
        let db = temp_db();
        let add = |name: &str| {
            write(&db, |tx| {
                tx.execute("INSERT INTO tags (name, color) VALUES (?1, '#112233')", [name])
                    .map(|_| ())
                    .map_err(sqlite_err)
            })
            .map(|_| ())
        };
        let before = crate::LedgerBefore::keep(&db).unwrap();
        add("gone").unwrap();
        std::thread::scope(|scope| {
            let held = hold_ledger_writes();
            // Its own are not held back.
            add("gone too").unwrap();
            let typed = scope.spawn(|| add("typed"));
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(!typed.is_finished());
            before.put_back().unwrap();
            drop(held);
            typed.join().unwrap().unwrap();
        });
        assert_eq!(crate::tag_names(&db).unwrap(), ["typed"]);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn id_maps_resolve_unmoved_ids_to_themselves() {
        let ids = IdMaps::default();
        assert_eq!(ids.resolve(IdSequence::Records, 7), 7);
    }
}
