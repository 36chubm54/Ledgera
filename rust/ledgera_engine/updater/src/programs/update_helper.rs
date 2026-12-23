//! Runs outside the program folder while the installer replaces it.
//! Usage: `ledgera-update-helper <updates folder>`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use ledgera_engine_updater::install::{System, run};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        use ledgera_engine_updater::deb;
        let mut arguments = std::env::args_os().skip(1);
        if arguments
            .next()
            .is_some_and(|first| first == deb::INSTALL_ARGUMENT)
        {
            let rest: Vec<_> = arguments
                .map(|value| value.to_string_lossy().into_owned())
                .collect();
            return ExitCode::from(deb::install_as_root(&rest));
        }
    }
    let Some(updates) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return ExitCode::from(2);
    };
    match run(&updates, &System { updates: &updates }) {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
