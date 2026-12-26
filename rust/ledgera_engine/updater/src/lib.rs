//! In-app updates of the Kotlin desktop client.
//!
//! * [`manifest`]: the signed channel file and the rules for trusting it.
//! * [`download`]: resumable download checked by size and SHA-256.
//! * [`Updater`]: check, download and hand over to the installer; keeps its
//!   progress in `updates/state.json`, so a crash at any point is recovered.
//! * [`install`]: what the separate helper process does after the app has quit:
//!   run the installer, watch the first launch, bring the old version back.
//!
//! The crate knows nothing about the ledger: the caller hands over a verified
//! copy of it before an installation. See `docs/updater.md`.

#[cfg(target_os = "linux")]
pub mod deb;
pub mod download;
pub mod files;
pub mod install;
pub mod manifest;
pub mod process;
mod service;

pub use service::{
    CheckOutcome, Offer, Phase, PrepareRequest, Settings, Status, UpdateResult, Updater,
    forget_copies, report_failed_start,
};

/// Errors are short English messages without paths; the UI maps `[update:code]`.
pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong, in the terms the UI explains it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub code: Code,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// No connection, a timeout or a server error: worth another try later.
    Network,
    /// The channel file is not signed with a known key, is malformed or older than one seen before.
    Untrusted,
    /// The downloaded file does not match the channel file.
    Corrupt,
    /// Not enough space for the installer and the ledger copy.
    DiskSpace,
    /// The update folder cannot be read or written.
    Io,
    /// The user stopped the download.
    Cancelled,
    /// Another operation runs, or the step does not fit the current state.
    State,
    /// This build or platform cannot install updates by itself.
    Unsupported,
    /// The ledger lies in the program folder, which the installer empties.
    DataInProgramFolder,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Untrusted => "untrusted",
            Self::Corrupt => "corrupt",
            Self::DiskSpace => "disk_space",
            Self::Io => "io",
            Self::Cancelled => "cancelled",
            Self::State => "state",
            Self::Unsupported => "unsupported",
            Self::DataInProgramFolder => "data_in_program_folder",
        }
    }
}

impl Error {
    pub fn new(code: Code, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    /// An I/O failure without the path, which would name the user.
    pub fn io(step: &str, error: &std::io::Error) -> Self {
        let code = if error.kind() == std::io::ErrorKind::StorageFull {
            Code::DiskSpace
        } else {
            Code::Io
        };
        Self::new(code, format!("{step}: {}", error.kind()))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "[update:{}] {}", self.code.as_str(), self.detail)
    }
}

impl std::error::Error for Error {}
