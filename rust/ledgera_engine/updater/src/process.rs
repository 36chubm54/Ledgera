//! What the updater needs from the operating system.

use std::fs::File;
use std::io;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// A lock on a file, held until the value is dropped or the process ends.
pub struct FileLock {
    _file: File,
}

impl FileLock {
    /// `None` when another process holds it. The lock excludes the one the app
    /// takes through Java's `FileChannel.tryLock` on the same file.
    pub fn try_acquire(path: &Path) -> io::Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)?;
        Ok(platform::try_lock(&file)?.then_some(Self { _file: file }))
    }

    pub fn wait(path: &Path, limit: Duration) -> io::Result<Option<Self>> {
        let end = Instant::now() + limit;
        loop {
            if let Some(lock) = Self::try_acquire(path)? {
                return Ok(Some(lock));
            }
            if Instant::now() >= end {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Start a program that outlives this one and does not hold its folder open.
pub fn spawn_detached(command: &mut Command, folder: &Path) -> io::Result<Child> {
    command
        .current_dir(folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    platform::detach(command);
    command.spawn()
}

pub use platform::{free_space, resume_after_logon, show_message, wait_for_exit};

#[cfg(unix)]
mod platform {
    use super::{Command, File, io};
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// Java locks with `fcntl`, which does not see `flock` (what `File::try_lock` uses).
    pub fn try_lock(file: &File) -> io::Result<bool> {
        // SAFETY: a zeroed `flock` is a valid value, and the descriptor is open.
        let result = unsafe {
            let mut lock: libc::flock = std::mem::zeroed();
            lock.l_type = libc::F_WRLCK as _;
            lock.l_whence = libc::SEEK_SET as _;
            libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock)
        };
        if result == 0 {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::EACCES | libc::EAGAIN) => Ok(false),
            _ => Err(error),
        }
    }

    pub fn detach(command: &mut Command) {
        command.process_group(0);
    }

    pub fn wait_for_exit(pid: u32, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        // SAFETY: signal 0 only asks whether the process exists.
        while unsafe { libc::kill(pid.cast_signed(), 0) } == 0 {
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    }

    pub fn free_space(folder: &Path) -> Option<u64> {
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: the path is NUL-terminated and the result is only read on success.
        unsafe {
            let mut stat: libc::statvfs = std::mem::zeroed();
            (libc::statvfs(path.as_ptr(), &mut stat) == 0).then(|| stat.f_bavail * stat.f_frsize)
        }
    }

    /// Start `command` with its argument at the next logon, or no longer.
    pub fn resume_after_logon(command: Option<(&Path, &Path)>) {
        let settings = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")));
        let Some(folder) = settings.map(|settings| settings.join("autostart")) else {
            return;
        };
        let entry = folder.join("ledgera-update.desktop");
        let _ = match command {
            Some((program, argument)) => std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(entry, autostart_entry(program, argument))),
            None => std::fs::remove_file(entry),
        };
    }

    /// The delay lets the desktop start the part that asks for passwords.
    pub(super) fn autostart_entry(program: &Path, argument: &Path) -> String {
        let quoted = |path: &Path| {
            let mut text = String::from("\"");
            for symbol in path.to_string_lossy().chars() {
                match symbol {
                    // Escaped once for the quotes and once more for the file format.
                    '"' | '`' | '$' => text.extend(["\\\\", &symbol.to_string()]),
                    '\\' => text.push_str("\\\\\\\\"),
                    '%' => text.push_str("%%"),
                    _ => text.push(symbol),
                }
            }
            text + "\""
        };
        format!(
            "[Desktop Entry]\nType=Application\nName=Ledgera\nExec={} {}\nNoDisplay=true\nX-GNOME-Autostart-Delay=10\n",
            quoted(program),
            quoted(argument),
        )
    }

    /// With the first of the usual tools that is installed; returns when it is closed.
    pub fn show_message(title: &str, text: &str) {
        let tools: [(&str, &[&str]); 3] = [
            (
                "zenity",
                &["--info", "--no-markup", "--title", title, "--text", text],
            ),
            ("kdialog", &["--title", title, "--msgbox", text]),
            ("notify-send", &["--app-name", "Ledgera", title, text]),
        ];
        for (tool, arguments) in tools {
            if Command::new(tool).args(arguments).status().is_ok() {
                return;
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::{Command, File, io};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS, OpenProcess, PROCESS_SYNCHRONIZE,
        WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONINFORMATION, MB_SETFOREGROUND, MessageBoxW,
    };

    fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    pub fn try_lock(file: &File) -> io::Result<bool> {
        match file.try_lock() {
            Ok(()) => Ok(true),
            Err(std::fs::TryLockError::WouldBlock) => Ok(false),
            Err(std::fs::TryLockError::Error(error)) => Err(error),
        }
    }

    pub fn detach(command: &mut Command) {
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    pub fn wait_for_exit(pid: u32, limit: Duration) -> bool {
        let millis = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is checked before use and closed once.
        unsafe {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if handle.is_null() {
                return true;
            }
            let ended = WaitForSingleObject(handle, millis) == WAIT_OBJECT_0;
            CloseHandle(handle);
            ended
        }
    }

    pub fn free_space(folder: &Path) -> Option<u64> {
        let path = wide(folder);
        let mut free = 0u64;
        // SAFETY: the path is NUL-terminated and `free` outlives the call.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }

    /// Continue with `helper job` at the next logon, in case the computer is
    /// switched off while the old program is gone and the new one is not there
    /// yet. `None` takes the entry back.
    pub fn resume_after_logon(command: Option<(&Path, &Path)>) {
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\RunOnce");
        let name = wide("LedgeraUpdate");
        // SAFETY: every string is NUL-terminated and the size covers the value.
        unsafe {
            if let Some((helper, job)) = command {
                let value = wide(format!("\"{}\" \"{}\"", helper.display(), job.display()));
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    u32::try_from(value.len() * 2).unwrap_or(0),
                );
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
            }
        }
    }

    pub fn show_message(title: &str, text: &str) {
        let (title, text) = (wide(title), wide(text));
        // SAFETY: both strings are NUL-terminated; no owner window is needed.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONINFORMATION | MB_SETFOREGROUND,
            );
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;

    #[test]
    fn a_path_with_any_symbols_survives_the_autostart_file() {
        let entry =
            super::platform::autostart_entry(Path::new("/home/Имя Ф/helper"), Path::new("/a%b$c"));
        assert!(
            entry.contains("\nExec=\"/home/Имя Ф/helper\" \"/a%%b\\\\$c\"\n"),
            "{entry}"
        );
    }
}
