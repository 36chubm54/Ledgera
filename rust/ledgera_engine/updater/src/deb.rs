//! Installing a `.deb`, which only root may do.
//!
//! The helper starts itself again through `pkexec`, so the desktop asks for the
//! administrator's password. The part that runs as root does one thing: it
//! copies the package where nobody else can write, compares the copy with the
//! hash it was given and hands it to apt.

use crate::files;
use crate::install::{INSTALLER_CANCELLED, VerifiedFile};
use std::fs::{self, DirBuilder, File};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// First argument of the helper when it runs as root.
pub const INSTALL_ARGUMENT: &str = "--install-package";
const LOG_FILE: &str = "installer.log";
/// What pkexec answers when the password dialog was closed.
const DISMISSED: i32 = 126;
const FAILED: u8 = 1;

/// Ask for the password and install; returns an exit code like the Windows installer's.
pub(crate) fn install(package: &VerifiedFile, updates: &Path) -> io::Result<i32> {
    let log = File::create(updates.join(LOG_FILE))?;
    let status = Command::new("/usr/bin/pkexec")
        .arg(std::env::current_exe()?)
        .arg(INSTALL_ARGUMENT)
        .arg(&package.path)
        .arg(package.size.to_string())
        .arg(&package.sha256)
        .current_dir(updates)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?;
    match status.code() {
        Some(DISMISSED) => Ok(INSTALLER_CANCELLED),
        Some(code) => Ok(code),
        None => Err(io::ErrorKind::Interrupted.into()),
    }
}

/// The part that runs as root: `<package> <size> <sha256>`. Returns the exit code.
pub fn install_as_root(arguments: &[String]) -> u8 {
    let [package, size, sha256] = arguments else {
        return FAILED;
    };
    let Ok(size) = size.parse() else {
        return FAILED;
    };
    match PrivateFolder::new() {
        Ok(folder) => match install_copy(Path::new(package), size, sha256, &folder.0) {
            Ok(true) => 0,
            Ok(false) => FAILED,
            Err(error) => {
                eprintln!("the package could not be installed: {}", error.kind());
                FAILED
            }
        },
        Err(error) => {
            eprintln!("no private folder: {}", error.kind());
            FAILED
        }
    }
}

fn install_copy(package: &Path, size: u64, sha256: &str, folder: &Path) -> io::Result<bool> {
    let copy = folder.join("ledgera.deb");
    fs::copy(package, &copy)?;
    if !files::matches(&copy, size, sha256) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Finishes what a power cut left half done; apt refuses to work before that.
    let _ = quiet("/usr/bin/dpkg")
        .args(["--force-confdef", "--configure", "-a"])
        .status();
    Ok(quiet("/usr/bin/apt-get")
        .args(["install", "--yes", "--reinstall", "--allow-downgrades"])
        // Another installation gets time to finish.
        .args(["-o", "DPkg::Lock::Timeout=120"])
        .arg(&copy)
        .status()?
        .success())
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env("DEBIAN_FRONTEND", "noninteractive")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null());
    command
}

/// Only root can look inside; removed when the installation is over.
struct PrivateFolder(PathBuf);

impl PrivateFolder {
    fn new() -> io::Result<Self> {
        let path = PathBuf::from(format!("/var/tmp/ledgera-update-{}", std::process::id()));
        // Fails when the name is taken, so nobody can prepare the folder.
        DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Whether dpkg finished installing the package `file` belongs to. An
/// interrupted installation can leave files of both versions.
pub(crate) fn installed_completely(file: &Path) -> bool {
    let query = |arguments: &[&std::ffi::OsStr]| {
        let output = Command::new("/usr/bin/dpkg-query")
            .args(arguments)
            .env("LC_ALL", "C.UTF-8")
            .stderr(Stdio::null())
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let Some(owner) = query(&["--search".as_ref(), file.as_os_str()]) else {
        return false;
    };
    let Some((package, _)) = owner.split_once(": ") else {
        return false;
    };
    query(&[
        "--show".as_ref(),
        "--showformat=${Status}".as_ref(),
        package.as_ref(),
    ])
    .is_some_and(|status| status == "install ok installed")
}
