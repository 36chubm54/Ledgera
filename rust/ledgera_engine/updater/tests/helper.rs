//! The helper with a pretended installer: every way an installation can end.

use ledgera_engine_updater::files;
use ledgera_engine_updater::install::{
    DataCopy, FirstStart, HELPER_LOCK, Host, JOB_FILE, Job, Messages, Reason, Stage, VerifiedFile,
    Version, build_number, confirm_path, program_build, run,
};
use ledgera_engine_updater::process::FileLock;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const OLD: u64 = 1;
const NEW: u64 = 2;

/// What one run of the installer does: its code and the build left behind.
type Outcome = (i32, Option<u64>);

struct Computer {
    folder: PathBuf,
    installed: Cell<Option<u64>>,
    installer: RefCell<VecDeque<Outcome>>,
    starts: RefCell<VecDeque<FirstStart>>,
    log: RefCell<Vec<String>>,
}

impl Computer {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("ledgera-helper-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        for (file, content) in [
            ("new.msi", "new installer"),
            ("old.msi", "old installer"),
            ("copy.db", "ledger before"),
            ("ledger.db", "ledger before"),
            ("second.db", "second before"),
            ("second-copy.db", "second before"),
        ] {
            fs::write(folder.join(file), content).unwrap();
        }
        let version = |build| Version {
            version: format!("3.0.{build}"),
            build,
        };
        let known = |file: &str| VerifiedFile::describe(&folder.join(file)).unwrap();
        let job = Job {
            id: "2-test".to_owned(),
            from: version(OLD),
            to: version(NEW),
            installer: known("new.msi"),
            previous_installer: known("old.msi"),
            install_dir: folder.join("program"),
            launcher: folder.join("program/Ledgera.exe"),
            helper: folder.join("program/helper"),
            processes: vec![1],
            app_lock: folder.join("app.lock"),
            data: vec![
                DataCopy {
                    original: folder.join("ledger.db"),
                    copy: known("copy.db"),
                },
                DataCopy {
                    original: folder.join("second.db"),
                    copy: known("second-copy.db"),
                },
            ],
            messages: Messages {
                title: "title".to_owned(),
                restart_needed: "restart".to_owned(),
                lost: "lost".to_owned(),
                password_again: String::new(),
            },
            stage: Stage::Prepared,
            starts: 0,
            reason: None,
            installer_code: None,
        };
        files::write_json(&folder.join(JOB_FILE), &job).unwrap();
        Self {
            folder,
            installed: Cell::new(Some(OLD)),
            installer: RefCell::default(),
            starts: RefCell::default(),
            log: RefCell::default(),
        }
    }

    fn installs(self, outcomes: &[Outcome]) -> Self {
        self.installer.borrow_mut().extend(outcomes);
        self
    }

    fn starts(self, outcomes: &[FirstStart]) -> Self {
        self.starts.borrow_mut().extend(outcomes);
        self
    }

    fn run(&self) -> (Stage, Option<Reason>, String) {
        let stage = run(&self.folder, self).unwrap();
        let job = self.job();
        assert_eq!(job.stage, stage);
        (stage, job.reason, self.log.take().join(" "))
    }

    fn job(&self) -> Job {
        files::read_json(&self.folder.join(JOB_FILE)).unwrap()
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.folder.join(name)).ok()
    }

    fn say(&self, text: impl Into<String>) {
        self.log.borrow_mut().push(text.into());
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Host for Computer {
    fn wait_for_exit(&self, _pid: u32, _limit: Duration) -> bool {
        self.say("wait");
        true
    }

    fn install(&self, installer: &VerifiedFile, _job: &Job) -> io::Result<i32> {
        self.say(installer.path.file_stem().unwrap().to_str().unwrap());
        assert!(
            FileLock::try_acquire(&self.folder.join("app.lock"))
                .unwrap()
                .is_none()
                || cfg!(unix),
            "the app cannot be opened while it is being replaced"
        );
        let (code, left) = self.installer.borrow_mut().pop_front().unwrap();
        self.installed.set(left);
        Ok(code)
    }

    fn installed_build(&self, _job: &Job) -> Option<u64> {
        self.installed.get()
    }

    fn first_start(&self, _job: &Job, _updates: &Path) -> io::Result<FirstStart> {
        self.say("first-start");
        fs::write(self.folder.join("ledger.db"), "ledger changed").unwrap();
        fs::write(self.folder.join("second.db"), "second changed").unwrap();
        fs::write(self.folder.join("ledger.db-journal"), "journal").unwrap();
        Ok(self.starts.borrow_mut().pop_front().unwrap())
    }

    fn start(&self, _job: &Job) -> io::Result<()> {
        self.say("start");
        Ok(())
    }

    fn resume_after_logon(&self, enabled: bool) {
        self.say(if enabled { "resume-on" } else { "resume-off" });
    }

    fn show(&self, _title: &str, text: &str) {
        self.say(format!("show:{text}"));
    }

    fn pause(&self, _length: Duration) {
        self.say("pause");
    }
}

#[test]
fn a_confirmed_update_is_finished() {
    let computer = Computer::new("ok")
        .installs(&[(1618, Some(OLD)), (0, Some(NEW))])
        .starts(&[FirstStart::Confirmed]);
    let (stage, reason, log) = computer.run();
    assert_eq!((stage, reason), (Stage::Updated, None));
    assert_eq!(log, "wait resume-on new pause new first-start resume-off");
    assert_eq!(computer.read("ledger.db").unwrap(), "ledger changed");
}

#[test]
fn a_refused_or_cancelled_installation_opens_the_old_version() {
    let computer = Computer::new("cancel").installs(&[(1602, Some(OLD))]);
    let (stage, reason, log) = computer.run();
    assert_eq!(stage, Stage::NotInstalled);
    assert_eq!(reason, Some(Reason::InstallerCancelled));
    assert!(log.ends_with("start"));

    let computer = Computer::new("damaged");
    fs::write(computer.folder.join("new.msi"), "something else").unwrap();
    let (stage, reason, log) = computer.run();
    assert_eq!(stage, Stage::NotInstalled);
    assert_eq!(reason, Some(Reason::FilesDamaged));
    assert_eq!(log, "wait resume-off start");
}

#[test]
fn a_failure_that_removed_the_program_brings_it_back() {
    let computer = Computer::new("failed").installs(&[(1603, None), (0, Some(OLD))]);
    let (stage, reason, log) = computer.run();
    assert_eq!(stage, Stage::RolledBack);
    assert_eq!(reason, Some(Reason::InstallerFailed));
    assert_eq!(log, "wait resume-on new old resume-off start");
    // The new version never ran, so the ledger was left alone.
    assert_eq!(computer.read("ledger.db").unwrap(), "ledger before");
    assert_eq!(computer.read("ledger.db.from-update-2-test"), None);
}

#[test]
fn a_version_that_does_not_start_is_replaced_with_its_ledger() {
    let computer = Computer::new("crash")
        .installs(&[(0, Some(NEW)), (0, Some(OLD))])
        .starts(&[FirstStart::Crashed, FirstStart::Crashed]);
    let (stage, reason, log) = computer.run();
    assert_eq!(stage, Stage::RolledBack);
    assert_eq!(reason, Some(Reason::DidNotStart));
    assert_eq!(
        log,
        "wait resume-on new first-start first-start old resume-off start"
    );
    assert_eq!(computer.read("ledger.db").unwrap(), "ledger before");
    assert_eq!(computer.read("second.db").unwrap(), "second before");
    assert_eq!(computer.read("ledger.db-journal"), None);
    // What the new version wrote is kept aside.
    assert_eq!(
        computer.read("ledger.db.from-update-2-test").unwrap(),
        "ledger changed"
    );
    assert_eq!(
        computer
            .read("ledger.db.from-update-2-test-journal")
            .unwrap(),
        "journal"
    );
}

#[test]
fn a_version_that_cannot_open_the_ledger_is_not_tried_twice() {
    let computer = Computer::new("refused")
        .installs(&[(0, Some(NEW)), (0, Some(OLD))])
        .starts(&[FirstStart::Refused]);
    let (stage, reason, _) = computer.run();
    assert_eq!(stage, Stage::RolledBack);
    assert_eq!(reason, Some(Reason::LedgerNotOpened));
}

#[test]
fn a_password_needed_again_is_announced_and_asked_for_twice() {
    let computer = Computer::new("password")
        .installs(&[(0, Some(NEW)), (1602, Some(NEW)), (0, Some(OLD))])
        .starts(&[FirstStart::Refused]);
    let mut job = computer.job();
    job.messages.password_again = "again".to_owned();
    files::write_json(&computer.folder.join(JOB_FILE), &job).unwrap();
    let (stage, _, log) = computer.run();
    assert_eq!(stage, Stage::RolledBack);
    assert_eq!(
        log,
        "wait resume-on new first-start show:again old old resume-off start"
    );
}

#[test]
fn a_version_closed_normally_is_kept() {
    let computer = Computer::new("closed")
        .installs(&[(0, Some(NEW))])
        .starts(&[FirstStart::Undecided]);
    let (stage, _, log) = computer.run();
    assert_eq!(stage, Stage::Starting);
    assert!(log.ends_with("first-start resume-off"));
    assert_eq!(computer.read("ledger.db").unwrap(), "ledger changed");
}

#[test]
fn an_interrupted_update_continues() {
    // Switched off while the program was gone.
    let computer = Computer::new("power")
        .installs(&[(0, Some(NEW))])
        .starts(&[FirstStart::Confirmed]);
    let mut job = computer.job();
    job.stage = Stage::Installing;
    files::write_json(&computer.folder.join(JOB_FILE), &job).unwrap();
    computer.installed.set(None);
    assert_eq!(computer.run().0, Stage::Updated);

    // Switched off in the middle of the way back.
    let computer = Computer::new("power-back").installs(&[(0, Some(OLD))]);
    let mut job = computer.job();
    job.stage = Stage::RollingBack;
    job.starts = 2;
    job.reason = Some(Reason::DidNotStart);
    files::write_json(&computer.folder.join(JOB_FILE), &job).unwrap();
    computer.installed.set(None);
    fs::rename(
        computer.folder.join("ledger.db"),
        computer.folder.join("ledger.db.from-update-2-test"),
    )
    .unwrap();
    let (stage, reason, _) = computer.run();
    assert_eq!(stage, Stage::RolledBack);
    assert_eq!(reason, Some(Reason::DidNotStart));
    assert_eq!(computer.read("ledger.db").unwrap(), "ledger before");
    // Running the helper once more changes nothing.
    assert_eq!(computer.run().2, "resume-off");
}

#[test]
fn a_needed_restart_is_announced_and_continued() {
    let computer = Computer::new("restart")
        .installs(&[(3010, None)])
        .starts(&[FirstStart::Confirmed]);
    let (stage, _, log) = computer.run();
    assert_eq!(stage, Stage::Installing);
    assert!(log.ends_with("show:restart"));
    computer.installed.set(Some(NEW));
    assert_eq!(computer.run().0, Stage::Updated);
}

#[test]
fn a_lost_program_is_admitted() {
    let computer = Computer::new("lost").installs(&[(1603, None), (1603, None)]);
    let (stage, _, log) = computer.run();
    assert_eq!(stage, Stage::Lost);
    assert!(log.ends_with("resume-off show:lost"));
}

#[test]
fn a_confirmation_given_before_the_helper_came_back_counts() {
    let computer = Computer::new("early");
    let mut job = computer.job();
    job.stage = Stage::Starting;
    job.starts = 1;
    files::write_json(&computer.folder.join(JOB_FILE), &job).unwrap();
    computer.installed.set(Some(NEW));
    fs::write(confirm_path(&computer.folder, &job.id), "ok").unwrap();
    assert_eq!(computer.run().0, Stage::Updated);
}

#[test]
fn the_installed_build_is_read_from_the_program() {
    let computer = Computer::new("cfg");
    let program = computer.folder.join("program");
    let launcher = program.join("Ledgera.exe");
    fs::create_dir_all(program.join("app")).unwrap();
    fs::write(
        program.join("app/Ledgera.cfg"),
        "[JavaOptions]\njava-options=-Djpackage.app-version=3.0.57\n",
    )
    .unwrap();
    assert_eq!(program_build(&launcher), None, "the program itself is gone");
    fs::write(&launcher, "").unwrap();
    assert_eq!(program_build(&launcher), Some(57));
    assert_eq!(build_number("3.0"), None);
    assert_eq!(build_number("3.0.5.1"), None);
    assert!(
        FileLock::try_acquire(&computer.folder.join(HELPER_LOCK))
            .unwrap()
            .is_some()
    );
}

/// The program itself: CI runs this as a user, a container often as root.
#[cfg(target_os = "linux")]
#[test]
fn as_root_the_helper_does_not_touch_the_updates_folder() {
    let folder = std::env::temp_dir().join(format!("ledgera-helper-root-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ledgera-update-helper"))
        .arg(&folder)
        .output()
        .unwrap();
    let is_root = ledgera_engine_updater::deb::is_root();
    assert!(!output.status.success(), "there is no job in the folder");
    assert_eq!(folder.join(HELPER_LOCK).exists(), !is_root);
    let refusal = String::from_utf8_lossy(&output.stderr).contains("may run as root");
    assert_eq!(refusal, is_root);
    fs::remove_dir_all(&folder).unwrap();
}
