//! Backups that need a key to be read: `.ledgera` files.
//!
//! Inside is the same JSON as in a plain backup, compressed and sealed (see
//! `vault::protected_copy`). An encrypted ledger locks its copies with its own
//! key, so on this computer they open by themselves and elsewhere with the
//! recovery key; a password can be added, and is the only lock for a copy of a
//! plain ledger. What a file is, plain or protected, is read from its content.

use std::fmt;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use ledgera_engine_vault::protected_copy::{self, Locks, Unlock};
use ledgera_engine_vault::{KeyFile, VaultError};
use zeroize::Zeroizing;

use crate::backup::{MAX_BACKUP_BYTES, export_backup, import_content, preview_content, read_file};
use crate::ledger_access::{LedgerFileState, key_of, ledger_file_state};
use crate::refusal::damaged_backup;
use crate::tabular_io::{export_temp_path, replace_export_file};
use crate::{FullBackupResult, StorageResult};

/// Tests do not wait for the slow key stretching.
const FAST: bool = cfg!(test);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupError {
    /// Protected: it needs its password or its recovery key.
    Locked,
    /// Neither the password nor the recovery key of this copy.
    WrongKey,
    Failed(String),
}

impl fmt::Display for BackupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Locked => "the backup is protected",
            Self::WrongKey => "wrong password or recovery key",
            Self::Failed(detail) => detail,
        })
    }
}

impl std::error::Error for BackupError {}

impl From<String> for BackupError {
    fn from(detail: String) -> Self {
        Self::Failed(detail)
    }
}

fn vault_err(error: VaultError) -> String {
    error.to_string()
}

/// A backup that opens with `password` and, when the ledger is encrypted, with
/// its recovery key as well.
pub fn export_protected_backup(
    db_path: &str,
    path: &str,
    password: Option<&str>,
) -> StorageResult<FullBackupResult> {
    export_backup(db_path, path, |content| seal(db_path, &content, password))
}

/// A backup the app makes by itself: protected when the ledger is. `stem` is
/// the path without the extension; returns the path of the file.
pub fn export_automatic_backup(db_path: &str, stem: &str) -> StorageResult<String> {
    if ledger_file_state(db_path)? == LedgerFileState::Encrypted {
        let path = format!("{stem}.ledgera");
        export_protected_backup(db_path, &path, None)?;
        Ok(path)
    } else {
        let path = format!("{stem}.json");
        crate::export_full_backup_json(db_path, &path)?;
        Ok(path)
    }
}

/// `secret`: the password or the recovery key, when the person was asked for it.
pub fn preview_backup(
    db_path: &str,
    path: &str,
    secret: Option<&str>,
) -> Result<FullBackupResult, BackupError> {
    let content = read_content(db_path, path, secret)?;
    Ok(preview_content(db_path, path, &content)?)
}

pub fn import_backup(
    db_path: &str,
    path: &str,
    secret: Option<&str>,
) -> Result<FullBackupResult, BackupError> {
    import_backup_of(db_path, db_path, path, secret)
}

/// Restore into `db_path` a backup that the key of another ledger, `owner`, may open.
pub fn import_backup_of(
    owner: &str,
    db_path: &str,
    path: &str,
    secret: Option<&str>,
) -> Result<FullBackupResult, BackupError> {
    let content = read_content(owner, path, secret)?;
    Ok(import_content(db_path, path, &content)?)
}

/// After a ledger was encrypted: the plain copies the app made next to it before
/// become protected ones, and so does a ledger left there by an update that was
/// taken back. Files of other names are not touched. Returns how many are still
/// plain because something failed.
pub fn protect_automatic_backups(db_path: &str) -> StorageResult<usize> {
    let folder = automatic_backup_folder(db_path);
    // A copy of the ledger as it was in the archive, from before it was encrypted.
    let archived = crate::view_only::copy_before_update(db_path);
    let left = usize::from(archived.exists() && fs::remove_file(&archived).is_err())
        + crate::ledger_encryption::protect_rolled_back(db_path)?;
    let entries = match fs::read_dir(&folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(left),
        entries => {
            entries.map_err(|error| format!("reading the backups failed: {}", error.kind()))?
        }
    };
    let plain = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (name.starts_with(AUTOMATIC_PREFIX) || name.starts_with(DELETION_PREFIX))
                && name.ends_with(".json")
        })
        .collect::<Vec<_>>();
    let failed = plain
        .iter()
        .filter(|path| protect_file(db_path, path).is_err())
        .count();
    Ok(left + failed)
}

