//! Opening a ledger of the archive: it is shown, and nothing changes it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::ledger_access::set_view_only;
use crate::{
    LedgerCompatibility, StorageResult, automatic_backup_folder, bring_up_to_date, copy_ledger,
    initialize_database, ledger_compatibility, open_sqlite_connection, sqlite_err,
};

/// The one change an archive gets is the schema of this build, without which its
/// screens would not open. The ledger as it was is kept in a copy.
pub fn view_ledger(db_path: &str) -> StorageResult<()> {
    if !Path::new(db_path).is_file() {
        return Err("the ledger is not there".to_owned());
    }
    set_view_only(db_path, false);
    if ledger_compatibility(db_path)? != LedgerCompatibility::Supported {
        return Err("the ledger was written by a newer version of Ledgera".to_owned());
    }
    // One that cannot be brought up to date (no room for the copy, a read-only
    // disk) opens as it is: the screens that can work still do.
    let _ = update_after_copy(db_path);
    set_view_only(db_path, true);
    Ok(())
}

/// Each update of the schema replaces the copy from the one before.
pub(crate) fn copy_before_update(db_path: &str) -> PathBuf {
    automatic_backup_folder(db_path).join("ledgera-archive-before-update.db")
}

fn update_after_copy(db_path: &str) -> StorageResult<()> {
    if !update_due(db_path)? {
        return Ok(());
    }
    let copy = copy_before_update(db_path);
    let partial = copy.with_extension("db.new");
    let failed = |error: std::io::Error| format!("copying the ledger failed: {}", error.kind());
    fs::create_dir_all(automatic_backup_folder(db_path)).map_err(failed)?;
    if partial.exists() {
        fs::remove_file(&partial).map_err(failed)?;
    }
    copy_ledger(db_path, &partial)?;
    fs::rename(&partial, &copy).map_err(failed)?;
    initialize_database(db_path)
}

/// Would this build change the file? Tried in a transaction that is given up.
fn update_due(db_path: &str) -> StorageResult<bool> {
    let conn = open_sqlite_connection(db_path)?;
    let version = |name: &str| {
        conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get::<_, i64>(0))
            .map_err(sqlite_err)
    };
    let state = || {
        Ok::<_, String>((
            version("schema_version")?,
            version("user_version")?,
            conn.total_changes(),
        ))
    };
    conn.execute_batch("BEGIN IMMEDIATE").map_err(sqlite_err)?;
    let changed = state().and_then(|before| {
        bring_up_to_date(&conn, false)?;
        Ok(state()? != before)
    });
    conn.execute_batch("ROLLBACK").map_err(sqlite_err)?;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{VIEW_ONLY, import_backup, lock_ledger, open_ledger, set_base_currency};

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> (Self, String) {
            let path = crate::test_support::temp_test_path("ledgera-view", "d");
            fs::create_dir_all(&path).unwrap();
            let ledger = path.join("ledgera.db").to_str().unwrap().to_owned();
            initialize_database(&ledger).unwrap();
            (Self(path), ledger)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn wallets(ledger: &str) -> i64 {
        open_ledger(ledger)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM wallets", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn nothing_changes_a_ledger_that_is_only_viewed() {
        let (folder, ledger) = Folder::new();
        let backup = folder.0.join("copy.json").to_str().unwrap().to_owned();
        crate::export_full_backup_json(&ledger, &backup).unwrap();
        lock_ledger(&ledger);
        let before = fs::read(&ledger).unwrap();

        view_ledger(&ledger).unwrap();
        assert_eq!(wallets(&ledger), 1);
        assert_eq!(set_base_currency(&ledger, "EUR"), Err(VIEW_ONLY.to_owned()));
        let restored = import_backup(&ledger, &backup, None).unwrap_err();
        assert_eq!(restored.to_string(), VIEW_ONLY);
        // Past the write unit, as sync opens it.
        for change in ["DELETE FROM wallets", "CREATE TABLE extra (x)"] {
            assert!(open_ledger(&ledger).unwrap().execute(change, []).is_err());
        }
        assert!(crate::sync_metadata::ensure_sync_metadata(
            &mut open_ledger(&ledger).unwrap()
        ).is_err());
        // It can still be taken away.
        crate::export_full_backup_json(&ledger, &backup).unwrap();
        copy_ledger(&ledger, &folder.0.join("copy.db")).unwrap();
        assert_eq!(fs::read(&ledger).unwrap(), before);
        assert!(!automatic_backup_folder(&ledger).exists());

        lock_ledger(&ledger);
        set_base_currency(&ledger, "EUR").unwrap();
    }

    #[test]
    fn an_old_ledger_is_copied_before_it_is_brought_up_to_date() {
        let (_folder, ledger) = Folder::new();
        open_ledger(&ledger)
            .unwrap()
            .execute_batch("DROP TABLE distribution_items; PRAGMA user_version = 0;")
            .unwrap();
        let has_table = |path: &str| {
            open_ledger(path)
                .unwrap()
                .prepare("SELECT 1 FROM distribution_items")
                .is_ok()
        };
        view_ledger(&ledger).unwrap();
        assert!(has_table(&ledger));
        let copy = copy_before_update(&ledger);
        assert!(!has_table(copy.to_str().unwrap()));
        let made = fs::metadata(&copy).unwrap().modified().unwrap();
        lock_ledger(&ledger);
        view_ledger(&ledger).unwrap();
        assert_eq!(fs::metadata(&copy).unwrap().modified().unwrap(), made);
        assert!(set_base_currency(&ledger, "EUR").is_err());

        lock_ledger(&ledger);
        assert_eq!(crate::protect_automatic_backups(&ledger), Ok(0));
        assert!(!copy.exists());
    }

    #[test]
    fn a_ledger_that_is_not_there_is_not_made() {
        let path = crate::test_support::temp_test_path("ledgera-view-none", "db");
        assert!(view_ledger(path.to_str().unwrap()).is_err());
        assert!(!path.exists());
    }
}
