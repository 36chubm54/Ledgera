//! UniFFI surface of in-app updates (`ledgera_engine_updater`).
//!
//! The service is separate from `LedgeraEngine`: it works while no ledger is
//! open, which is exactly when a failed update has to be reported.

use crate::LedgeraEngineError;
use ledgera_engine_storage::{LedgerCompatibility, copy_ledger, ledger_compatibility};
use ledgera_engine_updater as updater;
use ledgera_engine_vault::key_file;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(uniffi::Record)]
pub struct UpdateSettingsDto {
    /// `Ledgera/updates` in the user's data folder.
    pub folder: String,
    pub version: String,
    /// The third number of the installed package version.
    pub build: i64,
    /// `windows-x64-msi` or `linux-x64-deb`.
    pub platform: String,
    pub channel: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UpdatePhase {
    UpToDate,
    Available,
    Checking,
    Downloading,
    Ready,
}

#[derive(uniffi::Record)]
pub struct UpdateOfferDto {
    pub version: String,
    pub build: i64,
    pub page: String,
    pub important: bool,
    /// Why it is important, by language code.
    pub reason: HashMap<String, String>,
    /// What is new, by language code.
    pub notes: HashMap<String, Vec<String>>,
    pub size: i64,
    pub skipped: bool,
    /// False when the app can only open the release page.
    pub installable: bool,
}

#[derive(uniffi::Record)]
pub struct UpdateStatusDto {
    pub phase: UpdatePhase,
    pub offer: Option<UpdateOfferDto>,
    pub downloaded: i64,
    /// Unix time (s) of the last successful check.
    pub last_check_s: Option<i64>,
    pub automatic: bool,
}

#[derive(uniffi::Record)]
pub struct UpdateInstallDto {
    /// Every ledger of the user: all are copied, and all come back together.
    pub ledgers: Vec<String>,
    /// Other files that belong to them; a missing one is left out.
    pub data_files: Vec<String>,
    pub launcher: String,
    pub install_dir: String,
    pub helper: String,
    pub processes: Vec<i64>,
    pub app_lock: String,
    /// Shown by the helper while the app is closed, in the app's language.
    pub message_title: String,
    pub message_restart: String,
    pub message_lost: String,
    /// Empty where the installer asks for no password.
    pub message_password_again: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UpdateOutcome {
    Updated,
    /// The previous version was brought back.
    RolledBack,
    /// Nothing was changed.
    NotInstalled,
}

#[derive(uniffi::Record)]
pub struct UpdateResultDto {
    pub outcome: UpdateOutcome,
    pub version: String,
    /// `app_still_running`, `files_damaged`, `installer_cancelled`,
    /// `installer_failed`, `did_not_start`, `ledger_not_opened` or `interrupted`.
    pub reason: Option<String>,
}

#[derive(uniffi::Object)]
pub struct UpdateService {
    updater: updater::Updater,
}

/// `None` when this build has no signing key and so cannot be updated.
#[uniffi::export]
pub fn update_service_open(
    settings: UpdateSettingsDto,
) -> Result<Option<Arc<UpdateService>>, LedgeraEngineError> {
    let Some(settings) = updater::Settings::built_in(
        PathBuf::from(settings.folder),
        settings.version,
        u64::try_from(settings.build).unwrap_or(0),
        settings.platform,
        settings.channel,
    ) else {
        return Ok(None);
    };
    let updater = updater::Updater::new(settings).map_err(update_error)?;
    Ok(Some(Arc::new(UpdateService { updater })))
}

/// Whether this build can open the ledger; false when a newer one wrote it.
#[uniffi::export]
pub fn ledger_supported(db_path: String) -> Result<bool, LedgeraEngineError> {
    ledger_compatibility(&db_path)
        .map(|found| found == LedgerCompatibility::Supported)
        .map_err(crate::storage_error)
}

/// The ledger could not be opened. True when this is the first start after an
/// update: the app should quit, and the previous version comes back by itself.
#[uniffi::export]
pub fn update_report_failed_start(folder: String) -> bool {
    updater::report_failed_start(Path::new(&folder))
}

/// Remove the ledger copies of earlier updates: they are plain, the ledger no longer is.
#[uniffi::export]
pub fn update_forget_copies(folder: String) -> Result<(), LedgeraEngineError> {
    updater::forget_copies(Path::new(&folder)).map_err(update_error)
}

#[uniffi::export]
impl UpdateService {
    pub fn status(&self) -> UpdateStatusDto {
        let status = self.updater.status();
        UpdateStatusDto {
            phase: match status.phase {
                updater::Phase::UpToDate => UpdatePhase::UpToDate,
                updater::Phase::Available => UpdatePhase::Available,
                updater::Phase::Checking => UpdatePhase::Checking,
                updater::Phase::Downloading => UpdatePhase::Downloading,
                updater::Phase::Ready => UpdatePhase::Ready,
            },
            offer: status.offer.map(|offer| UpdateOfferDto {
                version: offer.release.version,
                build: signed(offer.release.build),
                page: offer.release.page,
                important: offer.release.important,
                reason: offer.release.reason.into_iter().collect(),
                notes: offer.release.notes.into_iter().collect(),
                size: signed(offer.size),
                skipped: offer.skipped,
                installable: offer.installable,
            }),
            downloaded: signed(status.downloaded),
            last_check_s: status.last_check,
            automatic: status.automatic,
        }
    }

