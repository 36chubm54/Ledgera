//! The installation itself, done by `ledgera-update-helper` after the app quit.
//!
//! The Windows installer removes the old program before it writes the new one,
//! so a failure in the middle leaves nothing behind. On Linux apt replaces the
//! package after the desktop has asked for the administrator's password. The helper therefore only
//! starts with everything it needs to go back on disk and verified: the
//! installer of the running version and copies of the ledgers.
//!
//! `job.json` is written by the helper alone once it runs. The new version
//! answers through a file of its own ([`confirm_path`], [`failure_path`]), so
//! the two processes never write the same file. Every stage can be repeated,
//! which is how an update continues after a power cut.

use crate::process::{self, FileLock};
use crate::{Code, Error, Result, files};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const JOB_FILE: &str = "job.json";
/// The signed channel file the installers of the job come from.
pub const FEED_FILE: &str = "feed.json";
/// Held while a helper runs, so a second one never joins in.
pub const HELPER_LOCK: &str = "helper.lock";
/// Set for the first start of a new version: the id of the job it belongs to.
pub const JOB_VARIABLE: &str = "LEDGERA_UPDATE_JOB";

const APP_EXIT_LIMIT: Duration = Duration::from_secs(120);
/// A version that neither confirmed nor ended by then is left alone.
const FIRST_START_LIMIT: Duration = Duration::from_secs(15 * 60);
const INSTALLER_ATTEMPTS: u32 = 6;

// Windows Installer exit codes; the Linux installer is translated to them.
const SUCCESS: i32 = 0;
pub(crate) const INSTALLER_CANCELLED: i32 = 1602;
const ANOTHER_INSTALLATION: i32 = 1618;
const RESTART_STARTED: i32 = 1641;
const RESTART_NEEDED: i32 = 3010;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub version: String,
    pub build: u64,
}

/// A file whose content is known, checked again right before it is used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedFile {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

impl VerifiedFile {
    pub fn describe(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            size: fs::metadata(path)?.len(),
            sha256: files::sha256_file(path)?,
        })
    }

    pub fn intact(&self) -> bool {
        files::matches(&self.path, self.size, &self.sha256)
    }
}

/// A file of the user and the copy of it made before the update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataCopy {
    pub original: PathBuf,
    pub copy: VerifiedFile,
}

/// Texts the helper may have to show itself, in the language of the app.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Messages {
    pub title: String,
    pub restart_needed: String,
    /// Neither the new nor the old version could be installed.
    pub lost: String,
    /// The previous version comes back and the system will ask for the password
    /// again. Empty where the installer asks nothing.
    #[serde(default)]
    pub password_again: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Prepared,
    Installing,
    /// The new version is installed; its first start is being watched.
    Starting,
    RollingBack,
    /// The new version works.
    Updated,
    /// The previous version is back.
    RolledBack,
    /// Nothing was changed: the installation did not begin or was cancelled.
    NotInstalled,
    /// The previous version could not be brought back.
    Lost,
}

impl Stage {
    pub fn finished(self) -> bool {
        matches!(
            self,
            Self::Updated | Self::RolledBack | Self::NotInstalled | Self::Lost
        )
    }
}

/// Why an update was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    AppStillRunning,
    FilesDamaged,
    InstallerCancelled,
    InstallerFailed,
    /// The new version ended with an error before it was ready.
    DidNotStart,
    /// The new version started but could not open the ledger.
    LedgerNotOpened,
    /// The computer or the helper was stopped before the installation began.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub from: Version,
    pub to: Version,
    pub installer: VerifiedFile,
    pub previous_installer: VerifiedFile,
    /// Where the program lives now and stays.
    pub install_dir: PathBuf,
    pub launcher: PathBuf,
    /// The helper in the program folder, which may ask to run as root (Linux).
    /// Empty in jobs of older versions, whose own helper carries them out.
    #[serde(default)]
    pub helper: PathBuf,
    /// The app's processes: its own, the launcher waiting for it, a class archive being recorded.
    pub processes: Vec<u32>,
    pub app_lock: PathBuf,
    /// The user's files a new version may change, each with its copy.
    pub data: Vec<DataCopy>,
    pub messages: Messages,
    pub stage: Stage,
    pub starts: u32,
    pub reason: Option<Reason>,
    pub installer_code: Option<i32>,
}

pub fn confirm_path(updates: &Path, job: &str) -> PathBuf {
    updates.join(format!("started-{job}"))
}

pub fn failure_path(updates: &Path, job: &str) -> PathBuf {
    updates.join(format!("not-started-{job}"))
}

/// How the first start of a program went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstStart {
    Confirmed,
    /// The app itself reported that it cannot open the ledger.
    Refused,
    /// Ended with an error.
    Crashed,
    /// Closed normally, or still open without an answer.
    Undecided,
}

