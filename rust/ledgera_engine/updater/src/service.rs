//! What the app asks for: check, download, skip, install, report the start.

use crate::download::Client;
use crate::install::{
    self, DataCopy, FEED_FILE, HELPER_LOCK, JOB_FILE, Job, Messages, Reason, Stage, VerifiedFile,
    Version,
};
use crate::manifest::{MAX_BYTES, Manifest, Release, ReleaseFile, SignedFeed, Trust};
use crate::process::{self, FileLock};
use crate::{Code, Error, Result, files};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

const STATE_FILE: &str = "state.json";
/// Read as a plain file: the GitHub API limits anonymous requests per address.
const FEED_ADDRESS: &str = "https://raw.githubusercontent.com/36chubm54/Ledgera/update-feed/";
const DAY: i64 = 24 * 60 * 60;
/// Sets of ledger copies kept, the new one included.
const KEPT_COPIES: usize = 3;
/// Room for the unpacked program and the installer's own copy of itself.
const INSTALL_ROOM: u64 = 4;

/// The running build and where its updates come from.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `Ledgera/updates` in the user's data folder.
    pub folder: PathBuf,
    pub version: String,
    pub build: u64,
    pub platform: String,
    pub channel: String,
    pub feed_url: String,
    pub trust: Trust,
    /// Off only in tests.
    pub https_only: bool,
}

