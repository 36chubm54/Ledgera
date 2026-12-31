//! Turning a ledger into an encrypted one and back, and putting a locked one
//! aside.
//!
//! The ledger is written anew into a file beside it, the new file is checked,
//! and only then takes the place of the old one in a single rename. Until that
//! moment a failure of any kind leaves the ledger as it was.
//!
//! The caller stops sync, rate refreshes and everything else that writes: a
//! change made between the copy and the rename would be lost.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ledgera_engine_vault::key_file::path_for as key_path;

#[cfg(not(feature = "encryption"))]
use crate::StorageResult;
use crate::connection_pool::storage_release_ledger;
use crate::ledger_access::{LedgerFileState, forget_key, ledger_file_state};
use crate::{BackupError, import_backup, initialize_database};

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn io_err(doing: &str, error: &io::Error) -> String {
    format!("{doing} failed: {}", error.kind())
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A ledger being converted: plain while encryption is turned off.
const CONVERTING: &str = ".converting";
/// The plain ledger a backup is restored into, before it takes the place of a locked one.
const RESTORED: &str = ".restored";

/// Delete what a conversion or a restore that was cut short left beside the
/// ledger: it may be a readable copy of an encrypted one. The ledger itself is
/// whole without it. A replacement cut short after the locked ledger was set
/// aside is finished instead. Not while either of them runs.
pub fn remove_unfinished_copies(db_path: &str) -> Result<(), String> {
    if ledger_file_state(db_path)? == LedgerFileState::Missing {
        finish_replacement(Path::new(db_path))
            .map_err(|error| io_err("putting the restored ledger in place", &error))?;
    }
    let mut result = Ok(());
    for copy in [CONVERTING, RESTORED] {
        for companion in ["", "-journal", "-wal", "-shm"] {
            let path = beside(Path::new(db_path), &format!("{copy}{companion}"));
            if let Err(error) = remove_if_there(&path) {
                result = Err(io_err("removing an unfinished copy", &error));
            }
        }
    }
    result
}

/// The restored ledger is ready before the locked one leaves its place, so
/// with nothing there it is the ledger. What still lies beside it belongs to the
/// locked one, which has its own copies.
fn finish_replacement(ledger: &Path) -> io::Result<()> {
    let restored = beside(ledger, RESTORED);
    if !restored.exists() {
        return Ok(());
    }
    remove_if_there(&beside(ledger, "-journal"))?;
    remove_if_there(&key_path(ledger))?;
    fs::rename(&restored, ledger)
}

/// The locked ledger back in its place, after the new one did not get there.
fn take_back(ledger: &Path, aside: &Path) -> io::Result<()> {
    match fs::copy(beside(aside, "-journal"), beside(ledger, "-journal")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::rename(aside, ledger)
}

/// Put a locked ledger and its key file aside, under names that still belong
/// together, and leave the place free for a new ledger. With `backup` the new
/// ledger is restored from it first, so a backup that cannot be read changes
/// nothing; `secret` is what opens a protected one. Returns where the locked
/// ledger is now.
pub fn replace_locked_ledger(
    db_path: &str,
    backup: Option<&str>,
    secret: Option<&str>,
) -> Result<PathBuf, BackupError> {
    if ledger_file_state(db_path)? != LedgerFileState::Encrypted {
        return Err("the ledger is not locked".to_owned().into());
    }
    let ledger = Path::new(db_path);
    let restored = beside(ledger, RESTORED);
    remove_if_there(&restored).map_err(|error| io_err("removing an old file", &error))?;
    if let Some(backup) = backup {
        let target = restored
            .to_str()
            .ok_or_else(|| "the path is not valid text".to_owned())?;
        let result = initialize_database(target)
            .map_err(BackupError::from)
            .and_then(|()| import_backup(target, backup, secret))
            .map(|_| ());
        storage_release_ledger(target);
        if let Err(error) = result {
            let _ = fs::remove_file(&restored);
            return Err(error);
        }
    }
    storage_release_ledger(db_path);
    let aside = free_name(ledger);
    let key = key_path(ledger);
    // The journal of a write that was cut short: the ledger needs it to become whole again, and
    // the new ledger in its place must not take it for its own.
    let journal = beside(ledger, "-journal");
    let companions = [
        (key.clone(), key_path(&aside)),
        (journal.clone(), beside(&aside, "-journal")),
    ];
    let give_up = || {
        for (_, copy) in &companions {
            let _ = fs::remove_file(copy);
        }
        let _ = fs::remove_file(&restored);
    };
    // Copied, not moved: at no moment is the ledger without them.
    for (from, to) in &companions {
        match fs::copy(from, to) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                give_up();
                return Err(io_err("setting the key file aside", &error).into());
            }
            _ => {}
        }
    }
    let failed = |error: &io::Error| Err(io_err("setting the ledger aside", error).into());
    if let Err(error) = fs::rename(ledger, &aside) {
        give_up();
        return failed(&error);
    }
    let placed = remove_if_there(&journal).and_then(|()| match backup {
        Some(_) => fs::rename(&restored, ledger),
        None => Ok(()),
    });
    if let Err(error) = placed {
        // The disk may refuse this too. Then the locked ledger stays aside with all that belongs
        // to it, and the next start finishes the replacement.
        if take_back(ledger, &aside).is_ok() {
            give_up();
        }
        return failed(&error);
    }
    let _ = fs::remove_file(&key);
    forget_key(ledger);
    Ok(aside)
}

