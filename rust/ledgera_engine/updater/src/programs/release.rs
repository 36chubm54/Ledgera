//! Publishes the channel file; used by CI and never shipped with the app.
//!
//! ```text
//! ledgera-release keygen <secret file> <public file>
//! ledgera-release publish --channel beta --version 3.0.0-beta.2 --build 57
//!     --page <release page> --files-url <address the files are served from>
//!     --published 2026-12-24T10:00:00Z --notes notes.json
//!     --file windows-x64-msi=<path> [--feed <current feed>] --out beta.json
//! ledgera-release withdraw --channel beta --feed <current feed> --out beta.json
//! ledgera-release verify --channel beta --feed beta.json
//! ```
//!
//! The secret key comes from `LEDGERA_UPDATE_KEY` (the text of the secret
//! file) and its password from `LEDGERA_UPDATE_KEY_PASSWORD`. The keys trusted
//! are those built into the app, so a feed the app would refuse is never written.

use ledgera_engine_updater::files::sha256_file;
use ledgera_engine_updater::manifest::{
    FORMAT, Manifest, PRODUCT, Release, ReleaseFile, SignedFeed, Trust,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;
use std::process::ExitCode;

type Result<T> = std::result::Result<T, String>;

/// Versions a user can still be on and return to.
const HISTORY: usize = 30;
const LANGUAGES: [&str; 3] = ["ru", "en", "kk"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Notes {
    #[serde(default)]
    important: bool,
    #[serde(default)]
    reason: BTreeMap<String, String>,
    notes: BTreeMap<String, Vec<String>>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((command, rest)) => match command.as_str() {
            "keygen" => keygen(rest),
            "publish" => Options::parse(rest).and_then(|options| publish(&options)),
            "withdraw" => Options::parse(rest).and_then(|options| withdraw(&options)),
            "verify" => Options::parse(rest).and_then(|options| verify(&options)),
            _ => Err(format!("unknown command {command}")),
        },
        None => Err("expected keygen, publish, withdraw or verify".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

struct Options {
    values: BTreeMap<String, String>,
    files: Vec<(String, String)>,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self> {
        let mut options = Self {
            values: BTreeMap::new(),
            files: Vec::new(),
        };
        for pair in args.chunks(2) {
            let [name, value] = pair else {
                return Err(format!("{} needs a value", pair[0]));
            };
            let name = name
                .strip_prefix("--")
                .ok_or_else(|| format!("unexpected {name}"))?;
            if name == "file" {
                let (platform, path) =
                    value.split_once('=').ok_or("--file is <platform>=<path>")?;
                options.files.push((platform.to_owned(), path.to_owned()));
            } else {
                options.values.insert(name.to_owned(), value.clone());
            }
        }
        Ok(options)
    }

    fn get(&self, name: &str) -> Result<&str> {
        self.values
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("--{name} is missing"))
    }
}

fn read(path: &str) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn trust() -> Result<Trust> {
    Trust::built_in().ok_or_else(|| "updater/keys/update-keys.txt has no key yet".to_owned())
}

fn keygen(args: &[String]) -> Result<()> {
    let [secret, public] = args else {
        return Err("keygen <secret file> <public file>".to_owned());
    };
    if Path::new(secret).exists() || Path::new(public).exists() {
        return Err("the key files exist already and are not overwritten".to_owned());
    }
    let password = password()?;
    // Understood by every version of the ordinary minisign tool.
    let pair = minisign::KeyPair::generate_encrypted_keypair(
        minisign::KeyAlgorithm::Ed25519,
        Some(password),
    )
    .map_err(|error| error.to_string())?;
    let boxed = pair
        .sk
        .to_box(Some("Ledgera update key"))
        .map_err(|error| error.to_string())?;
    let write =
        |path: &str, text: String| std::fs::write(path, text).map_err(|error| error.to_string());
    write(secret, boxed.into_string())?;
    write(public, format!("{}\n", pair.pk.to_base64()))?;
    println!("Public key: {}", pair.pk.to_base64());
    Ok(())
}

fn password() -> Result<String> {
    std::env::var("LEDGERA_UPDATE_KEY_PASSWORD")
        .ok()
        .filter(|password| !password.is_empty())
        .ok_or_else(|| "LEDGERA_UPDATE_KEY_PASSWORD is not set".to_owned())
}

fn publish(options: &Options) -> Result<()> {
    let channel = options.get("channel")?;
    let notes: Notes =
        serde_json::from_slice(&read(options.get("notes")?)?).map_err(|error| error.to_string())?;
    for language in LANGUAGES {
        if notes.notes.get(language).is_none_or(Vec::is_empty) {
            return Err(format!("the notes have no {language} text"));
        }
        if notes.important && notes.reason.get(language).is_none_or(String::is_empty) {
            return Err(format!("an important update needs a reason in {language}"));
        }
    }
    let files_url = options.get("files-url")?.trim_end_matches('/');
    let mut files = Vec::new();
    for (platform, path) in &options.files {
        let path = Path::new(path);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("a file has no name")?;
        let error = |error: std::io::Error| format!("{name}: {error}");
        files.push(ReleaseFile {
            platform: platform.clone(),
            name: name.to_owned(),
            size: std::fs::metadata(path).map_err(error)?.len(),
            sha256: sha256_file(path).map_err(error)?,
            url: format!("{files_url}/{name}"),
        });
    }
    if files.is_empty() {
        return Err("--file is missing".to_owned());
    }
    let release = Release {
        version: options.get("version")?.to_owned(),
        build: options
            .get("build")?
            .parse()
            .map_err(|_| "--build is not a number")?,
        published_at: options.get("published")?.to_owned(),
        page: options.get("page")?.to_owned(),
        important: notes.important,
        reason: notes.reason,
        notes: notes.notes,
        files,
    };
    let current = options
        .values
        .get("feed")
        .map(|path| {
            trust()?
                .open(&read(path)?, channel)
                .map_err(|e| e.to_string())
        })
        .transpose()?;
    let manifest = match current {
        None => Manifest {
            format: FORMAT,
            product: PRODUCT.to_owned(),
            channel: channel.to_owned(),
            sequence: 1,
            release,
            previous: Vec::new(),
        },
        Some(current) => {
            if release.build <= current.release.build {
                return Err(format!(
                    "build {} is not newer than the published {}",
                    release.build, current.release.build
                ));
            }
            let mut previous = current.previous;
            previous.retain(|known| known.build != current.release.build);
            previous.insert(0, current.release);
            previous.truncate(HISTORY);
            Manifest {
                sequence: current.sequence + 1,
                release,
                previous,
                ..current
            }
        }
    };
    write_signed(&manifest, options.get("out")?)
}

/// Stop offering the latest version. Whoever has it already keeps it, and can
/// still return to it: it stays in the history.
fn withdraw(options: &Options) -> Result<()> {
    let bytes = read(options.get("feed")?)?;
    let channel = options.get("channel")?;
    let mut manifest = trust()?.open(&bytes, channel).map_err(|e| e.to_string())?;
    let build = manifest.release.build;
    let position = manifest
        .previous
        .iter()
        .position(|release| release.build < build)
        .ok_or("there is no earlier version to offer")?;
    let earlier = manifest.previous[position].clone();
    let withdrawn = std::mem::replace(&mut manifest.release, earlier);
    if !manifest.previous.iter().any(|known| known.build == build) {
        manifest.previous.insert(0, withdrawn);
    }
    manifest.sequence += 1;
    write_signed(&manifest, options.get("out")?)
}

fn verify(options: &Options) -> Result<()> {
    let manifest = trust()?
        .open(&read(options.get("feed")?)?, options.get("channel")?)
        .map_err(|error| error.to_string())?;
    println!(
        "{} build {}, sequence {}",
        manifest.release.version, manifest.release.build, manifest.sequence
    );
    Ok(())
}

fn write_signed(manifest: &Manifest, out: &str) -> Result<()> {
    let text = serde_json::to_string_pretty(manifest).map_err(|error| error.to_string())?;
    let key = std::env::var("LEDGERA_UPDATE_KEY").map_err(|_| "LEDGERA_UPDATE_KEY is not set")?;
    let password = password()?;
    let key = minisign::SecretKeyBox::from_string(&key)
        .and_then(|key| key.into_secret_key(Some(password)))
        .map_err(|error| error.to_string())?;
    let signature = minisign::sign(None, &key, Cursor::new(text.as_bytes()), None, None)
        .map_err(|error| error.to_string())?
        .into_string();
    let feed = serde_json::to_vec_pretty(&SignedFeed {
        manifest: text,
        signature,
    })
    .map_err(|error| error.to_string())?;
    trust()?
        .open(&feed, &manifest.channel)
        .map_err(|error| format!("the app would refuse this file: {error}"))?;
    std::fs::write(out, feed).map_err(|error| error.to_string())
}
