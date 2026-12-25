//! The channel file (`beta.json` on the `update-feed` branch).
//!
//! It is one file that carries the manifest as text together with its
//! signature, so a cache can never serve a manifest and a signature of
//! different publications. The signature is checked over that text before the
//! manifest is parsed. A
//! manifest is refused when its sequence number is lower than one already
//! accepted, so an old signed file cannot be replayed to hide an update or to
//! offer a build with a known bug.

use crate::{Code, Error, Result};
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: u32 = 1;
pub const PRODUCT: &str = "ledgera-desktop";
/// Installers live in this repository's releases and nowhere else.
pub const RELEASE_PREFIX: &str = "https://github.com/36chubm54/Ledgera/releases/";
/// Large enough for years of history, small enough to hold in memory.
pub const MAX_BYTES: u64 = 1024 * 1024;

/// What is published: the exact signed text and its minisign signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedFeed {
    pub manifest: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub product: String,
    pub channel: String,
    /// Grows with every publication of the channel, a withdrawn release included.
    pub sequence: u64,
    pub release: Release,
    /// Earlier releases, newest first: where the installer to roll back to comes from.
    #[serde(default)]
    pub previous: Vec<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// As shown to people: `3.0.0-beta.2`.
    pub version: String,
    /// Decides what is newer; the third number of the package version.
    pub build: u64,
    pub published_at: String,
    /// The release page.
    pub page: String,
    /// Cannot be skipped and is announced in a dialog.
    #[serde(default)]
    pub important: bool,
    /// Why it is important, by language code.
    #[serde(default)]
    pub reason: BTreeMap<String, String>,
    /// What is new, by language code.
    #[serde(default)]
    pub notes: BTreeMap<String, Vec<String>>,
    pub files: Vec<ReleaseFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseFile {
    /// `windows-x64-msi` or `linux-x64-deb`.
    pub platform: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub url: String,
}

impl Release {
    pub fn file(&self, platform: &str) -> Option<&ReleaseFile> {
        self.files.iter().find(|file| file.platform == platform)
    }
}

/// How far a manifest is trusted; tests relax the address, nothing else.
#[derive(Debug, Clone)]
pub struct Trust {
    /// minisign public keys (the base64 line): the working one and the spare.
    pub keys: Vec<String>,
    pub release_prefix: String,
}

impl Trust {
    /// The keys built into the app; `None` while the project has none, in
    /// which case the app does not look for updates at all.
    ///
    /// CI builds installers for its own check with `LEDGERA_UPDATE_TEST_KEY`
    /// and `LEDGERA_UPDATE_TEST_SOURCE` set at compile time: these trust only
    /// that key and take updates from a server on the same computer.
    pub fn built_in() -> Option<Self> {
        if let Some((key, source)) = Self::test_source() {
            return Some(Self {
                keys: vec![key.to_owned()],
                release_prefix: source.to_owned(),
            });
        }
        let keys: Vec<String> = include_str!("../keys/update-keys.txt")
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect();
        (!keys.is_empty()).then(|| Self {
            keys,
            release_prefix: RELEASE_PREFIX.to_owned(),
        })
    }

    /// (key, address) of a test build.
    pub(crate) fn test_source() -> Option<(&'static str, &'static str)> {
        // Not `zip`: with the variables unset clippy sees a constant `None`.
        match (
            option_env!("LEDGERA_UPDATE_TEST_KEY"),
            option_env!("LEDGERA_UPDATE_TEST_SOURCE"),
        ) {
            (Some(key), Some(source))
                if !key.is_empty() && source.starts_with("http://127.0.0.1:") =>
            {
                Some((key, source))
            }
            _ => None,
        }
    }

    /// Verify and read the file of `channel`.
    pub fn open(&self, feed: &[u8], channel: &str) -> Result<Manifest> {
        let manifest = self.read(feed)?;
        if manifest.channel == channel {
            Ok(manifest)
        } else {
            Err(Error::new(
                Code::Untrusted,
                "the channel file belongs to another channel",
            ))
        }
    }

    /// Verify and read a channel file, whichever channel it is for.
    pub fn read(&self, feed: &[u8]) -> Result<Manifest> {
        let untrusted = |detail: &str| Error::new(Code::Untrusted, detail);
        let feed: SignedFeed =
            serde_json::from_slice(feed).map_err(|_| untrusted("the channel file is malformed"))?;
        let bytes = feed.manifest.as_bytes();
        let signature = Signature::decode(&feed.signature)
            .map_err(|_| untrusted("the signature is malformed"))?;
        let signed = self
            .keys
            .iter()
            .filter_map(|key| PublicKey::from_base64(key.trim()).ok())
            .any(|key| key.verify(bytes, &signature, false).is_ok());
        if !signed {
            return Err(untrusted("the channel file is not signed with a known key"));
        }
        let manifest: Manifest = serde_json::from_slice(bytes)
            .map_err(|_| untrusted("the channel file is malformed"))?;
        if manifest.format != FORMAT {
            return Err(untrusted("the channel file has an unknown format"));
        }
        if manifest.product != PRODUCT {
            return Err(untrusted("the channel file belongs to another product"));
        }
        for release in std::iter::once(&manifest.release).chain(&manifest.previous) {
            if !release.page.starts_with(&self.release_prefix) {
                return Err(untrusted("the release page is not Ledgera's"));
            }
            for file in &release.files {
                self.check_file(file)?;
            }
        }
        Ok(manifest)
    }

    fn check_file(&self, file: &ReleaseFile) -> Result<()> {
        let plain_name = !file.name.is_empty()
            && !file.name.starts_with('.')
            && file
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'));
        let hash = file.sha256.len() == 64 && file.sha256.bytes().all(|b| b.is_ascii_hexdigit());
        let address = file.url.starts_with(&self.release_prefix) && !file.url.contains("..");
        if plain_name && hash && address && file.size > 0 {
            Ok(())
        } else {
            Err(Error::new(
                Code::Untrusted,
                "the channel file describes an unexpected file",
            ))
        }
    }
}