pub const AUTOMATIC_PREFIX: &str = "ledgera-before-sync-";
/// Copies made before many entries were deleted, here or by another device.
const DELETION_PREFIX: &str = "ledgera-before-deletion-";
/// How many of those are kept; the others are never removed.
const DELETION_COPIES: usize = 3;

/// `backups/` next to the ledger.
pub fn automatic_backup_folder(db_path: &str) -> PathBuf {
    Path::new(db_path)
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

/// A copy of the entries that the data of a sync group replaced or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticBackup {
    pub path: String,
    /// Unix time (s) it was made at.
    pub made_at: i64,
    /// It opens with the key of its ledger, or with the recovery key of that time.
    pub protected: bool,
}

/// The copies next to the ledger, the newest first.
pub fn automatic_backups(db_path: &str) -> StorageResult<Vec<AutomaticBackup>> {
    let entries = match fs::read_dir(automatic_backup_folder(db_path)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => {
            entries.map_err(|error| format!("reading the backups failed: {}", error.kind()))?
        }
    };
    let mut copies = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (made_at, extension) = name
                .strip_prefix(AUTOMATIC_PREFIX)
                .or_else(|| name.strip_prefix(DELETION_PREFIX))?
                .split_once('.')?;
            if !matches!(extension, "json" | "ledgera") {
                return None;
            }
            Some(AutomaticBackup {
                path: entry.path().to_str()?.to_owned(),
                made_at: made_at.parse().ok()?,
                protected: extension == "ledgera",
            })
        })
        .collect::<Vec<_>>();
    copies.sort_by_key(|copy| std::cmp::Reverse(copy.made_at));
    Ok(copies)
}

fn deletion_backups(db_path: &str) -> StorageResult<Vec<AutomaticBackup>> {
    let mut copies = automatic_backups(db_path)?;
    copies.retain(|copy| {
        Path::new(&copy.path)
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(DELETION_PREFIX))
    });
    Ok(copies)
}

/// Whether the copy [`back_up_before_deletion`] made at `made_at` is still there.
pub fn has_deletion_backup(db_path: &str, made_at: i64) -> bool {
    deletion_backups(db_path).is_ok_and(|made| made.iter().any(|copy| copy.made_at == made_at))
}

/// A copy of the ledger before many entries are deleted. Only
/// the newest few of these are kept. Returns the time in its name: a second
/// later for each copy of the same second.
pub fn back_up_before_deletion(db_path: &str, now_s: i64) -> StorageResult<i64> {
    let made = deletion_backups(db_path)?;
    let mut at = now_s;
    while made.iter().any(|copy| copy.made_at == at) {
        at += 1;
    }
    let folder = automatic_backup_folder(db_path);
    fs::create_dir_all(&folder)
        .map_err(|error| format!("creating the backups folder failed: {}", error.kind()))?;
    let stem = folder.join(format!("{DELETION_PREFIX}{at}"));
    export_automatic_backup(db_path, &stem.to_string_lossy())?;
    // The new one stays even when an older one is from the future.
    for copy in made.into_iter().skip(DELETION_COPIES - 1) {
        let _ = fs::remove_file(copy.path);
    }
    Ok(at)
}