    pub fn check_due(&self) -> bool {
        self.updater.check_due(now())
    }

    /// Ask the server; true when a newer version is offered.
    pub fn check(&self) -> Result<bool, LedgeraEngineError> {
        self.updater
            .check(now())
            .map(|outcome| outcome == updater::CheckOutcome::Available)
            .map_err(update_error)
    }

    /// Returns when the files are on disk and verified; `status` shows the progress.
    pub fn download(&self) -> Result<(), LedgeraEngineError> {
        self.updater.download().map_err(update_error)
    }

    pub fn cancel_download(&self) {
        self.updater.cancel_download();
    }

    pub fn set_skipped(&self, build: i64, skipped: bool) -> Result<(), LedgeraEngineError> {
        self.updater
            .set_skipped(u64::try_from(build).unwrap_or(0), skipped)
            .map_err(update_error)
    }

    pub fn set_automatic(&self, automatic: bool) -> Result<(), LedgeraEngineError> {
        self.updater.set_automatic(automatic).map_err(update_error)
    }

    /// Whether to show the dialog about an important update now (once a day).
    pub fn take_reminder(&self) -> bool {
        self.updater.take_reminder(now())
    }

    /// Whether to announce the offered version (once per version).
    pub fn take_announcement(&self) -> bool {
        self.updater.take_announcement()
    }

    /// Copy the ledgers and start the helper, which waits for the app to quit.
    /// Sync must be stopped and nothing may be written to the ledger after this.
    pub fn install(&self, request: UpdateInstallDto) -> Result<(), LedgeraEngineError> {
        let folder = self.updater.new_copy_folder().map_err(update_error)?;
        let data = copy_data(&folder, &request.ledgers, &request.data_files)?;
        self.updater
            .install(updater::PrepareRequest {
                launcher: request.launcher.into(),
                install_dir: request.install_dir.into(),
                helper: request.helper.into(),
                processes: request
                    .processes
                    .into_iter()
                    .filter_map(|pid| u32::try_from(pid).ok())
                    .collect(),
                app_lock: request.app_lock.into(),
                data,
                messages: updater::install::Messages {
                    title: request.message_title,
                    restart_needed: request.message_restart,
                    lost: request.message_lost,
                    password_again: request.message_password_again,
                },
            })
            .map_err(update_error)
    }

