//! The ledger as it was before a step the person may still take back.

use crate::ledger_access::{key_of, open_with};
use crate::ledger_revision::advance_ledger_revision;
use crate::{StorageResult, open_ledger, sqlite_err};
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SUFFIX: &str = ".before-join";

/// A copy next to the ledger, gone with this value. It is only for taking the
/// step back while the app runs: what must outlive that needs a backup.
#[derive(Debug)]
pub struct LedgerBefore {
    ledger: String,
    copy: PathBuf,
}

impl LedgerBefore {
    pub fn keep(db_path: &str) -> StorageResult<Self> {
        forget_ledger_before(db_path);
        let before = Self {
            ledger: db_path.to_owned(),
            copy: copy_path(db_path),
        };
        let source = open_ledger(db_path).map_err(sqlite_err)?;
        let mut copy = before.open_copy()?;
        // Not waiting for the disk: after a crash the copy is of no use.
        copy.pragma_update(None, "synchronous", "OFF")
            .map_err(sqlite_err)?;
        copy_all(&source, &mut copy)?;
        Ok(before)
    }

    /// The ledger is again what it was, in one transaction.
    pub fn put_back(self) -> StorageResult<()> {
        let mut ledger = open_ledger(&self.ledger).map_err(sqlite_err)?;
        copy_all(&self.open_copy()?, &mut ledger)?;
        advance_ledger_revision(&self.ledger);
        Ok(())
    }

    /// Has the key of the ledger, if that is encrypted.
    fn open_copy(&self) -> StorageResult<Connection> {
        let key = key_of(Path::new(&self.ledger));
        open_with(&self.copy, key.as_ref(), OpenFlags::default()).map_err(sqlite_err)
    }
}

impl Drop for LedgerBefore {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.copy);
    }
}

/// Removes a copy left by an app that was closed in the middle.
pub fn forget_ledger_before(db_path: &str) {
    let _ = fs::remove_file(copy_path(db_path));
}

fn copy_path(db_path: &str) -> PathBuf {
    PathBuf::from(format!("{db_path}{SUFFIX}"))
}

fn copy_all(from: &Connection, to: &mut Connection) -> StorageResult<()> {
    for conn in [from, &*to] {
        conn.busy_timeout(Duration::from_secs(10))
            .map_err(sqlite_err)?;
    }
    Backup::new(from, to)
        .and_then(|backup| backup.run_to_completion(4096, Duration::from_millis(5), None))
        .map_err(sqlite_err)
}