fn free_name(ledger: &Path) -> PathBuf {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    (now..)
        .map(|stamp| beside(ledger, &format!(".locked-{stamp}")))
        .find(|path| !path.exists())
        .expect("an endless range has a free name")
}

#[cfg(feature = "encryption")]
pub(crate) use convert::protect_rolled_back;
#[cfg(feature = "encryption")]
pub use convert::{change_ledger_key, decrypt_ledger, encrypt_ledger};

/// Without encryption there is no key to protect them with.
#[cfg(not(feature = "encryption"))]
pub(crate) fn protect_rolled_back(_db_path: &str) -> StorageResult<usize> {
    Ok(0)
}

#[cfg(feature = "encryption")]
mod convert {
    use super::*;
    use crate::ledger_access::{key_of, open_existing, open_ledger, open_with, remember_key};
    use crate::{StorageResult, sqlite_err};
    use ledgera_engine_vault::{KeyFile, SecretKey, VaultError};
    use rusqlite::{Connection, OpenFlags};
    use std::fs::File;
    use std::time::Duration;
    use zeroize::Zeroizing;

    /// Encrypt a plain ledger with `key`. The caller has put the key into the
    /// system's password store; `key_file` is its copy for the recovery key.
    /// The ledger is unlocked afterwards.
    pub fn encrypt_ledger(db_path: &str, key: &SecretKey, key_file: &KeyFile) -> StorageResult<()> {
        if ledger_file_state(db_path)? != LedgerFileState::Plain {
            return Err("only a plain ledger can be encrypted".to_owned());
        }
        let ledger = Path::new(db_path);
        // First: an encrypted ledger without a key file is lost with the password store.
        key_file.write(ledger).map_err(|error| error.to_string())?;
        rewrite(ledger, Some(key)).inspect_err(|_| {
            let _ = fs::remove_file(key_path(ledger));
        })?;
        remember_key(ledger, key);
        Ok(())
    }

    /// Encrypt an unlocked ledger anew: the old key and the old recovery key open
    /// neither it nor any copy made from now on.
    pub fn change_ledger_key(
        db_path: &str,
        key: &SecretKey,
        key_file: &KeyFile,
    ) -> StorageResult<()> {
        if ledger_file_state(db_path)? != LedgerFileState::Encrypted {
            return Err("the ledger is not encrypted".to_owned());
        }
        let ledger = Path::new(db_path);
        let text = |error: VaultError| error.to_string();
        let old = match KeyFile::read(ledger) {
            Err(VaultError::Damaged) => None,
            read => read.map_err(text)?,
        };
        // Whichever of the two ledgers is in place after a crash, the file has its keys.
        key_file
            .replacing(old.clone())
            .write(ledger)
            .map_err(text)?;
        rewrite(ledger, Some(key)).inspect_err(|_| {
            let _ = match &old {
                Some(old) => old.write(ledger).is_ok(),
                None => fs::remove_file(key_path(ledger)).is_ok(),
            };
        })?;
        remember_key(ledger, key);
        // With the old keys still in it the file works as well.
        let _ = key_file.write(ledger);
        Ok(())
    }

