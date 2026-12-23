//! Runs outside the program folder while the installer replaces it.
//! Usage: `ledgera-update-helper <updates folder>`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use ledgera_engine_updater::install::{System, run};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(updates) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return ExitCode::from(2);
    };
    match run(&updates, &System { updates: &updates }) {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
