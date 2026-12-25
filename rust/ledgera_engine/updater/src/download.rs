//! HTTPS requests of the updater: the small channel files and the installers.

use crate::files;
use crate::manifest::ReleaseFile;
use crate::{Code, Error, Result};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// A connection that delivers nothing for this long is dropped and resumed.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a broken download is resumed before it is reported as failed.
const ATTEMPTS: u32 = 5;

pub struct Client {
    agent: ureq::Agent,
    retry_pause: Duration,
}

impl Client {
    /// `https_only` is off only in tests, which serve files from this computer.
    // As in sync: ring builds on Windows without cmake/NASM. A signature and a
    // hash decide what is installed, not the connection.
    #[allow(deprecated)]
    pub fn new(https_only: bool) -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let agent = ureq::Agent::config_builder()
            .https_only(https_only)
            .tls_config(tls)
            .user_agent("Ledgera-updater")
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(READ_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .http_status_as_error(false)
            .build()
            .new_agent();
        Self {
            agent,
            retry_pause: Duration::from_secs(if https_only { 2 } else { 0 }),
        }
    }

    /// Read a small file into memory.
    pub fn fetch(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let mut response = self.agent.get(url).call().map_err(network)?;
        if response.status() != 200 {
            return Err(status(response.status().as_u16()));
        }
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(network)
    }

    /// Download `file` to `target`, continuing an earlier part. The target
    /// appears only once its size and SHA-256 are right.
    pub fn download(
        &self,
        file: &ReleaseFile,
        target: &Path,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64),
    ) -> Result<()> {
        if files::matches(target, file.size, &file.sha256) {
            progress(file.size);
            return Ok(());
        }
        files::remove_if_exists(target)?;
        let part = target.with_added_extension("part");
        let mut restarted = false;
        let mut failures = 0;
        loop {
            let before = part_size(&part);
            match self.continue_part(file, &part, cancel, progress) {
                Ok(()) if files::matches(&part, file.size, &file.sha256) => {
                    return fs::rename(&part, target)
                        .map_err(|error| Error::io("saving the update", &error));
                }
                Ok(()) => {
                    // Complete but wrong: a part of another file or a damaged one.
                    files::remove_if_exists(&part)?;
                    if restarted {
                        return Err(Error::new(
                            Code::Corrupt,
                            "the downloaded file does not match the release",
                        ));
                    }
                    restarted = true;
                }
                Err(error) if error.code == Code::Network => {
                    // Progress earns new attempts: a slow line may break many times.
                    failures = if part_size(&part) > before {
                        1
                    } else {
                        failures + 1
                    };
                    if failures >= ATTEMPTS {
                        return Err(error);
                    }
                    self.pause(self.retry_pause * failures, cancel)?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn continue_part(
        &self,
        file: &ReleaseFile,
        part: &Path,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64),
    ) -> Result<()> {
        let mut have = part_size(part);
        if have > file.size {
            files::remove_if_exists(part)?;
            have = 0;
        }
        progress(have);
        if have == file.size {
            return Ok(());
        }
        let mut request = self.agent.get(&file.url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request.call().map_err(network)?;
        let append = match response.status().as_u16() {
            206 if have > 0 && starts_at(&response, have) => true,
            // The server ignored the range: the body is the whole file.
            200 => false,
            206 | 416 => {
                files::remove_if_exists(part)?;
                return Err(Error::new(Code::Network, "the download cannot be resumed"));
            }
            code => return Err(status(code)),
        };
        let mut output = OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(part)
            .map_err(|error| Error::io("saving the update", &error))?;
        if !append {
            have = 0;
        }
        let mut body = response.body_mut().as_reader();
        let mut buffer = vec![0u8; 128 * 1024];
        while have < file.size {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::new(Code::Cancelled, "the download was stopped"));
            }
            let read = body
                .read(&mut buffer)
                .map_err(|_| Error::new(Code::Network, "the connection broke"))?;
            if read == 0 {
                return Err(Error::new(Code::Network, "the connection closed early"));
            }
            // Never write past the announced size, whatever the server sends.
            let take = read.min(usize::try_from(file.size - have).unwrap_or(usize::MAX));
            output
                .write_all(&buffer[..take])
                .map_err(|error| Error::io("saving the update", &error))?;
            have += take as u64;
            progress(have);
        }
        output
            .sync_all()
            .map_err(|error| Error::io("saving the update", &error))
    }

    fn pause(&self, length: Duration, cancel: &AtomicBool) -> Result<()> {
        let end = std::time::Instant::now() + length;
        while std::time::Instant::now() < end {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::new(Code::Cancelled, "the download was stopped"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

fn part_size(part: &Path) -> u64 {
    fs::metadata(part).map_or(0, |meta| meta.len())
}

fn starts_at(response: &ureq::http::Response<ureq::Body>, offset: u64) -> bool {
    response
        .headers()
        .get("Content-Range")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with(&format!("bytes {offset}-")))
}

fn network(error: ureq::Error) -> Error {
    let detail = match error {
        ureq::Error::Timeout(_) => "the server did not answer in time",
        ureq::Error::HostNotFound => "the server was not found",
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "the secure connection failed",
        ureq::Error::BodyExceedsLimit(_) => "the answer is too large",
        _ => "the connection failed",
    };
    Error::new(Code::Network, detail)
}

fn status(code: u16) -> Error {
    Error::new(Code::Network, format!("the server answered {code}"))
}
