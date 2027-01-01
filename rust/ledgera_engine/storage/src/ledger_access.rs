//! The only place that opens a ledger file.
//!
//! The rest of the engine passes the path of the ledger, as it did before
//! encryption; the key of an encrypted one is kept here, in memory, from the
//! moment it is unlocked. Whether a ledger is encrypted is read from the file
//! itself: a plain one starts with SQLite's own header.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use ledgera_engine_vault::SecretKey;
use rusqlite::{Connection, ErrorCode, OpenFlags};

use crate::{StorageResult, sqlite_err};

const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
/// Pages of an encrypted ledger are whole multiples of this.
const CIPHER_PAGE: u64 = 4096;
/// 64 MiB: with SQLite's 2 MiB every screen decrypts the same pages again, and
/// the start becomes several times slower.
const CIPHER_CACHE: &str = "PRAGMA cache_size = -65536;";

static KEYS: Mutex<Vec<(PathBuf, SecretKey)>> = Mutex::new(Vec::new());

/// What every write to a ledger of the archive ends with. The app shows it as it is.
pub const VIEW_ONLY: &str = "This profile is in the archive. It can only be viewed";

/// Ledgers of the archive that are open: nothing may change them.
static VIEW_ONLY_LEDGERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn view_only_ledgers() -> MutexGuard<'static, Vec<PathBuf>> {
    VIEW_ONLY_LEDGERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn keys() -> MutexGuard<'static, Vec<(PathBuf, SecretKey)>> {
    KEYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The same file under one name, whether the path came relative or absolute.
fn name_of(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}

/// The key the ledger was unlocked with in this process.
pub(crate) fn key_of(path: &Path) -> Option<SecretKey> {
    let name = name_of(path);
    keys()
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, key)| key.clone())
}

pub(crate) fn remember_key(path: &Path, key: &SecretKey) {
    forget_key(path);
    keys().push((name_of(path), key.clone()));
}

pub(crate) fn forget_key(path: &Path) {
    let name = name_of(path);
    keys().retain(|(known, _)| *known != name);
}

pub fn is_view_only(path: impl AsRef<Path>) -> bool {
    view_only_ledgers().contains(&name_of(path.as_ref()))
}

/// While it is on, whatever tries to change the ledger fails, on every way in:
/// screens, import, a restored backup, sync. Nothing may use the ledger now.
pub(crate) fn set_view_only(db_path: &str, on: bool) {
    let name = name_of(Path::new(db_path));
    let mut ledgers = view_only_ledgers();
    ledgers.retain(|known| *known != name);
    if on {
        ledgers.push(name);
    }
    drop(ledgers);
    // Idle connections were opened under the rule from before.
    crate::storage_release_ledger(db_path);
}

fn open_guarded(path: &Path, flags: OpenFlags) -> rusqlite::Result<Connection> {
    let conn = open_with(path, key_of(path).as_ref(), flags)?;
    if is_view_only(path) {
        conn.pragma_update(None, "query_only", true)?;
    }
    Ok(conn)
}

/// Open a ledger, or create it when there is no file.
pub fn open_ledger(path: impl AsRef<Path>) -> rusqlite::Result<Connection> {
    open_guarded(path.as_ref(), OpenFlags::default())
}

/// Open a ledger that must be there already.
pub(crate) fn open_existing(path: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    open_guarded(path, flags)
}

pub(crate) fn open_with(
    path: &Path,
    key: Option<&SecretKey>,
    flags: OpenFlags,
) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, flags)?;
    if let Some(key) = key {
        // Before anything that reads the file; the cache size already does, so a wrong
        // key shows here. Plain SQLite ignores the key and fails to read the file, too.
        // Without the log a wrong key would print internals of SQLCipher.
        let statement = zeroize::Zeroizing::new(format!(
            "PRAGMA cipher_log_level = NONE; PRAGMA key = \"x'{}'\"; {CIPHER_CACHE}",
            key.to_hex().as_str()
        ));
        conn.execute_batch(&statement)?;
    }
    Ok(conn)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerFileState {
    /// No file, or an empty one: opening creates a new ledger.
    Missing,
    Plain,
    /// Opens only with its key.
    Encrypted,
    /// Neither: no key will help.
    Damaged,
}

