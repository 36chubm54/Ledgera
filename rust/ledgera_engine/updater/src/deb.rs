//! Installing a `.deb`, which only root may do.
//!
//! The helper of the installed program is started through `pkexec`, so the
//! desktop asks for the administrator's password. Never the copy in the updates
//! folder: any program of the user could replace that one and be root after the
//! password. For the same reason the part that runs as root believes nothing it
//! is told. It takes a channel file and a package, copies the package where
//! nobody else can write, and hands it to apt only when the channel file is
//! signed with a key built into this program and lists exactly that package.

use crate::files;
use crate::install::{INSTALLER_CANCELLED, VerifiedFile};
use crate::manifest::{MAX_BYTES, Trust};
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// First argument of the helper when it runs as root.
pub const INSTALL_ARGUMENT: &str = "--install-package";
const PLATFORM: &str = "linux-x64-deb";
const LOG_FILE: &str = "installer.log";
/// What pkexec answers when the password dialog was closed.
const DISMISSED: i32 = 126;
const FAILED: u8 = 1;

/// Ask for the password and install; returns an exit code like the Windows installer's.
/// `helper` is the one in the program folder, `feed` the signed channel file.
pub(crate) fn install(
    helper: &Path,
    feed: &Path,
    package: &VerifiedFile,
    updates: &Path,
) -> io::Result<i32> {
    let helper = fs::canonicalize(helper)?;
    if !only_root_can_change(&helper)? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let log = File::create(updates.join(LOG_FILE))?;
    let status = Command::new("/usr/bin/pkexec")
        .arg(helper)
        .arg(INSTALL_ARGUMENT)
        .arg(feed)
        .arg(&package.path)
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

/// Whether the file and every folder above it belong to root and nobody else
/// may write there. `path` has no links in it.
fn only_root_can_change(path: &Path) -> io::Result<bool> {
    for part in path.ancestors() {
        let meta = fs::symlink_metadata(part)?;
        if meta.uid() != 0 || meta.mode() & 0o022 != 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether this process has the rights of root, however it got them.
pub fn is_root() -> bool {
    // SAFETY: the call takes nothing and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

/// The part that runs as root: `<channel file> <package>`. Returns the exit code.
pub fn install_as_root(arguments: &[PathBuf]) -> u8 {
    let ([feed, package], Some(trust)) = (arguments, Trust::built_in()) else {
        return FAILED;
    };
    let installed = PrivateFolder::new().and_then(|folder| {
        let copy = signed_copy(&trust, feed, package, &folder.0)?;
        apt_install(&copy)
    });
    match installed {
        Ok(true) => 0,
        Ok(false) => FAILED,
        Err(error) => {
            eprintln!("the package could not be installed: {}", error.kind());
            FAILED
        }
    }
}

/// Copies `package` into `folder`, if the signed channel file lists it.
fn signed_copy(trust: &Trust, feed: &Path, package: &Path, folder: &Path) -> io::Result<PathBuf> {
    let refused = || io::Error::from(io::ErrorKind::InvalidData);
    let mut text = Vec::new();
    File::open(feed)?.take(MAX_BYTES).read_to_end(&mut text)?;
    let manifest = trust.read(&text).map_err(|_| refused())?;
    let known: Vec<_> = std::iter::once(&manifest.release)
        .chain(&manifest.previous)
        .filter_map(|release| release.file(PLATFORM))
        .collect();
    let largest = known.iter().map(|file| file.size).max().unwrap_or(0);
    let copy = folder.join("ledgera.deb");
    // One byte more than any of them: a longer file is refused, not copied whole.
    io::copy(
        &mut File::open(package)?.take(largest.saturating_add(1)),
        &mut File::create(&copy)?,
    )?;
    let size = fs::metadata(&copy)?.len();
    let sha256 = files::sha256_file(&copy)?;
    known
        .iter()
        .any(|file| file.size == size && file.sha256.eq_ignore_ascii_case(&sha256))
        .then_some(copy)
        .ok_or_else(refused)
}

fn apt_install(package: &Path) -> io::Result<bool> {
    // Finishes what a power cut left half done; apt refuses to work before that.
    let _ = quiet("/usr/bin/dpkg")
        .args(["--force-confdef", "--configure", "-a"])
        .status();
    Ok(quiet("/usr/bin/apt-get")
        .args(["install", "--yes", "--reinstall", "--allow-downgrades"])
        // Another installation gets time to finish.
        .args(["-o", "DPkg::Lock::Timeout=120"])
        .arg(package)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{FORMAT, Manifest, PRODUCT, Release, ReleaseFile, SignedFeed};
    use minisign::KeyPair;
    use std::os::unix::fs::PermissionsExt;

    const SOURCE: &str = "https://example.com/";

    fn release(build: u64, content: &[u8], folder: &Path) -> Release {
        let path = folder.join("content");
        fs::write(&path, content).unwrap();
        Release {
            version: format!("3.0.{build}"),
            build,
            published_at: String::new(),
            page: SOURCE.to_owned(),
            important: false,
            reason: Default::default(),
            notes: Default::default(),
            files: vec![ReleaseFile {
                platform: PLATFORM.to_owned(),
                name: format!("{build}.deb"),
                size: content.len() as u64,
                sha256: files::sha256_file(&path).unwrap(),
                url: format!("{SOURCE}{build}.deb"),
            }],
        }
    }

    fn feed(key: &KeyPair, releases: [Release; 2]) -> Vec<u8> {
        let [release, previous] = releases;
        let manifest = serde_json::to_string(&Manifest {
            format: FORMAT,
            product: PRODUCT.to_owned(),
            channel: "beta".to_owned(),
            sequence: 1,
            release,
            previous: vec![previous],
        })
        .unwrap();
        let signature = minisign::sign(None, &key.sk, manifest.as_bytes(), None, None)
            .unwrap()
            .into_string();
        serde_json::to_vec(&SignedFeed {
            manifest,
            signature,
        })
        .unwrap()
    }

    #[test]
    fn root_takes_only_packages_from_a_signed_channel_file() {
        let folder =
            std::env::temp_dir().join(format!("ledgera-signed-copy-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let [ours, theirs] = [(); 2].map(|()| {
            KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap()
        });
        let trust = Trust {
            keys: vec![ours.pk.to_base64()],
            release_prefix: SOURCE.to_owned(),
        };
        let releases = || [release(2, b"new", &folder), release(1, b"older", &folder)];
        let offer = |key: &KeyPair, package: &[u8]| {
            fs::write(folder.join("feed"), feed(key, releases())).unwrap();
            fs::write(folder.join("package"), package).unwrap();
            signed_copy(
                &trust,
                &folder.join("feed"),
                &folder.join("package"),
                &folder,
            )
            .map(|copy| fs::read(copy).unwrap())
            .map_err(|error| error.kind())
        };
        let refused = Err(io::ErrorKind::InvalidData);
        assert_eq!(offer(&ours, b"new"), Ok(b"new".to_vec()));
        assert_eq!(
            offer(&ours, b"older"),
            Ok(b"older".to_vec()),
            "the way back"
        );
        assert_eq!(offer(&ours, b"bad"), refused, "same size, other content");
        assert_eq!(offer(&ours, b"new and more"), refused);
        assert_eq!(offer(&theirs, b"new"), refused, "signed by someone else");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_helper_the_user_could_replace_is_not_started_as_root() {
        assert!(only_root_can_change(Path::new("/usr/bin")).unwrap());
        let folder =
            std::env::temp_dir().join(format!("ledgera-user-helper-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let helper = folder.join("helper");
        fs::write(&helper, "").unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
        // Whoever runs the test, everyone may write to the folder for temporary files.
        assert!(!only_root_can_change(&fs::canonicalize(&helper).unwrap()).unwrap());
        fs::remove_dir_all(&folder).unwrap();
    }
}
