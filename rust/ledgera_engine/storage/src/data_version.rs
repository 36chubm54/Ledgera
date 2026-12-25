//! The version of the ledger file and copies of it made before an update.
//!
//! The number lives in SQLite's `user_version`; files written before it was
//! introduced have 0. Raise [`LEDGER_VERSION`] when an older build could no
//! longer read the ledger correctly or would damage it, not for every added
//! column: a build refuses a ledger with a higher number than its own.

use crate::ledger_access::{key_of, open_existing, open_with};
use crate::{StorageResult, sqlite_err};
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::Path;
use std::time::Duration;

pub const LEDGER_VERSION: i64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerCompatibility {
    /// This build can open it, or there is no file yet.
    Supported,
    /// Written by a newer build; opening it could damage it.
    TooNew,
}

/// Look at the file without changing it.
pub fn ledger_compatibility(db_path: &str) -> StorageResult<LedgerCompatibility> {
    if !Path::new(db_path).exists() {
        return Ok(LedgerCompatibility::Supported);
    }
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    compatibility_of(&conn)
}

fn compatibility_of(conn: &Connection) -> StorageResult<LedgerCompatibility> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(sqlite_err)?;
    Ok(if version > LEDGER_VERSION {
        LedgerCompatibility::TooNew
    } else {
        LedgerCompatibility::Supported
    })
}

pub(crate) fn refuse_newer(conn: &Connection) -> StorageResult<()> {
    match compatibility_of(conn)? {
        LedgerCompatibility::Supported => Ok(()),
        LedgerCompatibility::TooNew => {
            Err("the ledger was written by a newer version of Ledgera".to_owned())
        }
    }
}

pub(crate) fn mark_current(conn: &Connection) -> StorageResult<()> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(sqlite_err)?;
    if version < LEDGER_VERSION {
        conn.pragma_update(None, "user_version", LEDGER_VERSION)
            .map_err(sqlite_err)?;
    }
    Ok(())
}

/// Copy the ledger to `target` while the app may still be using it, and check
/// the copy. Nothing is left behind when that fails.
pub fn copy_ledger(db_path: &str, target: &Path) -> StorageResult<()> {
    let result = write_checked_copy(db_path, target);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

fn write_checked_copy(db_path: &str, target: &Path) -> StorageResult<()> {
    let ledger = Path::new(db_path);
    let source = open_existing(ledger).map_err(sqlite_err)?;
    source
        .busy_timeout(Duration::from_secs(10))
        .map_err(sqlite_err)?;
    // An encrypted ledger is copied page by page, so the copy has the same key.
    let mut copy = open_with(target, key_of(ledger).as_ref(), OpenFlags::default())
        .map_err(sqlite_err)?;
    Backup::new(&source, &mut copy)
        .and_then(|backup| backup.run_to_completion(4096, Duration::from_millis(5), None))
        .map_err(sqlite_err)?;
    let verdict: String = copy
        .query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))
        .map_err(sqlite_err)?;
    if verdict != "ok" {
        return Err("the ledger copy did not pass the integrity check".to_owned());
    }
    copy.close().map_err(|(_, error)| sqlite_err(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::initialize_database;
    use std::path::PathBuf;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "ledgera-data-version-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn ledger(&self) -> String {
            self.0.join("ledger.db").to_str().unwrap().to_owned()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn version(path: &str) -> i64 {
        Connection::open(path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_ledger_of_a_newer_build_is_refused_untouched() {
        let folder = Folder::new("newer");
        let ledger = folder.ledger();
        assert_eq!(
            ledger_compatibility(&ledger),
            Ok(LedgerCompatibility::Supported)
        );
        assert!(!Path::new(&ledger).exists());
        initialize_database(&ledger).unwrap();
        assert_eq!(version(&ledger), LEDGER_VERSION);

        // Written before the number existed.
        let conn = Connection::open(&ledger).unwrap();
        conn.pragma_update(None, "user_version", 0).unwrap();
        initialize_database(&ledger).unwrap();
        assert_eq!(version(&ledger), LEDGER_VERSION);

        conn.pragma_update(None, "user_version", LEDGER_VERSION + 1)
            .unwrap();
        drop(conn);
        let before = fs::read(&ledger).unwrap();
        assert_eq!(
            ledger_compatibility(&ledger),
            Ok(LedgerCompatibility::TooNew)
        );
        assert!(initialize_database(&ledger).is_err());
        assert_eq!(fs::read(&ledger).unwrap(), before);
    }

    #[test]
    fn a_copy_of_an_open_ledger_holds_everything() {
        let folder = Folder::new("copy");
        let ledger = folder.ledger();
        initialize_database(&ledger).unwrap();
        // An open connection, as in the running app.
        let conn = Connection::open(&ledger).unwrap();
        conn.execute("UPDATE wallets SET name = 'Cash'", [])
            .unwrap();
        let copy = folder.0.join("copy.db");
        copy_ledger(&ledger, &copy).unwrap();
        let name: String = Connection::open(&copy)
            .unwrap()
            .query_row("SELECT name FROM wallets", [], |row| row.get(0))
            .unwrap();
        assert_eq!(name, "Cash");
    }

    #[test]
    fn a_damaged_ledger_gives_no_copy() {
        let folder = Folder::new("damaged");
        let ledger = folder.ledger();
        fs::write(&ledger, vec![7u8; 8192]).unwrap();
        assert!(copy_ledger(&ledger, &folder.0.join("copy.db")).is_err());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }
}