impl Settings {
    /// Where releases come from. `None` while the project has no signing key.
    pub fn built_in(
        folder: PathBuf,
        version: String,
        build: u64,
        platform: String,
        channel: String,
    ) -> Option<Self> {
        let trust = Trust::built_in()?;
        let test = Trust::test_source();
        let address = test.map_or(FEED_ADDRESS, |(_, source)| source);
        let feed_url = format!("{address}{channel}.json");
        Some(Self {
            folder,
            version,
            build,
            platform,
            channel,
            feed_url,
            trust,
            https_only: test.is_none(),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// The highest manifest number seen, per channel.
    sequences: BTreeMap<String, u64>,
    channel: String,
    manifest: Option<Manifest>,
    /// What `manifest` was read from; the installation as root checks it again.
    feed: Option<SignedFeed>,
    last_check: Option<i64>,
    skipped: Option<u64>,
    manual_only: bool,
    reminded: Option<i64>,
    announced: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Nothing newer is known.
    UpToDate,
    /// A newer version can be downloaded.
    Available,
    Checking,
    Downloading,
    /// Downloaded and verified, waits for the user.
    Ready,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub release: Release,
    pub skipped: bool,
    /// Bytes to download in total, the installer of the running version included.
    pub size: u64,
    /// Whether the app can install it, or only open the release page.
    pub installable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub offer: Option<Offer>,
    pub downloaded: u64,
    pub last_check: Option<i64>,
    pub automatic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate,
    Available,
}

/// How the last installation ended, reported once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateResult {
    pub stage: Stage,
    pub from: Version,
    pub to: Version,
    pub reason: Option<Reason>,
}

/// What the app knows and the updater does not.
#[derive(Debug, Clone)]
pub struct PrepareRequest {
    pub launcher: PathBuf,
    pub install_dir: PathBuf,
    /// `ledgera-update-helper` inside the program folder.
    pub helper: PathBuf,
    pub processes: Vec<u32>,
    pub app_lock: PathBuf,
    /// Every ledger and the files that belong to them, with verified copies made
    /// a moment ago in the folder from [`Updater::new_copy_folder`].
    pub data: Vec<(PathBuf, PathBuf)>,
    pub messages: Messages,
}

pub struct Updater {
    settings: Settings,
    client: Client,
    state: Mutex<State>,
    /// One check or download at a time.
    checking: AtomicBool,
    downloading: AtomicBool,
    cancel: AtomicBool,
    downloaded: AtomicU64,
    /// The build whose files are downloaded.
    ready: AtomicU64,
}

/// Clears the flag of a running operation however it ends.
struct Running<'a>(&'a AtomicBool);

impl<'a> Running<'a> {
    fn start(flag: &'a AtomicBool) -> Result<Self> {
        if flag.swap(true, Ordering::AcqRel) {
            return Err(Error::new(Code::State, "the operation is already running"));
        }
        Ok(Self(flag))
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Updater {
    pub fn new(settings: Settings) -> Result<Self> {
        fs::create_dir_all(settings.folder.join("files"))
            .map_err(|error| Error::io("creating the update folder", &error))?;
        let mut state: State =
            files::read_json(&settings.folder.join(STATE_FILE)).unwrap_or_default();
        if state.channel != settings.channel {
            state.manifest = None;
            state.channel.clone_from(&settings.channel);
        }
        if state.manifest.is_some() && state.feed.is_none() {
            // Saved by a version that did not keep the signature: ask again.
            state.manifest = None;
            state.last_check = None;
        }
        let updater = Self {
            client: Client::new(settings.https_only),
            settings,
            state: Mutex::new(state),
            checking: AtomicBool::new(false),
            downloading: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            downloaded: AtomicU64::new(0),
            ready: AtomicU64::new(0),
        };
        // Only the size, to keep the start fast; the hash is checked before the installation.
        if let Ok(wanted) = updater.wanted_files()
            && wanted
                .iter()
                .all(|(file, path)| fs::metadata(path).is_ok_and(|meta| meta.len() == file.size))
        {
            updater.mark_ready();
        }
        Ok(updater)
    }

    pub fn status(&self) -> Status {
        let state = self.state();
        let offer = self.offer(&state);
        let ready = offer
            .as_ref()
            .is_some_and(|offer| self.ready.load(Ordering::Acquire) == offer.release.build);
        let phase = if self.downloading.load(Ordering::Acquire) {
            Phase::Downloading
        } else if self.checking.load(Ordering::Acquire) {
            Phase::Checking
        } else if ready {
            Phase::Ready
        } else if offer.is_some() {
            Phase::Available
        } else {
            Phase::UpToDate
        };
        Status {
            phase,
            offer,
            downloaded: self.downloaded.load(Ordering::Relaxed),
            last_check: state.last_check,
            automatic: !state.manual_only,
        }
    }

    /// Whether the daily check is due. A clock set back does not postpone it.
    pub fn check_due(&self, now: i64) -> bool {
        let state = self.state();
        !state.manual_only
            && state
                .last_check
                .is_none_or(|last| now - last >= DAY || last > now)
    }

    pub fn check(&self, now: i64) -> Result<CheckOutcome> {
        let _running = Running::start(&self.checking)?;
        let feed = self.client.fetch(&self.settings.feed_url, MAX_BYTES)?;
        let manifest = self.settings.trust.open(&feed, &self.settings.channel)?;
        let mut state = self.state();
        let seen = state.sequences.get(&self.settings.channel).copied();
        if seen.is_some_and(|seen| manifest.sequence < seen) {
            return Err(Error::new(
                Code::Untrusted,
                "the channel file is older than one already seen",
            ));
        }
        state
            .sequences
            .insert(self.settings.channel.clone(), manifest.sequence);
        state.manifest = Some(manifest);
        state.feed = serde_json::from_slice(&feed).ok();
        state.last_check = Some(now);
        self.save(&state)?;
        Ok(if self.offer(&state).is_some() {
            CheckOutcome::Available
        } else {
            CheckOutcome::UpToDate
        })
    }

    /// Download the offered version, and the running one to be able to return to it.
    pub fn download(&self) -> Result<()> {
        let _running = Running::start(&self.downloading)?;
        self.cancel.store(false, Ordering::Release);
        let wanted = self.wanted_files()?;
        let missing: u64 = wanted.iter().map(|(file, _)| file.size).sum();
        self.need_space(missing)?;
        let mut done = 0;
        for (file, path) in &wanted {
            self.client.download(file, path, &self.cancel, &|bytes| {
                self.downloaded.store(done + bytes, Ordering::Relaxed);
            })?;
            done += file.size;
        }
        self.remove_other_files(&wanted);
        self.mark_ready();
        Ok(())
    }

    pub fn cancel_download(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Stop or resume offering this version; an important one cannot be skipped.
    pub fn set_skipped(&self, build: u64, skipped: bool) -> Result<()> {
        let mut state = self.state();
        let important = self
            .newer(&state)
            .is_some_and(|release| release.build == build && release.important);
        if skipped && important {
            return Err(Error::new(
                Code::State,
                "an important update cannot be skipped",
            ));
        }
        state.skipped = skipped.then_some(build);
        self.save(&state)
    }

    pub fn set_automatic(&self, automatic: bool) -> Result<()> {
        let mut state = self.state();
        state.manual_only = !automatic;
        self.save(&state)
    }

    /// Whether to show the dialog about an important update now; at most once a day.
    pub fn take_reminder(&self, now: i64) -> bool {
        let mut state = self.state();
        let due = self.newer(&state).is_some_and(|release| release.important)
            && state
                .reminded
                .is_none_or(|last| now - last >= DAY || last > now);
        if due {
            state.reminded = Some(now);
            let _ = self.save(&state);
        }
        due
    }

    /// Whether to announce the offered version with a notification; once per version.
    pub fn take_announcement(&self) -> bool {
        let mut state = self.state();
        let Some(offer) = self.offer(&state).filter(|offer| !offer.skipped) else {
            return false;
        };
        let build = offer.release.build;
        let due = state.announced != Some(build);
        if due {
            state.announced = Some(build);
            let _ = self.save(&state);
        }
        due
    }

    /// An empty folder for the copies of one update; the oldest ones are removed.
    pub fn new_copy_folder(&self) -> Result<PathBuf> {
        let io = |error: std::io::Error| Error::io("preparing the update", &error);
        let all = self.settings.folder.join("data");
        // Fixed width: names sort by time.
        let folder = all.join(format!("before-update-{:015}", unique()));
        fs::create_dir_all(&folder).map_err(io)?;
        let mut sets = copy_folders(&all).map_err(io)?;
        sets.sort();
        let excess = sets.len().saturating_sub(KEPT_COPIES);
        for old in sets.drain(..excess) {
            let _ = fs::remove_dir_all(old);
        }
        Ok(folder)
    }

    /// Hand over to the helper. The app has to quit right after this.
    pub fn install(&self, request: PrepareRequest) -> Result<()> {
        let folder = &self.settings.folder;
        if self.status().phase != Phase::Ready {
            return Err(Error::new(Code::State, "the update is not downloaded yet"));
        }
        let feed = self.state().feed.clone();
        let wanted = self.wanted_files()?;
        let [(new, new_path), (old, old_path)] = &wanted[..] else {
            return Err(Error::new(Code::Unsupported, "there is no way back"));
        };
        let release = self
            .newer(&self.state())
            .ok_or_else(|| Error::new(Code::State, "there is no update"))?
            .clone();
        if install::program_build(&request.launcher) != Some(self.settings.build) {
            return Err(Error::new(Code::Unsupported, "this copy is not installed"));
        }
        // The installer empties the program folder, whatever else is in it.
        if request
            .data
            .iter()
            .map(|(original, _)| original)
            .chain([folder, &request.app_lock])
            .any(|path| is_inside(path, &request.install_dir))
        {
            return Err(Error::new(
                Code::DataInProgramFolder,
                "the ledger is inside the program folder",
            ));
        }
        let verified = |file: &ReleaseFile, path: &Path| VerifiedFile {
            path: path.to_owned(),
            size: file.size,
            sha256: file.sha256.clone(),
        };
        let installer = verified(new, new_path);
        let previous_installer = verified(old, old_path);
        if !installer.intact() || !previous_installer.intact() {
            self.ready.store(0, Ordering::Release);
            return Err(Error::new(Code::Corrupt, "the downloaded file was changed"));
        }
        self.need_space(new.size * INSTALL_ROOM)?;
        let io = |error: std::io::Error| Error::io("preparing the update", &error);
        // Not while an earlier helper still runs from this folder.
        let lock = FileLock::try_acquire(&folder.join(HELPER_LOCK))
            .map_err(io)?
            .ok_or_else(|| Error::new(Code::State, "an update is already running"))?;
        let helper = folder.join(request.helper.file_name().unwrap_or_default());
        fs::copy(&request.helper, &helper).map_err(io)?;
        // Packages do not always keep the permission.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).map_err(io)?;
        }
        let data = request
            .data
            .into_iter()
            .map(|(original, copy)| {
                let copy = VerifiedFile::describe(&copy)?;
                Ok(DataCopy { original, copy })
            })
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(io)?;
        let id = format!("{}-{}", release.build, unique());
        let job = Job {
            id,
            from: Version {
                version: self.settings.version.clone(),
                build: self.settings.build,
            },
            to: Version {
                version: release.version,
                build: release.build,
            },
            installer,
            previous_installer,
            install_dir: request.install_dir,
            launcher: request.launcher,
            helper: request.helper,
            processes: request.processes,
            app_lock: request.app_lock,
            data,
            messages: request.messages,
            stage: Stage::Prepared,
            starts: 0,
            reason: None,
            installer_code: None,
        };
        files::write_json(&folder.join(FEED_FILE), &feed)?;
        files::write_json(&folder.join(JOB_FILE), &job)?;
        drop(lock);
        let started = process::spawn_detached(Command::new(&helper).arg(folder), folder);
        if let Err(error) = started {
            files::remove_if_exists(&folder.join(JOB_FILE))?;
            return Err(io(error));
        }
        Ok(())
    }

    /// Called once the app has opened the ledger: the running version works.
    /// Tells how an installation ended, once, and clears up after it.
    pub fn confirm_started(&self) -> Result<Option<UpdateResult>> {
        let folder = &self.settings.folder;
        let path = folder.join(JOB_FILE);
        let Some(mut job) = files::read_json::<Job>(&path) else {
            return Ok(None);
        };
        if job.to.build == self.settings.build && !job.stage.finished() {
            // The helper may be waiting for this file; it finishes on its own.
            files::write_atomic(&install::confirm_path(folder, &job.id), b"ok")?;
            job.stage = Stage::Updated;
        }
        // The helper reports the end before it releases its lock.
        let helper = FileLock::wait(&folder.join(HELPER_LOCK), std::time::Duration::from_secs(5));
        let Ok(Some(_helper)) = helper else {
            return Ok(None);
        };
        if !job.stage.finished() {
            // The old version runs and no helper does: it was stopped early on.
            job.stage = Stage::NotInstalled;
            job.reason = Some(Reason::Interrupted);
        }
        process::resume_after_logon(None);
        for path in [
            path,
            install::confirm_path(folder, &job.id),
            install::failure_path(folder, &job.id),
        ] {
            files::remove_if_exists(&path)?;
        }
        if job.stage == Stage::RolledBack {
            // Not offered again until something newer comes out.
            let mut state = self.state();
            state.skipped = Some(job.to.build);
            self.save(&state)?;
        }
        Ok(Some(UpdateResult {
            stage: job.stage,
            from: job.from,
            to: job.to,
            reason: job.reason,
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, state: &State) -> Result<()> {
        files::write_json(&self.settings.folder.join(STATE_FILE), state)
    }

    fn newer<'a>(&self, state: &'a State) -> Option<&'a Release> {
        state
            .manifest
            .as_ref()
            .map(|manifest| &manifest.release)
            .filter(|release| release.build > self.settings.build)
            .filter(|release| release.file(&self.settings.platform).is_some())
    }

    fn offer(&self, state: &State) -> Option<Offer> {
        let release = self.newer(state)?;
        let files = self.release_files(state);
        Some(Offer {
            release: release.clone(),
            skipped: state.skipped == Some(release.build) && !release.important,
            size: files.iter().flatten().map(|file| file.size).sum(),
            installable: files.is_some(),
        })
    }

    /// The new installer and that of the running version.
    fn release_files<'a>(&self, state: &'a State) -> Option<[&'a ReleaseFile; 2]> {
        let platform = &self.settings.platform;
        let new = self.newer(state)?.file(platform)?;
        let old = state
            .manifest
            .as_ref()?
            .previous
            .iter()
            .find(|release| release.build == self.settings.build)?
            .file(platform)?;
        Some([new, old])
    }

    fn wanted_files(&self) -> Result<Vec<(ReleaseFile, PathBuf)>> {
        let state = self.state();
        if self.newer(&state).is_none() {
            return Err(Error::new(Code::State, "there is no update"));
        }
        let files = self.release_files(&state).ok_or_else(|| {
            Error::new(
                Code::Unsupported,
                "the running version is not in the channel, so it could not be restored",
            )
        })?;
        Ok(files
            .into_iter()
            .map(|file| (file.clone(), self.file_path(file)))
            .collect())
    }

    /// Part of the hash keeps files of the same name apart.
    fn file_path(&self, file: &ReleaseFile) -> PathBuf {
        let name = format!("{}-{}", &file.sha256[..8], file.name);
        self.settings.folder.join("files").join(name)
    }

    fn mark_ready(&self) {
        let build = self.newer(&self.state()).map_or(0, |release| release.build);
        self.ready.store(build, Ordering::Release);
    }

    /// Installers of versions that no longer matter, and unfinished parts.
    fn remove_other_files(&self, wanted: &[(ReleaseFile, PathBuf)]) {
        let Ok(entries) = fs::read_dir(self.settings.folder.join("files")) else {
            return;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if !wanted.iter().any(|(_, keep)| *keep == path) {
                let _ = fs::remove_file(path);
            }
        }
    }

    fn need_space(&self, bytes: u64) -> Result<()> {
        match process::free_space(&self.settings.folder) {
            Some(free) if free < bytes => {
                Err(Error::new(Code::DiskSpace, "not enough free disk space"))
            }
            _ => Ok(()),
        }
    }
}

/// Remove the ledger copies of earlier updates: the ledger is encrypted now, and
/// they are not. None is needed while the app runs well, except those of an update
/// that is not over: without them the helper could not take it back. An error means
/// that some are still there. `updates` is [`Settings::folder`].
pub fn forget_copies(updates: &Path) -> Result<()> {
    let failed = |error: &std::io::Error| Error::io("removing old copies", error);
    let job = files::read_json::<Job>(&updates.join(JOB_FILE));
    let needed = |set: &Path| {
        job.iter()
            .flat_map(|job| &job.data)
            .any(|data| data.copy.path.starts_with(set))
    };
    let mut result = Ok(());
    // One that is in use does not keep the others.
    for set in copy_folders(&updates.join("data")).map_err(|error| failed(&error))? {
        let removed = if needed(&set) {
            Err(std::io::ErrorKind::ResourceBusy.into())
        } else {
            fs::remove_dir_all(&set)
        };
        if let Err(error) = removed {
            result = Err(failed(&error));
        }
    }
    result
}

fn copy_folders(all: &Path) -> std::io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(all) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    Ok(entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("before-update-"))
        })
        .collect())
}

/// Called by a new version that cannot open the ledger: the helper brings the
/// previous one back. False when this start is not the first one after an
/// update, so nobody is waiting.
pub fn report_failed_start(updates: &Path) -> bool {
    std::env::var(install::JOB_VARIABLE).is_ok_and(|job| {
        files::read_json::<Job>(&updates.join(JOB_FILE)).is_some_and(|current| current.id == job)
            && files::write_atomic(&install::failure_path(updates, &job), b"failed").is_ok()
    })
}

/// Compared by the real location, so a link or another spelling does not hide it.
fn is_inside(path: &Path, folder: &Path) -> bool {
    let real = |path: &Path| {
        path.ancestors()
            .find_map(|part| {
                let rest = path.strip_prefix(part).ok()?;
                Some(fs::canonicalize(part).ok()?.join(rest))
            })
            .unwrap_or_else(|| path.to_owned())
    };
    let (path, folder) = (real(path), real(folder));
    path.starts_with(&folder)
}

fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis())
}