/// Puts the copy at `path`, one of [`automatic_backups`], into the file `target` as it is.
pub fn save_automatic_backup(db_path: &str, path: &str, target: &str) -> StorageResult<()> {
    if !automatic_backups(db_path)?
        .iter()
        .any(|copy| copy.path == path)
    {
        return Err("This copy is no longer there".to_owned());
    }
    let content = Zeroizing::new(read_file(path)?);
    let partial = export_temp_path(target)?;
    let written = fs::File::create(&partial)
        .and_then(|mut file| file.write_all(&content).and_then(|()| file.sync_all()))
        .map_err(|error| crate::refusal::unsaved_file(&error))
        .and_then(|()| replace_export_file(&partial, Path::new(target)));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

fn protect_file(db_path: &str, plain: &Path) -> StorageResult<()> {
    let text = |path: &Path| {
        path.to_str()
            .map(str::to_owned)
            .ok_or("not valid text".to_owned())
    };
    let content = Zeroizing::new(read_file(&text(plain)?)?);
    let target = text(&plain.with_extension("ledgera"))?;
    let partial = export_temp_path(&target)?;
    let written = seal(db_path, &content, None)
        .and_then(|copy| {
            fs::File::create(&partial)
                .and_then(|mut file| file.write_all(&copy).and_then(|()| file.sync_all()))
                .map_err(|error| error.to_string())
        })
        .and_then(|()| {
            // The plain file goes only when the new one is known to open.
            let back =
                read_content(db_path, &text(&partial)?, None).map_err(|error| error.to_string())?;
            if *back == *content {
                replace_export_file(&partial, Path::new(&target))
            } else {
                Err("the protected copy is not the same".to_owned())
            }
        });
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written?;
    fs::remove_file(plain).map_err(|error| error.to_string())
}

fn seal(db_path: &str, content: &[u8], password: Option<&str>) -> StorageResult<Vec<u8>> {
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    let packed = packed
        .write_all(content)
        .and_then(|()| packed.finish())
        .map(Zeroizing::new)
        .map_err(|error| error.to_string())?;
    let encrypted = ledger_file_state(db_path)? == LedgerFileState::Encrypted;
    let ledger_key = key_of(Path::new(db_path)).filter(|_| encrypted);
    let key_file = match KeyFile::read(Path::new(db_path)) {
        Err(VaultError::Damaged) => None,
        read => read.map_err(vault_err)?,
    };
    let locks = Locks {
        password,
        ledger: ledger_key.as_ref().map(|key| (key, key_file.as_ref())),
    };
    protected_copy::seal(&packed, locks, FAST).map_err(vault_err)
}

/// The JSON inside, whether the file is protected or not.
fn read_content(
    db_path: &str,
    path: &str,
    secret: Option<&str>,
) -> Result<Zeroizing<Vec<u8>>, BackupError> {
    let bytes = read_file(path)?;
    if !protected_copy::is_protected(&bytes) {
        return Ok(Zeroizing::new(bytes));
    }
    let own_key = key_of(Path::new(db_path));
    let open = |unlock| protected_copy::open(&bytes, unlock, FAST);
    let own = match &own_key {
        Some(key) => open(Unlock::Ledger(key)),
        None => Err(VaultError::CopyWrong),
    };
    let packed = match (own, secret) {
        (Err(VaultError::CopyWrong), None) => return Err(BackupError::Locked),
        // First as it is typed: a password made before could begin or end with a space.
        (Err(VaultError::CopyWrong), Some(secret)) => match open(Unlock::Typed(secret)) {
            Err(VaultError::CopyWrong) if secret.trim() != secret => {
                open(Unlock::Typed(secret.trim()))
            }
            opened => opened,
        },
        (own, _) => own,
    }
    .map_err(|error| match error {
        VaultError::CopyWrong => BackupError::WrongKey,
        error => BackupError::Failed(damaged_backup(vault_err(error))),
    })?;
    let mut content = Zeroizing::new(Vec::new());
    ZlibDecoder::new(packed.as_slice())
        .take(MAX_BACKUP_BYTES + 1)
        .read_to_end(&mut content)
        .map_err(|error| damaged_backup(error.to_string()))?;
    if content.len() as u64 > MAX_BACKUP_BYTES {
        return Err(format!("Backup file exceeds {MAX_BACKUP_BYTES} bytes").into());
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export_full_backup_json, initialize_database, open_ledger};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("ledgera-protected-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).to_str().unwrap().to_owned()
        }

        fn ledger(&self, name: &str, wallet: &str) -> String {
            let path = self.path(name);
            initialize_database(&path).unwrap();
            open_ledger(&path)
                .unwrap()
                .execute("UPDATE wallets SET name = ?1", [wallet])
                .unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn wallet(path: &str) -> String {
        open_ledger(path)
            .unwrap()
            .query_row("SELECT name FROM wallets", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_plain_ledger_gives_a_copy_for_a_password() {
        let folder = Folder::new("password");
        let ledger = folder.ledger("ledgera.db", "Savings");
        let copy = folder.path("copy.ledgera");
        assert!(export_protected_backup(&ledger, &copy, None).is_err());
        assert!(export_protected_backup(&ledger, &copy, Some("short")).is_err());
        assert!(!Path::new(&copy).exists());
        let made = export_protected_backup(&ledger, &copy, Some("long enough")).unwrap();
        let raw = fs::read(&copy).unwrap();
        assert!(!raw.windows(7).any(|part| part == b"Savings"));

        let other = folder.ledger("other.db", "Other");
        assert_eq!(
            preview_backup(&other, &copy, None),
            Err(BackupError::Locked)
        );
        assert_eq!(
            import_backup(&other, &copy, Some("long enoug")),
            Err(BackupError::WrongKey)
        );
        assert_eq!(wallet(&other), "Other");
        let seen = preview_backup(&other, &copy, Some("long enough")).unwrap();
        assert_eq!(seen.checksum, made.checksum);
        import_backup(&other, &copy, Some("long enough")).unwrap();
        assert_eq!(wallet(&other), "Savings");

        // A plain backup needs nothing, and what is typed for it is ignored.
        let plain = folder.path("plain.json");
        export_full_backup_json(&ledger, &plain).unwrap();
        assert!(preview_backup(&other, &plain, Some("anything")).is_ok());
        // The app's own copy of a plain ledger is plain.
        let stem = folder.path("auto");
        assert!(
            export_automatic_backup(&ledger, &stem)
                .unwrap()
                .ends_with("auto.json")
        );
    }

    #[test]
    fn a_space_copied_along_with_a_password_does_not_matter() {
        let folder = Folder::new("spaces");
        let ledger = folder.ledger("ledgera.db", "Savings");
        let other = folder.ledger("other.db", "Other");
        let copy = folder.path("copy.ledgera");
        let opens = |typed: &str| preview_backup(&other, &copy, Some(typed)).map(|_| ());

        export_protected_backup(&ledger, &copy, Some("long enough")).unwrap();
        for typed in [
            "long enough",
            "long enough ",
            " long enough",
            "\tlong enough\n",
        ] {
            assert_eq!(opens(typed), Ok(()), "{typed:?}");
        }
        for typed in ["longenough", "long  enough", "long enoug ", " "] {
            assert_eq!(opens(typed), Err(BackupError::WrongKey), "{typed:?}");
        }

        // A password made before, with a space at its end, is still opened as it is.
        export_protected_backup(&ledger, &copy, Some("long enough ")).unwrap();
        assert_eq!(opens("long enough "), Ok(()));
        assert_eq!(opens("long enough"), Err(BackupError::WrongKey));
    }

    #[test]
    fn the_copies_made_before_replacing_are_listed_and_saved() {
        let folder = Folder::new("listed");
        let ledger = folder.ledger("ledgera.db", "Savings");
        assert_eq!(automatic_backups(&ledger), Ok(Vec::new()));

        let backups = automatic_backup_folder(&ledger);
        fs::create_dir_all(&backups).unwrap();
        let made = |name: &str| backups.join(name).to_str().unwrap().to_owned();
        let older = export_automatic_backup(&ledger, &made("ledgera-before-sync-100")).unwrap();
        fs::write(made("ledgera-before-sync-200.ledgera"), "sealed").unwrap();
        for other in [
            "ledgera-before-sync-x.json",
            "ledgera-before-sync-300.tmp",
            "mine.json",
        ] {
            fs::write(made(other), "").unwrap();
        }
        let listed = automatic_backups(&ledger).unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|copy| (copy.made_at, copy.protected))
                .collect::<Vec<_>>(),
            [(200, true), (100, false)]
        );
        assert_eq!(listed[1].path, older);

        let target = folder.path("saved.json");
        save_automatic_backup(&ledger, &older, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), fs::read(&older).unwrap());
        assert!(preview_backup(&ledger, &target, None).is_ok());
        assert!(save_automatic_backup(&ledger, &made("mine.json"), &target).is_err());
        assert!(
            save_automatic_backup(&ledger, &older, &folder.path("missing/saved.json")).is_err()
        );
    }

    #[test]
    fn only_the_newest_copies_before_a_deletion_are_kept() {
        let folder = Folder::new("deletion");
        let ledger = folder.ledger("ledgera.db", "Savings");
        let backups = automatic_backup_folder(&ledger);
        fs::create_dir_all(&backups).unwrap();
        for name in ["ledgera-before-sync-1.json", "mine.json"] {
            fs::write(backups.join(name), "").unwrap();
        }
        let day = 86_400;
        for at in [day, 2 * day, 3 * day, 4 * day] {
            back_up_before_deletion(&ledger, at).unwrap();
        }
        let made = automatic_backups(&ledger).unwrap();
        assert_eq!(
            made.iter().map(|copy| copy.made_at).collect::<Vec<_>>(),
            [4 * day, 3 * day, 2 * day, 1]
        );
        assert!(preview_backup(&ledger, &made[0].path, None).is_ok());
        assert!(backups.join("mine.json").exists());
        assert!(has_deletion_backup(&ledger, 4 * day) && !has_deletion_backup(&ledger, day));
        // The clock went back: a copy is made all the same, and stays.
        assert_eq!(back_up_before_deletion(&ledger, 5), Ok(5));
        let made = automatic_backups(&ledger).unwrap();
        assert_eq!(
            made.iter().map(|copy| copy.made_at).collect::<Vec<_>>(),
            [4 * day, 3 * day, 5, 1]
        );
        // Another one in the same second does not replace it.
        assert_eq!(back_up_before_deletion(&ledger, 5), Ok(6));
    }

    #[cfg(feature = "encryption")]
    #[test]
    fn copies_of_an_encrypted_ledger_open_here_by_themselves_and_elsewhere_with_its_recovery_key() {
        use ledgera_engine_vault::{SecretKey, recovery};
        let folder = Folder::new("ledger");
        let ledger = folder.ledger("ledgera.db", "Savings");
        let backups = folder.0.join("backups");
        fs::create_dir(&backups).unwrap();
        let old = backups.join("ledgera-before-sync-1.json");
        export_full_backup_json(&ledger, old.to_str().unwrap()).unwrap();
        let deletion = backups.join("ledgera-before-deletion-1.json");
        fs::copy(&old, &deletion).unwrap();
        let broken = backups.join("ledgera-before-sync-2.json");
        fs::create_dir(&broken).unwrap();
        let foreign = backups.join("my own.json");
        fs::copy(&old, &foreign).unwrap();

        let key = SecretKey::random();
        let recovery_key = recovery::generate();
        let (file, _) = KeyFile::first(&key, &recovery_key, true).unwrap();
        crate::encrypt_ledger(&ledger, &key, &file).unwrap();
        assert_eq!(protect_automatic_backups(&ledger), Ok(1));
        assert!(!old.exists());
        assert!(!deletion.exists());
        assert!(foreign.exists());
        assert_eq!(fs::read_dir(&backups).unwrap().count(), 4);

        let old = old.with_extension("ledgera").to_str().unwrap().to_owned();
        let new = export_automatic_backup(&ledger, &folder.path("auto")).unwrap();
        assert!(new.ends_with("auto.ledgera"));
        let manual = folder.path("manual.ledgera");
        export_protected_backup(&ledger, &manual, Some("long enough")).unwrap();
        let other = folder.ledger("other.db", "Other");
        for copy in [&old, &new, &manual] {
            assert!(preview_backup(&ledger, copy, None).is_ok());
            assert_eq!(preview_backup(&other, copy, None), Err(BackupError::Locked));
            import_backup(&other, copy, Some(&recovery_key)).unwrap();
            assert_eq!(wallet(&other), "Savings");
        }
        assert!(preview_backup(&other, &manual, Some("long enough")).is_ok());

        // New keys: the old copies keep theirs, the new ones have the new.
        let key = SecretKey::random();
        let new_recovery = recovery::generate();
        let (file, _) = KeyFile::first(&key, &new_recovery, true).unwrap();
        crate::change_ledger_key(&ledger, &key, &file).unwrap();
        assert_eq!(
            preview_backup(&ledger, &old, None),
            Err(BackupError::Locked)
        );
        assert!(preview_backup(&ledger, &old, Some(&recovery_key)).is_ok());
        let newest = export_automatic_backup(&ledger, &folder.path("newest")).unwrap();
        assert_eq!(
            preview_backup(&other, &newest, Some(&recovery_key)),
            Err(BackupError::WrongKey)
        );
        assert!(preview_backup(&other, &newest, Some(&new_recovery)).is_ok());
    }
}