    /// The ledger is open and the first screen is there: this version works.
    /// Tells once how an installation ended. May wait a few seconds.
    pub fn confirm_started(&self) -> Result<Option<UpdateResultDto>, LedgeraEngineError> {
        use updater::install::{Reason, Stage};
        let result = self.updater.confirm_started().map_err(update_error)?;
        Ok(result.map(|result| UpdateResultDto {
            outcome: match result.stage {
                Stage::Updated => UpdateOutcome::Updated,
                Stage::RolledBack => UpdateOutcome::RolledBack,
                _ => UpdateOutcome::NotInstalled,
            },
            version: result.to.version,
            reason: result.reason.map(|reason| {
                match reason {
                    Reason::AppStillRunning => "app_still_running",
                    Reason::FilesDamaged => "files_damaged",
                    Reason::InstallerCancelled => "installer_cancelled",
                    Reason::InstallerFailed => "installer_failed",
                    Reason::DidNotStart => "did_not_start",
                    Reason::LedgerNotOpened => "ledger_not_opened",
                    Reason::Interrupted => "interrupted",
                }
                .to_owned()
            }),
        }))
    }
}

/// (original, copy) of every file, the open ledger first. Numbers keep files of the same name apart.
fn copy_data(
    folder: &Path,
    ledgers: &[String],
    others: &[String],
) -> Result<Vec<(PathBuf, PathBuf)>, LedgeraEngineError> {
    let mut copies = Vec::new();
    let mut journals = Vec::new();
    for ledger in ledgers {
        let copy = folder.join(format!("{}-ledger.db", copies.len()));
        if copies.is_empty() {
            copy_ledger(ledger, &copy).map_err(crate::storage_error)?;
        } else {
            // Nothing uses the others. They are copied as they lie, so one that is
            // locked or damaged does not hold the update up.
            copy_file(Path::new(ledger), &copy)?;
            // Without its journal a ledger that a crash left half-written stays so. The engine
            // keeps `-journal`; one from the Python build may still have `-wal`.
            journals
                .extend(["-wal", "-journal"].map(|end| PathBuf::from(format!("{ledger}{end}"))));
        }
        copies.push((PathBuf::from(ledger), copy));
    }
    // An encrypted ledger comes back together with its key file.
    let key_files = ledgers
        .iter()
        .map(|ledger| key_file::path_for(Path::new(ledger)));
    for other in others
        .iter()
        .map(PathBuf::from)
        .chain(key_files)
        .chain(journals)
        .filter(|path| path.exists())
    {
        let name = other.file_name().unwrap_or_default().to_string_lossy();
        let copy = folder.join(format!("{}-{name}", copies.len()));
        copy_file(&other, &copy)?;
        copies.push((other, copy));
    }
    Ok(copies)
}

fn copy_file(from: &Path, to: &Path) -> Result<(), LedgeraEngineError> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| crate::storage_error(format!("copying the data failed: {}", error.kind())))
}

fn update_error(error: updater::Error) -> LedgeraEngineError {
    LedgeraEngineError::Validation {
        message: error.to_string(),
    }
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| signed(time.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ledger_is_copied_and_a_missing_file_is_left_out() {
        let folder =
            std::env::temp_dir().join(format!("ledgera-update-copies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
        let ledgers = [path("a.db"), path("b.db")];
        for ledger in &ledgers {
            ledgera_engine_storage::initialize_database(ledger).unwrap();
        }
        std::fs::write(path("profiles.json"), "[]").unwrap();
        std::fs::write(path("b.db.key"), "{}").unwrap();
        let copies = folder.join("copies");
        std::fs::create_dir_all(&copies).unwrap();
        let others = [path("profiles.json"), path("missing.json")];
        let done = copy_data(&copies, &ledgers, &others).unwrap();
        assert!(done.len() >= 4);
        assert!(done.iter().all(|(_, copy)| copy.exists()));
        // Another test may have turned the connection pool on, which keeps the ledgers open.
        ledgera_engine_storage::storage_close_idle_connections();
        std::fs::write(path("b.db"), "damaged").unwrap();
        std::fs::write(path("b.db-wal"), "wal").unwrap();
        std::fs::write(path("b.db-journal"), "journal").unwrap();
        let done = copy_data(&copies, &ledgers, &[]).unwrap();
        let read = |index: usize| std::fs::read_to_string(&done[index].1).unwrap();
        assert_eq!(
            [read(1), read(3), read(4)],
            ["damaged", "wal", "journal"].map(str::to_owned)
        );
        let open_one_is_damaged = [path("b.db"), path("a.db")];
        assert!(copy_data(&copies, &open_one_is_damaged, &[]).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