/// The installer and the programs it starts; tests replace it.
pub trait Host {
    fn wait_for_exit(&self, pid: u32, limit: Duration) -> bool;
    /// Run the installer and return its exit code.
    fn install(&self, installer: &VerifiedFile, job: &Job) -> io::Result<i32>;
    /// The build in the program folder, `None` when there is no complete program.
    fn installed_build(&self, job: &Job) -> Option<u64>;
    fn first_start(&self, job: &Job, updates: &Path) -> io::Result<FirstStart>;
    fn start(&self, job: &Job) -> io::Result<()>;
    fn resume_after_logon(&self, enabled: bool);
    fn show(&self, title: &str, text: &str);
    fn pause(&self, length: Duration);
}

/// Carry out the job in `updates`, from wherever it was left.
pub fn run(updates: &Path, host: &dyn Host) -> Result<Stage> {
    let state = |error: &io::Error| Error::io("locking the update", error);
    let Some(_helper) = FileLock::try_acquire(&updates.join(HELPER_LOCK)).map_err(|e| state(&e))?
    else {
        return Err(Error::new(Code::State, "an update is already running"));
    };
    let job: Job = files::read_json(&updates.join(JOB_FILE))
        .ok_or_else(|| Error::new(Code::State, "there is no update to install"))?;
    Runner { updates, host, job }.run()
}

struct Runner<'a> {
    updates: &'a Path,
    host: &'a dyn Host,
    job: Job,
}

