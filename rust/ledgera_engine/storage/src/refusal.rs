//! Refusals with a technical cause. The first line is for the person and has a translation
//! in the app; the cause goes below it, and the app shows it only under "Details".

use std::fmt::Display;

/// The backup was written by a build that knows more than this one.
pub(crate) const NEWER_BACKUP: &str = "The backup was made by a newer version of Ledgera";

fn with_cause(reason: &str, cause: impl Display) -> String {
    format!("{reason}\n{cause}")
}

pub(crate) fn unreadable_file(cause: impl Display) -> String {
    with_cause("The file could not be read", cause)
}

pub(crate) fn unsaved_file(cause: impl Display) -> String {
    with_cause("The file could not be saved", cause)
}

pub(crate) fn uncopied_ledger(cause: impl Display) -> String {
    with_cause("Nothing was deleted: a copy of the ledger could not be saved", cause)
}

pub(crate) fn unbuilt_report(cause: impl Display) -> String {
    with_cause("The report file could not be created", cause)
}

/// One reason for everything that can be wrong inside a backup: which row or column it is
/// tells the person nothing they could act on.
pub(crate) fn damaged_backup(cause: String) -> String {
    if cause == NEWER_BACKUP {
        return cause;
    }
    with_cause("The file is damaged or is not a Ledgera backup", cause)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export_full_backup_json, import_full_backup_json, initialize_database, preview_full_backup_json};
    use std::fs;

    #[test]
    fn a_damaged_backup_has_one_reason_and_the_cause_below_it() {
        let folder = std::env::temp_dir().join(format!("ledgera-refusals-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
        let (ledger, backup) = (path("ledger.db"), path("backup.json"));
        initialize_database(&ledger).unwrap();
        export_full_backup_json(&ledger, &backup).unwrap();
        let whole = fs::read_to_string(&backup).unwrap();

        for damaged in [
            whole[..whole.len() / 2].to_owned(),
            "{}".to_owned(),
            whole.replacen("sha256:", "sha256:0", 1),
        ] {
            fs::write(&backup, damaged).unwrap();
            for refusal in [
                preview_full_backup_json(&ledger, &backup).unwrap_err(),
                import_full_backup_json(&ledger, &backup).unwrap_err(),
            ] {
                let (reason, cause) = refusal.split_once('\n').unwrap();
                assert_eq!(reason, "The file is damaged or is not a Ledgera backup");
                assert!(!cause.is_empty());
            }
        }

        fs::write(&backup, whole.replacen("\"version\": 7", "\"version\": 8", 1)).unwrap();
        assert_eq!(preview_full_backup_json(&ledger, &backup).unwrap_err(), NEWER_BACKUP);

        let missing = preview_full_backup_json(&ledger, &path("no such file.json")).unwrap_err();
        assert!(missing.starts_with("The file could not be read\n"));
        fs::remove_dir_all(folder).unwrap();
    }
}
