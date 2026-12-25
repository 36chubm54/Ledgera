//! Ledger revision: how many times this process has changed a ledger's data.
//!
//! The UI compares the revision it read its numbers at with the current one to
//! know that they are out of date. The write unit advances it for every commit
//! that changed rows, and sync advances it for what it applies from other
//! devices, so nobody else has to report a change. It starts at 0 in every
//! process and is never stored.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

static REVISIONS: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);

fn revisions() -> MutexGuard<'static, Option<HashMap<String, i64>>> {
    REVISIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The revision of the ledger at `db_path`, 0 while nothing has changed it.
pub fn ledger_revision(db_path: &str) -> i64 {
    revisions()
        .as_ref()
        .and_then(|map| map.get(db_path))
        .copied()
        .unwrap_or(0)
}

/// Call after the change is committed: a reader that sees the new revision
/// must also see the new data.
pub fn advance_ledger_revision(db_path: &str) {
    *revisions()
        .get_or_insert_with(HashMap::new)
        .entry(db_path.to_owned())
        .or_insert(0) += 1;
}