impl Runner<'_> {
    fn run(mut self) -> Result<Stage> {
        if self.job.stage.finished() {
            self.host.resume_after_logon(false);
            return Ok(self.job.stage);
        }
        for pid in self.job.processes.clone() {
            self.host.wait_for_exit(pid, APP_EXIT_LIMIT);
        }
        // After a restart these numbers belong to other programs.
        self.job.processes.clear();
        let mut lock = self.wait_for_app()?;
        if lock.is_none() {
            // Before the installation this is a clean refusal; afterwards someone
            // has started the program by hand, and it will confirm itself.
            if self.job.stage == Stage::Prepared {
                self.job.reason = Some(Reason::AppStillRunning);
                self.enter(Stage::NotInstalled)?;
            }
            return Ok(self.job.stage);
        }
        if self.job.stage == Stage::Prepared {
            let copies = self.job.data.iter().map(|data| &data.copy);
            if ![&self.job.installer, &self.job.previous_installer]
                .into_iter()
                .chain(copies)
                .all(VerifiedFile::intact)
            {
                return self.keep_old(Reason::FilesDamaged, lock);
            }
            self.host.resume_after_logon(true);
            self.enter(Stage::Installing)?;
        }
        if self.job.stage == Stage::Installing {
            if self.host.installed_build(&self.job) != Some(self.job.to.build) {
                let code = self.install(&self.job.installer.clone());
                self.job.installer_code = code;
                if matches!(code, Some(RESTART_NEEDED | RESTART_STARTED)) {
                    // The rest happens at the next logon, when no file is in use.
                    self.enter(Stage::Installing)?;
                    self.host
                        .show(&self.job.messages.title, &self.job.messages.restart_needed);
                    return Ok(self.job.stage);
                }
                let installed = self.host.installed_build(&self.job);
                if code != Some(SUCCESS) || installed != Some(self.job.to.build) {
                    let reason = if code == Some(INSTALLER_CANCELLED) {
                        Reason::InstallerCancelled
                    } else {
                        Reason::InstallerFailed
                    };
                    if installed == Some(self.job.from.build) {
                        return self.keep_old(reason, lock);
                    }
                    return self.roll_back(reason, lock);
                }
            }
            self.enter(Stage::Starting)?;
        }
        while self.job.stage == Stage::Starting {
            if self.confirmed() {
                return self.done();
            }
            self.job.starts += 1;
            self.enter(Stage::Starting)?;
            drop(lock.take());
            let outcome = self
                .host
                .first_start(&self.job, self.updates)
                .unwrap_or(FirstStart::Crashed);
            let reason = match outcome {
                FirstStart::Confirmed => return self.done(),
                FirstStart::Undecided => {
                    // The program confirms itself whenever it is opened next.
                    self.host.resume_after_logon(false);
                    return Ok(self.job.stage);
                }
                FirstStart::Crashed if self.job.starts < 2 => continue,
                FirstStart::Crashed => Reason::DidNotStart,
                FirstStart::Refused => Reason::LedgerNotOpened,
            };
            lock = self.wait_for_app()?;
            if lock.is_none() || self.confirmed() {
                return Ok(self.job.stage);
            }
            return self.roll_back(reason, lock);
        }
        let reason = self.job.reason.unwrap_or(Reason::Interrupted);
        self.roll_back(reason, lock)
    }

    fn wait_for_app(&self) -> Result<Option<FileLock>> {
        FileLock::wait(&self.job.app_lock, APP_EXIT_LIMIT)
            .map_err(|error| Error::io("waiting for the app", &error))
    }

    fn enter(&mut self, stage: Stage) -> Result<()> {
        self.job.stage = stage;
        files::write_json(&self.updates.join(JOB_FILE), &self.job)
    }

    fn confirmed(&self) -> bool {
        confirm_path(self.updates, &self.job.id).exists()
    }

    fn done(mut self) -> Result<Stage> {
        self.host.resume_after_logon(false);
        self.enter(Stage::Updated)?;
        Ok(self.job.stage)
    }

    /// The old program was not touched: open it again.
    fn keep_old(mut self, reason: Reason, lock: Option<FileLock>) -> Result<Stage> {
        self.job.reason = Some(reason);
        self.host.resume_after_logon(false);
        self.enter(Stage::NotInstalled)?;
        drop(lock);
        let _ = self.host.start(&self.job);
        Ok(self.job.stage)
    }

    fn roll_back(mut self, reason: Reason, lock: Option<FileLock>) -> Result<Stage> {
        self.job.reason = Some(reason);
        self.enter(Stage::RollingBack)?;
        let from = self.job.from.build;
        if self.host.installed_build(&self.job) != Some(from) {
            let messages = &self.job.messages;
            if !messages.password_again.is_empty() {
                self.host.show(&messages.title, &messages.password_again);
            }
            let mut code = self.install(&self.job.previous_installer);
            if code == Some(INSTALLER_CANCELLED) {
                // Perhaps by mistake, and without it there is no working program.
                code = self.install(&self.job.previous_installer);
            }
            self.job.installer_code = code;
            if matches!(code, Some(RESTART_NEEDED | RESTART_STARTED)) {
                self.enter(Stage::RollingBack)?;
                self.host
                    .show(&self.job.messages.title, &self.job.messages.restart_needed);
                return Ok(self.job.stage);
            }
        }
        // A new version that has run may have changed the ledgers.
        let data_back = self.job.starts == 0 || self.restore_data().is_ok();
        if self.host.installed_build(&self.job) != Some(from) || !data_back {
            self.host.resume_after_logon(false);
            self.enter(Stage::Lost)?;
            self.host
                .show(&self.job.messages.title, &self.job.messages.lost);
            return Ok(self.job.stage);
        }
        self.host.resume_after_logon(false);
        self.enter(Stage::RolledBack)?;
        drop(lock);
        let _ = self.host.start(&self.job);
        Ok(self.job.stage)
    }

    /// `None` when the file is damaged or the installer could not be run.
    fn install(&self, installer: &VerifiedFile) -> Option<i32> {
        if !installer.intact() {
            return None;
        }
        let mut code = None;
        for attempt in 0..INSTALLER_ATTEMPTS {
            if attempt > 0 {
                self.host.pause(Duration::from_secs(20));
            }
            code = self.host.install(installer, &self.job).ok();
            if code != Some(ANOTHER_INSTALLATION) {
                break;
            }
        }
        code
    }

    /// Put every copy back, or none when one of them is damaged. Safe to repeat.
    fn restore_data(&self) -> io::Result<()> {
        if !self.job.data.iter().all(|data| data.copy.intact()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.job.data.iter().try_for_each(|data| self.restore(data))
    }

    /// The file the new version left is kept next to the restored one, so
    /// nothing entered there is destroyed. Storage knows both names: when the
    /// ledger is encrypted, `protect_rolled_back` encrypts that file as well.
    fn restore(&self, data: &DataCopy) -> io::Result<()> {
        let ledger = &data.original;
        let incoming = with_suffix(ledger, ".restoring");
        fs::copy(&data.copy.path, &incoming)?;
        fs::File::options()
            .write(true)
            .open(&incoming)?
            .sync_all()?;
        let aside = with_suffix(ledger, &format!(".from-update-{}", self.job.id));
        if !aside.exists() && ledger.exists() {
            fs::rename(ledger, &aside)?;
        }
        // Left in place, these would be applied to the restored file.
        for sidecar in ["-wal", "-shm", "-journal"] {
            let path = with_suffix(ledger, sidecar);
            if path.exists() {
                fs::rename(&path, with_suffix(&aside, sidecar))?;
            }
        }
        fs::rename(&incoming, ledger)
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// The build of the program in the folder of `launcher`, from the settings file
/// jpackage puts next to it. The launcher itself has to be there as well.
pub fn program_build(launcher: &Path) -> Option<u64> {
    if !launcher.is_file() {
        return None;
    }
    let folder = launcher.parent()?;
    let name = format!("{}.cfg", launcher.file_stem()?.to_str()?);
    let settings = [folder.join("app"), folder.join("../lib/app")]
        .iter()
        .find_map(|app| fs::read_to_string(app.join(&name)).ok())?;
    let version = settings
        .lines()
        .find_map(|line| line.trim().split_once("-Djpackage.app-version="))?
        .1;
    build_number(version)
}

/// `3.0.57` → 57.
pub fn build_number(package_version: &str) -> Option<u64> {
    let mut parts = package_version.trim().split('.').skip(2);
    let build = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some(build)
}

/// The real computer.
pub struct System<'a> {
    pub updates: &'a Path,
}

impl System<'_> {
    fn program(job: &Job) -> Command {
        let mut command = Command::new(&job.launcher);
        // The launcher adds its folder to these and takes it for a sign that it
        // was already set up; the helper inherited that from the old version.
        for name in ["PATH", "LD_LIBRARY_PATH"] {
            let Some(path) = std::env::var_os(name) else {
                continue;
            };
            let kept = std::env::split_paths(&path)
                .filter(|entry| !entry.starts_with(&job.install_dir))
                .collect::<Vec<_>>();
            if let Ok(path) = std::env::join_paths(kept) {
                command.env(name, path);
            }
        }
        command.env_remove(JOB_VARIABLE);
        command
    }
}

