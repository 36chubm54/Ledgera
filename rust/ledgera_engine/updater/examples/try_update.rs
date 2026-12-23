//! Installs an update the way the app does, for `tools/updater/try-update.ps1`:
//! `try_update <updates folder> <launcher> <ledger> <app lock> [spoil]`.
//!
//! With `spoil` the ledger is marked as written by a newer build after its copy
//! was made, so the new version refuses to open it and has to be taken back.

use ledgera_engine_updater::install::{Messages, build_number};
use ledgera_engine_updater::process::FileLock;
use ledgera_engine_updater::{PrepareRequest, Settings, Updater};
use std::path::PathBuf;
use std::time::Duration;

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [folder, launcher, ledger, app_lock, rest @ ..] = &args[..] else {
        panic!("four paths expected");
    };
    let program = launcher.parent().expect("program folder");
    let build = ledgera_engine_updater::install::program_build(launcher).expect("installed build");
    assert_eq!(build_number(&format!("3.0.{build}")), Some(build));
    let settings = Settings::built_in(
        folder.clone(),
        format!("3.0.{build}"),
        build,
        "windows-x64-msi".to_owned(),
        "beta".to_owned(),
    )
    .expect("a test key");
    let updater = Updater::new(settings).unwrap();
    updater.check(1).unwrap();
    updater.download().unwrap();
    // Held like the running app holds it.
    let lock = FileLock::wait(app_lock, Duration::from_secs(20))
        .unwrap()
        .expect("the app is closed");
    let copy = updater.new_copy_folder().unwrap().join("0-ledger.db");
    ledgera_engine_storage::copy_ledger(ledger.to_str().unwrap(), &copy).unwrap();
    updater
        .install(PrepareRequest {
            launcher: launcher.clone(),
            install_dir: program.to_owned(),
            helper: program.join("app/resources/ledgera-update-helper.exe"),
            processes: vec![std::process::id()],
            app_lock: app_lock.clone(),
            data: vec![(ledger.clone(), copy)],
            messages: Messages::default(),
        })
        .unwrap();
    if !rest.is_empty() {
        rusqlite::Connection::open(ledger)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
    }
    drop(lock);
}