    /// Make an unlocked ledger plain again and drop its key file.
    pub fn decrypt_ledger(db_path: &str) -> StorageResult<()> {
        let ledger = Path::new(db_path);
        if ledger_file_state(db_path)? != LedgerFileState::Encrypted {
            return Err("the ledger is not encrypted".to_owned());
        }
        rewrite(ledger, None)?;
        forget_key(ledger);
        // A key file left behind opens nothing: the ledger is plain already.
        let _ = remove_if_there(&key_path(ledger));
        Ok(())
    }

    /// What an update that was taken back left beside an unlocked encrypted
    /// ledger (`updater::install`, `restore`): the ledger of the failed version,
    /// which may have entries found nowhere else, is encrypted with the same
    /// keys and gets a key file of its own. Returns how many are still readable.
    pub(crate) fn protect_rolled_back(db_path: &str) -> StorageResult<usize> {
        let ledger = Path::new(db_path);
        // The copy of a copy: the updater was stopped before it took its place.
        let mut left = usize::from(remove_if_there(&beside(ledger, ".restoring")).is_err());
        let prefix = beside(ledger, ".from-update-");
        let prefix = prefix.file_name().unwrap_or_default().to_string_lossy();
        let folder = match ledger.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        let entries =
            fs::read_dir(folder).map_err(|error| io_err("reading the ledger folder", &error))?;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // Its companions: `-wal`, `.key` and the like. The id has no dot, and ends in a digit.
            let id = name.strip_prefix(&*prefix);
            if id.is_some_and(|id| id.ends_with(|last: char| last.is_ascii_digit()))
                && encrypt_like(ledger, &entry.path()).is_err()
            {
                left += 1;
            }
        }
        Ok(left)
    }

    fn encrypt_like(ledger: &Path, aside: &Path) -> StorageResult<()> {
        let path = aside.to_str().ok_or("the path is not valid text")?;
        if ledger_file_state(path)? == LedgerFileState::Encrypted {
            return Ok(());
        }
        let key = key_of(ledger).ok_or("the ledger is locked")?;
        let key_file = KeyFile::read(ledger)
            .map_err(|error| error.to_string())?
            .ok_or("there is no key file")?;
        encrypt_ledger(path, &key, &key_file)?;
        storage_release_ledger(path);
        forget_key(aside);
        // Already part of the new file.
        for companion in ["-journal", "-wal", "-shm"] {
            remove_if_there(&beside(aside, companion))
                .map_err(|error| io_err("removing a journal", &error))?;
        }
        Ok(())
    }

    fn rewrite(ledger: &Path, key: Option<&SecretKey>) -> StorageResult<()> {
        let fresh = beside(ledger, CONVERTING);
        remove_if_there(&fresh).map_err(|error| io_err("removing an old file", &error))?;
        let db_path = ledger.to_str().ok_or("the path is not valid text")?;
        storage_release_ledger(db_path);
        let result = write_copy(ledger, &fresh, key)
            .and_then(|()| check_copy(ledger, &fresh, key))
            .and_then(|()| {
                File::options()
                    .write(true)
                    .open(&fresh)
                    .and_then(|file| file.sync_all())
                    .and_then(|()| fs::rename(&fresh, ledger))
                    .map_err(|error| io_err("putting the new ledger in place", &error))
            });
        if result.is_err() {
            let _ = fs::remove_file(&fresh);
        }
        result
    }

    fn write_copy(ledger: &Path, fresh: &Path, key: Option<&SecretKey>) -> StorageResult<()> {
        // May create files: SQLite opens the attached one with the same rights.
        let conn = open_ledger(ledger).map_err(sqlite_err)?;
        conn.busy_timeout(Duration::from_secs(10))
            .map_err(sqlite_err)?;
        let version = number(&conn, "PRAGMA user_version")?;
        // An empty key means a plain file.
        let raw_key = Zeroizing::new(
            key.map_or_else(String::new, |key| format!("x'{}'", key.to_hex().as_str())),
        );
        let fresh = fresh.to_str().ok_or("the path is not valid text")?;
        conn.execute(
            "ATTACH DATABASE ?1 AS fresh KEY ?2",
            [fresh, raw_key.as_str()],
        )
        .map_err(sqlite_err)?;
        conn.execute_batch("BEGIN IMMEDIATE").map_err(sqlite_err)?;
        conn.query_row("SELECT sqlcipher_export('fresh')", [], |_| Ok(()))
            .map_err(sqlite_err)?;
        conn.execute_batch(&format!(
            "PRAGMA fresh.user_version = {version}; COMMIT; DETACH DATABASE fresh;"
        ))
        .map_err(sqlite_err)
    }

    fn check_copy(ledger: &Path, fresh: &Path, key: Option<&SecretKey>) -> StorageResult<()> {
        let old = open_existing(ledger).map_err(sqlite_err)?;
        let new = open_with(fresh, key, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sqlite_err)?;
        let verdict: String = new
            .query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))
            .map_err(sqlite_err)?;
        let version = "PRAGMA user_version";
        let same = verdict == "ok"
            && number(&old, version)? == number(&new, version)?
            && contents(&old)? == contents(&new)?;
        if same {
            Ok(())
        } else {
            Err("the new ledger is not the same as the old one".to_owned())
        }
    }

    fn number(conn: &Connection, sql: &str) -> StorageResult<i64> {
        conn.query_row(sql, [], |row| row.get(0))
            .map_err(sqlite_err)
    }

    /// Everything in the schema, and how many rows each table has.
    fn contents(conn: &Connection) -> StorageResult<Vec<(String, String, String, i64)>> {
        let mut statement = conn
            .prepare("SELECT type, name, COALESCE(sql, '') FROM sqlite_master ORDER BY type, name")
            .map_err(sqlite_err)?;
        let parts = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .and_then(Iterator::collect::<rusqlite::Result<Vec<(String, String, String)>>>)
            .map_err(sqlite_err)?;
        parts
            .into_iter()
            .map(|(kind, name, sql)| {
                let rows = if kind == "table" {
                    let table = name.replace('"', "\"\"");
                    number(conn, &format!("SELECT COUNT(*) FROM \"{table}\""))?
                } else {
                    0
                };
                Ok((kind, name, sql, rows))
            })
            .collect()
    }
}