impl Host for System<'_> {
    fn wait_for_exit(&self, pid: u32, limit: Duration) -> bool {
        process::wait_for_exit(pid, limit)
    }

    #[cfg(windows)]
    fn install(&self, installer: &VerifiedFile, job: &Job) -> io::Result<i32> {
        use std::os::windows::process::CommandExt;
        let system = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
        let quoted = |path: &Path| {
            let path = path.display().to_string();
            format!("\"{}\"", path.trim_end_matches('\\'))
        };
        // msiexec reads its own command line: only the value may be quoted.
        let status = Command::new(Path::new(&system).join("System32").join("msiexec.exe"))
            .raw_arg("/i")
            .raw_arg(quoted(&installer.path))
            .raw_arg("/passive /norestart")
            .raw_arg(format!("INSTALLDIR={}", quoted(&job.install_dir)))
            .current_dir(self.updates)
            .status()?;
        status.code().ok_or_else(|| io::ErrorKind::Other.into())
    }

    /// The package knows its folder; the caller checks that the program is in it.
    #[cfg(target_os = "linux")]
    fn install(&self, installer: &VerifiedFile, job: &Job) -> io::Result<i32> {
        let feed = self.updates.join(FEED_FILE);
        crate::deb::install(&job.helper, &feed, installer, self.updates)
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn install(&self, _installer: &VerifiedFile, _job: &Job) -> io::Result<i32> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn installed_build(&self, job: &Job) -> Option<u64> {
        #[cfg(target_os = "linux")]
        if !crate::deb::installed_completely(&job.launcher) {
            return None;
        }
        program_build(&job.launcher)
    }

    fn first_start(&self, job: &Job, updates: &Path) -> io::Result<FirstStart> {
        let mut command = Self::program(job);
        command.env(JOB_VARIABLE, &job.id);
        let mut child = process::spawn_detached(&mut command, updates)?;
        let answer = || {
            if confirm_path(updates, &job.id).exists() {
                Some(FirstStart::Confirmed)
            } else if failure_path(updates, &job.id).exists() {
                Some(FirstStart::Refused)
            } else {
                None
            }
        };
        let end = std::time::Instant::now() + FIRST_START_LIMIT;
        loop {
            let ended = child.try_wait()?;
            // Asked after the exit, so an answer given just before it counts.
            match (answer(), ended) {
                (Some(FirstStart::Refused), None) => {}
                (Some(answer), _) => return Ok(answer),
                (None, Some(status)) if status.success() => return Ok(FirstStart::Undecided),
                (None, Some(_)) => return Ok(FirstStart::Crashed),
                (None, None) => {}
            }
            if std::time::Instant::now() >= end {
                return Ok(FirstStart::Undecided);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn start(&self, job: &Job) -> io::Result<()> {
        process::spawn_detached(&mut Self::program(job), self.updates).map(|_| ())
    }

    fn resume_after_logon(&self, enabled: bool) {
        let helper = std::env::current_exe().ok();
        process::resume_after_logon(
            helper
                .as_deref()
                .filter(|_| enabled)
                .map(|helper| (helper, self.updates)),
        );
    }

    fn show(&self, title: &str, text: &str) {
        process::show_message(title, text);
    }

    fn pause(&self, length: Duration) {
        std::thread::sleep(length);
    }
}
