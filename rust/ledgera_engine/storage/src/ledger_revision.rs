//! Ledger revision: how many times this process has changed a ledger's data.
//!
//! The UI compares the revision it read its numbers at with the current one to
//! know that they are out of date. The write unit advances it for every commit
//! that changed rows, and sync advances it for what it applies from other
//! devices, so nobody else has to report a change. It starts at 0 in every
//! process and is never stored.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::id_moves::{IdMove, IdMoves};

#[derive(Default)]
struct LedgerChanges {
    revision: i64,
    moves: IdMoves,
}

static CHANGES: Mutex<Option<HashMap<String, LedgerChanges>>> = Mutex::new(None);

fn changes() -> MutexGuard<'static, Option<HashMap<String, LedgerChanges>>> {
    CHANGES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The revision of the ledger at `db_path`, 0 while nothing has changed it.
pub fn ledger_revision(db_path: &str) -> i64 {
    changes()
        .as_ref()
        .and_then(|map| map.get(db_path))
        .map_or(0, |ledger| ledger.revision)
}

/// Call after the change is committed: a reader that sees the new revision
/// must also see the new data.
pub fn advance_ledger_revision(db_path: &str) {
    advance_with_moves(db_path, Vec::new());
}

/// [`advance_ledger_revision`] for a change that gave rows other local ids.
pub(crate) fn advance_with_moves(db_path: &str, moves: Vec<IdMove>) {
    let mut changes = changes();
    let ledger = changes
        .get_or_insert_with(HashMap::new)
        .entry(db_path.to_owned())
        .or_default();
    ledger.revision += 1;
    ledger.moves.push(ledger.revision, moves);
}

pub(crate) fn with_moves<T>(db_path: &str, read: impl FnOnce(&IdMoves) -> T) -> T {
    match changes().as_ref().and_then(|map| map.get(db_path)) {
        Some(ledger) => read(&ledger.moves),
        None => read(&IdMoves::default()),
    }
}