#[cfg(all(test, feature = "encryption"))]
mod tests {
    use super::*;
    use crate::ledger_access::{lock_ledger, open_ledger, unlock_ledger};
    use crate::{
        LedgerBefore, copy_ledger, export_full_backup_json, export_protected_backup, initial_setup_pending,
        protect_automatic_backups,
    };
    use ledgera_engine_vault::{KeyFile, SecretKey, recovery};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("ledgera-encrypt-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        /// A plain ledger whose wallet has the name `Savings`.
        fn ledger(&self) -> String {
            let path = self.0.join("ledgera.db").to_str().unwrap().to_owned();
            initialize_database(&path).unwrap();
            open_ledger(&path)
                .unwrap()
                .execute("UPDATE wallets SET name = 'Savings'", [])
                .unwrap();
            storage_release_ledger(&path);
            path
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn wallet(path: &str) -> rusqlite::Result<String> {
        open_ledger(path)?.query_row("SELECT name FROM wallets", [], |row| row.get(0))
    }

    /// The key, its recovery key, and the ledger encrypted with it.
    fn encrypted(path: &str) -> (SecretKey, String) {
        let key = SecretKey::random();
        let recovery_key = recovery::generate();
        let (file, _) = KeyFile::first(&key, &recovery_key, true).unwrap();
        encrypt_ledger(path, &key, &file).unwrap();
        (key, recovery_key)
    }

    #[test]
    fn an_encrypted_ledger_opens_only_with_its_key() {
        let folder = Folder::new("round");
        let path = folder.ledger();
        let (key, recovery_key) = encrypted(&path);
        assert_eq!(folder.files(), ["ledgera.db", "ledgera.db.key"]);
        assert_eq!(ledger_file_state(&path), Ok(LedgerFileState::Encrypted));
        let raw = fs::read(&path).unwrap();
        assert!(!raw.windows(7).any(|part| part == b"Savings"));
        assert_eq!(wallet(&path).unwrap(), "Savings");
        initialize_database(&path).unwrap();

        lock_ledger(&path);
        assert!(wallet(&path).is_err());
        assert!(initialize_database(&path).is_err());
        assert_eq!(unlock_ledger(&path, &SecretKey::random()), Ok(false));
        assert!(wallet(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), raw);

        // The password store lost the key: the recovery key has it.
        let file = KeyFile::read(Path::new(&path)).unwrap().unwrap();
        let recovered = file.open(&recovery_key, true).unwrap().ledger;
        assert_eq!(recovered, key);
        assert_eq!(unlock_ledger(&path, &recovered), Ok(true));
        assert_eq!(wallet(&path).unwrap(), "Savings");

        decrypt_ledger(&path).unwrap();
        assert_eq!(folder.files(), ["ledgera.db"]);
        assert_eq!(ledger_file_state(&path), Ok(LedgerFileState::Plain));
        assert_eq!(wallet(&path).unwrap(), "Savings");
    }

    #[test]
    fn the_ledger_an_update_left_beside_is_encrypted_and_opens_on_its_own() {
        let folder = Folder::new("rolled-back");
        let path = folder.ledger();
        let aside = format!("{path}.from-update-7-123");
        copy_ledger(&path, Path::new(&aside)).unwrap();
        fs::copy(&path, format!("{path}.restoring")).unwrap();
        let key_aside = format!("{path}.key.from-update-7-123");
        fs::write(&key_aside, "a key file").unwrap();
        // Ends in the middle of a write: the entry is in the journal only.
        let writer = open_ledger(&aside).unwrap();
        writer
            .execute_batch("PRAGMA journal_mode = WAL; UPDATE wallets SET name = 'Entered later';")
            .unwrap();
        let wal = fs::read(format!("{aside}-wal")).unwrap();
        let main = fs::read(&aside).unwrap();
        drop(writer);
        fs::write(&aside, main).unwrap();
        fs::write(format!("{aside}-wal"), wal).unwrap();

        let (_, recovery_key) = encrypted(&path);
        assert_eq!(protect_automatic_backups(&path), Ok(0));
        assert_eq!(
            folder.files(),
            [
                "ledgera.db",
                "ledgera.db.from-update-7-123",
                "ledgera.db.from-update-7-123.key",
                "ledgera.db.key",
                "ledgera.db.key.from-update-7-123",
            ]
        );
        assert_eq!(ledger_file_state(&aside), Ok(LedgerFileState::Encrypted));
        assert!(wallet(&aside).is_err(), "nothing keeps it unlocked");
        let file = KeyFile::read(Path::new(&aside)).unwrap().unwrap();
        let own = file.open(&recovery_key, true).unwrap().ledger;
        assert_eq!(unlock_ledger(&aside, &own), Ok(true));
        assert_eq!(wallet(&aside).unwrap(), "Entered later");
        storage_release_ledger(&aside);
        assert_eq!(protect_automatic_backups(&path), Ok(0));

        // One that cannot be converted is reported and stays.
        let broken = format!("{path}.from-update-8-1");
        fs::write(&broken, "SQLite format 3\0 and nothing more").unwrap();
        assert_eq!(protect_automatic_backups(&path), Ok(1));
        assert!(Path::new(&broken).exists());
    }

    #[test]
    fn a_new_key_leaves_the_old_ones_useless_and_a_crash_leaves_one_that_fits() {
        let folder = Folder::new("rekey");
        let path = folder.ledger();
        let ledger = Path::new(&path);
        let (old_key, old_recovery) = encrypted(&path);
        let old_ledger = fs::read(ledger).unwrap();
        let key = SecretKey::random();
        let recovery_key = recovery::generate();
        let (file, _) = KeyFile::first(&key, &recovery_key, true).unwrap();
        let fits = |typed: &str| {
            let file = KeyFile::read(ledger).unwrap().unwrap();
            file.candidates()
                .filter_map(|file| file.open(typed, true).ok())
                .any(|opened| unlock_ledger(&path, &opened.ledger) == Ok(true))
        };

        // It fails before anything is replaced.
        let taken = beside(ledger, ".converting");
        fs::create_dir(&taken).unwrap();
        assert!(change_ledger_key(&path, &key, &file).is_err());
        fs::remove_dir(&taken).unwrap();
        assert_eq!(
            KeyFile::read(ledger).unwrap().unwrap().candidates().count(),
            1
        );
        lock_ledger(&path);
        assert!(!fits(&recovery_key));
        assert!(fits(&old_recovery));

        change_ledger_key(&path, &key, &file).unwrap();
        assert_eq!(wallet(&path).unwrap(), "Savings");
        assert_eq!(folder.files(), ["ledgera.db", "ledgera.db.key"]);
        assert_eq!(KeyFile::read(ledger), Ok(Some(file.clone())));
        lock_ledger(&path);
        assert_eq!(unlock_ledger(&path, &old_key), Ok(false));
        assert!(!fits(&old_recovery));
        assert!(fits(&recovery_key));

        // It ended between the two files: with the new ledger in place, or still the old one.
        let (old_file, _) = KeyFile::first(&old_key, &old_recovery, true).unwrap();
        file.replacing(Some(old_file)).write(ledger).unwrap();
        lock_ledger(&path);
        assert!(fits(&recovery_key));
        lock_ledger(&path);
        fs::write(ledger, old_ledger).unwrap();
        assert!(!fits(&recovery_key));
        assert!(fits(&old_recovery));
        assert_eq!(wallet(&path).unwrap(), "Savings");
    }

    #[test]
    fn a_crash_on_the_way_leaves_a_ledger_that_opens_and_a_second_try_works() {
        let folder = Folder::new("crash");
        let path = folder.ledger();
        let ledger = Path::new(&path);
        // The program ended after writing the key file and a part of the new ledger.
        let (dead, _) = KeyFile::first(&SecretKey::random(), &recovery::generate(), true).unwrap();
        dead.write(ledger).unwrap();
        fs::write(beside(ledger, ".converting"), vec![7_u8; 9000]).unwrap();
        assert_eq!(ledger_file_state(&path), Ok(LedgerFileState::Plain));
        assert_eq!(wallet(&path).unwrap(), "Savings");

        let (key, _) = encrypted(&path);
        assert_eq!(folder.files(), ["ledgera.db", "ledgera.db.key"]);
        assert_ne!(KeyFile::read(ledger).unwrap().unwrap(), dead);
        // It ended right after the rename, before anything was kept in memory.
        lock_ledger(&path);
        assert_eq!(unlock_ledger(&path, &key), Ok(true));
        assert_eq!(wallet(&path).unwrap(), "Savings");
    }

    #[test]
    fn what_a_crash_left_readable_is_removed() {
        let folder = Folder::new("leftovers");
        let path = folder.ledger();
        let ledger = Path::new(&path);
        let plain = fs::read(ledger).unwrap();
        encrypted(&path);
        for left in [".converting", ".converting-journal", ".restored"] {
            fs::write(beside(ledger, left), &plain).unwrap();
        }
        // Another profile's or the person's own file is not ours to delete.
        fs::write(folder.0.join("other.db.converting"), "x").unwrap();
        remove_unfinished_copies(&path).unwrap();
        assert_eq!(
            folder.files(),
            ["ledgera.db", "ledgera.db.key", "other.db.converting"]
        );
        assert_eq!(wallet(&path).unwrap(), "Savings");
        remove_unfinished_copies(&path).unwrap();
    }

    #[test]
    fn a_replacement_cut_short_is_finished_at_the_next_start() {
        let folder = Folder::new("cut-short");
        let path = folder.ledger();
        let ledger = Path::new(&path);
        let restored = fs::read(ledger).unwrap();
        encrypted(&path);
        // Ended right after the locked ledger left its place.
        fs::write(beside(ledger, "-journal"), "of the locked one").unwrap();
        fs::write(beside(ledger, RESTORED), restored).unwrap();
        let aside = beside(ledger, ".locked-1");
        fs::copy(key_path(ledger), key_path(&aside)).unwrap();
        fs::copy(beside(ledger, "-journal"), beside(&aside, "-journal")).unwrap();
        fs::rename(ledger, &aside).unwrap();
        lock_ledger(&path);

        remove_unfinished_copies(&path).unwrap();
        assert_eq!(wallet(&path).unwrap(), "Savings");
        storage_release_ledger(&path);
        assert_eq!(
            folder.files(),
            [
                "ledgera.db",
                "ledgera.db.locked-1",
                "ledgera.db.locked-1-journal",
                "ledgera.db.locked-1.key",
            ]
        );
    }

    #[test]
    fn a_locked_ledger_goes_back_with_its_journal_or_not_at_all() {
        let folder = Folder::new("take-back");
        let ledger = folder.0.join("ledgera.db");
        let aside = beside(&ledger, ".locked-1");
        fs::write(&aside, "locked").unwrap();
        fs::write(beside(&aside, "-journal"), "journal").unwrap();
        // The disk refuses: here, because something is in the way of the journal.
        let journal = beside(&ledger, "-journal");
        fs::create_dir(&journal).unwrap();
        assert!(take_back(&ledger, &aside).is_err());
        assert!(aside.exists() && !ledger.exists());
        fs::remove_dir(&journal).unwrap();
        take_back(&ledger, &aside).unwrap();
        assert_eq!(fs::read(&ledger).unwrap(), b"locked");
        assert_eq!(fs::read(&journal).unwrap(), b"journal");
    }

    #[test]
    fn a_failed_conversion_changes_nothing() {
        let folder = Folder::new("failed");
        let path = folder.ledger();
        // The place of the new ledger is taken by something that cannot be removed as a file.
        let taken = beside(Path::new(&path), ".converting");
        fs::create_dir(&taken).unwrap();
        let before = fs::read(&path).unwrap();
        let key = SecretKey::random();
        let (file, _) = KeyFile::first(&key, &recovery::generate(), true).unwrap();
        assert!(encrypt_ledger(&path, &key, &file).is_err());
        assert_eq!(folder.files(), ["ledgera.db", "ledgera.db.converting"]);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(wallet(&path).unwrap(), "Savings");
        fs::remove_dir(&taken).unwrap();
        encrypted(&path);
        // Twice is refused, and does not touch the key file.
        let kept = KeyFile::read(Path::new(&path)).unwrap();
        assert!(encrypt_ledger(&path, &key, &file).is_err());
        assert_eq!(KeyFile::read(Path::new(&path)).unwrap(), kept);
    }

    #[test]
    fn the_schema_and_every_row_survive_with_sync_on() {
        let folder = Folder::new("sync");
        let path = folder.ledger();
        let mut conn = open_ledger(&path).unwrap();
        crate::sync_metadata::ensure_sync_metadata(&mut conn).unwrap();
        conn.execute("UPDATE wallets SET name = 'Synced'", [])
            .unwrap();
        let dump = |conn: &rusqlite::Connection| -> Vec<String> {
            conn.prepare("SELECT type || name || COALESCE(sql, '') FROM sqlite_master ORDER BY 1")
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        let before = dump(&conn);
        assert!(before.iter().any(|part| part.starts_with("trigger")));
        drop(conn);
        encrypted(&path);
        assert_eq!(dump(&open_ledger(&path).unwrap()), before);
        assert_eq!(wallet(&path).unwrap(), "Synced");
    }

    #[test]
    fn a_step_is_taken_back_with_the_same_key() {
        let folder = Folder::new("before");
        let path = folder.ledger();
        encrypted(&path);
        let files = folder.files();
        let before = LedgerBefore::keep(&path).unwrap();
        let copy = format!("{path}.before-join");
        assert_eq!(ledger_file_state(&copy), Ok(LedgerFileState::Encrypted));
        // A screen keeps its connection meanwhile.
        let screen = open_ledger(&path).unwrap();
        screen
            .execute("UPDATE wallets SET name = 'Other'", [])
            .unwrap();
        before.put_back().unwrap();
        assert_eq!(wallet(&path).unwrap(), "Savings");
        let seen: String = screen
            .query_row("SELECT name FROM wallets", [], |row| row.get(0))
            .unwrap();
        assert_eq!(seen, "Savings");
        assert_eq!(ledger_file_state(&path), Ok(LedgerFileState::Encrypted));
        drop(screen);
        assert_eq!(folder.files(), files);
    }

    #[test]
    fn a_copy_before_an_update_has_the_same_key() {
        let folder = Folder::new("copy");
        let path = folder.ledger();
        let (key, _) = encrypted(&path);
        let copy = folder.0.join("copy.db");
        copy_ledger(&path, &copy).unwrap();
        let copy = copy.to_str().unwrap();
        assert_eq!(ledger_file_state(copy), Ok(LedgerFileState::Encrypted));
        assert!(wallet(copy).is_err());
        assert_eq!(unlock_ledger(copy, &key), Ok(true));
        assert_eq!(wallet(copy).unwrap(), "Savings");

        lock_ledger(&path);
        let refused = folder.0.join("refused.db");
        assert!(copy_ledger(&path, &refused).is_err());
        assert!(!refused.exists());
    }

    #[test]
    fn a_locked_ledger_is_put_aside_whole() {
        let folder = Folder::new("aside");
        let path = folder.ledger();
        let backup = folder.0.join("backup.json").to_str().unwrap().to_owned();
        export_full_backup_json(&path, &backup).unwrap();
        let protected = folder.0.join("backup.ledgera").to_str().unwrap().to_owned();
        export_protected_backup(&path, &protected, Some("long enough")).unwrap();
        assert!(
            replace_locked_ledger(&path, None, None).is_err(),
            "it is plain"
        );
        let (_, recovery_key) = encrypted(&path);
        lock_ledger(&path);

        // A backup that cannot be read changes nothing.
        let before = folder.files();
        let broken = folder.0.join("ledgera.db.key").to_str().unwrap().to_owned();
        assert!(replace_locked_ledger(&path, Some(&broken), None).is_err());
        for (secret, error) in [
            (None, BackupError::Locked),
            (Some("something else"), BackupError::WrongKey),
        ] {
            assert_eq!(
                replace_locked_ledger(&path, Some(&protected), secret),
                Err(error)
            );
        }
        assert_eq!(folder.files(), before);

        let aside = replace_locked_ledger(&path, Some(&protected), Some("long enough")).unwrap();
        assert_eq!(ledger_file_state(&path), Ok(LedgerFileState::Plain));
        assert_eq!(wallet(&path).unwrap(), "Savings");
        assert!(!key_path(Path::new(&path)).exists());
        let key = KeyFile::read(&aside)
            .unwrap()
            .unwrap()
            .open(&recovery_key, true)
            .unwrap()
            .ledger;
        let aside = aside.to_str().unwrap();
        assert_eq!(unlock_ledger(aside, &key), Ok(true));
        assert_eq!(wallet(aside).unwrap(), "Savings");
        storage_release_ledger(aside);

        // Without a backup the place is free, and a new ledger asks for its setup.
        encrypted(&path);
        lock_ledger(&path);
        // What a write cut short by a power failure leaves behind.
        let journal = |ledger: &Path| beside(ledger, "-journal");
        fs::write(journal(Path::new(&path)), b"unfinished").unwrap();
        let second = replace_locked_ledger(&path, None, None).unwrap();
        assert_eq!(fs::read(journal(&second)).unwrap(), b"unfinished");
        assert!(!journal(Path::new(&path)).exists());
        assert_ne!(second.to_str().unwrap(), aside);
        assert_eq!(ledger_file_state(&path), Ok(LedgerFileState::Missing));
        initialize_database(&path).unwrap();
        assert_eq!(initial_setup_pending(&path), Ok(true));
    }
}