/// Look at the file without opening it as a ledger.
pub fn ledger_file_state(db_path: &str) -> StorageResult<LedgerFileState> {
    let failed = |error: std::io::Error| format!("reading the ledger failed: {}", error.kind());
    let mut file = match File::open(db_path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(LedgerFileState::Missing),
        Err(error) => return Err(failed(error)),
    };
    let size = file.metadata().map_err(failed)?.len();
    if size == 0 {
        return Ok(LedgerFileState::Missing);
    }
    let mut start = [0_u8; SQLITE_HEADER.len()];
    let state = match file.read_exact(&mut start) {
        Ok(()) if start == *SQLITE_HEADER => LedgerFileState::Plain,
        // An encrypted ledger starts with random bytes; zeros are what a failed disk leaves.
        Ok(()) if size.is_multiple_of(CIPHER_PAGE) && start != [0; 16] => {
            LedgerFileState::Encrypted
        }
        Ok(()) => LedgerFileState::Damaged,
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => LedgerFileState::Damaged,
        Err(error) => return Err(failed(error)),
    };
    Ok(state)
}

/// Try `key` on an encrypted ledger and keep it for every later opening.
/// False when it is not the key of this ledger.
pub fn unlock_ledger(db_path: &str, key: &SecretKey) -> StorageResult<bool> {
    let path = Path::new(db_path);
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let read = open_with(path, Some(key), flags)
        .and_then(|conn| conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |_| Ok(())));
    match read {
        Ok(()) => {
            // An attempt before this one may have left a connection without the key.
            crate::storage_release_ledger(db_path);
            remember_key(path, key);
            Ok(true)
        }
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::NotADatabase) => Ok(false),
        Err(error) => Err(sqlite_err(error)),
    }
}

/// Close the ledger's idle connections and forget its key: an encrypted ledger
/// has to be unlocked again before the next use. Other ledgers stay open.
pub fn lock_ledger(db_path: &str) {
    set_view_only(db_path, false);
    forget_key(Path::new(db_path));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_state_is_read_from_the_file() {
        let path = std::env::temp_dir().join(format!("ledgera-state-{}.db", std::process::id()));
        let _ = fs::remove_file(&path);
        let text = path.to_str().unwrap();
        let state = || ledger_file_state(text).unwrap();
        assert_eq!(state(), LedgerFileState::Missing);
        fs::write(&path, "").unwrap();
        assert_eq!(state(), LedgerFileState::Missing);
        crate::initialize_database(text).unwrap();
        assert_eq!(state(), LedgerFileState::Plain);
        for (content, expected) in [
            (vec![7_u8; 8192], LedgerFileState::Encrypted),
            (vec![7_u8; 5000], LedgerFileState::Damaged),
            (vec![0_u8; 8192], LedgerFileState::Damaged),
            (vec![7_u8; 3], LedgerFileState::Damaged),
        ] {
            fs::write(&path, content).unwrap();
            assert_eq!(state(), expected);
        }
        fs::remove_file(&path).unwrap();
    }

    /// A second way in would open an encrypted ledger without its key.
    #[test]
    fn nothing_else_opens_a_ledger() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut folders = vec![
            workspace.join("storage/src"),
            workspace.join("sync/src"),
            workspace.join("kotlin_ffi/src"),
        ];
        let mut seen = 0;
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                if path.is_dir() {
                    folders.push(path);
                } else if name.ends_with(".rs")
                    && !name.ends_with("tests.rs")
                    && !["ledger_access.rs", "test_support.rs"].contains(&name.as_str())
                {
                    seen += 1;
                    let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
                    let code = without_test_modules(&text);
                    assert!(
                        !code.contains("Connection::open(")
                            && !code.contains("Connection::open_with_flags("),
                        "{name} opens the file itself: use ledger_access::open_ledger"
                    );
                }
            }
        }
        assert!(seen > 30);
    }

    fn without_test_modules(text: &str) -> &str {
        let tests = text.match_indices("#[cfg(test)]\nmod ").find(|(at, _)| {
            text[*at..]
                .lines()
                .nth(1)
                .is_some_and(|line| line.ends_with('{'))
        });
        tests.map_or(text, |(at, _)| &text[..at])
    }
}
