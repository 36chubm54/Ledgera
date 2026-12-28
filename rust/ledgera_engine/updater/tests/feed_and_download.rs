//! Checks and downloads against a server on this computer.

#[cfg(unix)]
use ledgera_engine_updater::PrepareRequest;
use ledgera_engine_updater::files::{hex, sha256_file};
#[cfg(unix)]
use ledgera_engine_updater::install::{FEED_FILE, JOB_FILE, Job, Messages, Reason, Stage};
use ledgera_engine_updater::manifest::{
    FORMAT, Manifest, PRODUCT, Release, ReleaseFile, SignedFeed, Trust,
};
use ledgera_engine_updater::{CheckOutcome, Code, Phase, Settings, Updater};
use minisign::KeyPair;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const DAY: i64 = 86_400;
const PLATFORM: &str = "windows-x64-msi";

#[derive(Default)]
struct Files {
    content: BTreeMap<String, Vec<u8>>,
    /// Close the connection after this many body bytes, once per entry.
    breaks: Vec<usize>,
    ignore_range: bool,
    /// (path, range start) of every request.
    requests: Vec<(String, usize)>,
}

struct Server {
    url: String,
    files: Arc<Mutex<Files>>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let files = Arc::new(Mutex::new(Files::default()));
        let shared = files.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let Some(Ok(first)) = lines.next() else {
                    continue;
                };
                let path = first.split(' ').nth(1).unwrap()[1..].to_owned();
                let start = lines
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .filter_map(|line| {
                        let line = line.to_lowercase();
                        line.strip_prefix("range: bytes=")?
                            .trim_end_matches('-')
                            .parse()
                            .ok()
                    })
                    .last()
                    .unwrap_or(0);
                let mut files = shared.lock().unwrap();
                files.requests.push((path.clone(), start));
                let start = if files.ignore_range { 0 } else { start };
                let Some(content) = files.content.get(&path).cloned() else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                };
                let body = &content[start.min(content.len())..];
                let head = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}",
                        content.len() - 1,
                        content.len()
                    )
                } else {
                    "HTTP/1.1 200 OK".to_owned()
                };
                let sent = if path.ends_with(".msi") && !files.breaks.is_empty() {
                    files.breaks.remove(0).min(body.len())
                } else {
                    body.len()
                };
                let _ = write!(
                    stream,
                    "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body[..sent]);
            }
        });
        Self { url, files }
    }

    fn put(&self, name: &str, content: Vec<u8>) {
        let mut files = self.files.lock().unwrap();
        files.content.insert(name.to_owned(), content);
    }
}

fn installer(build: u64) -> Vec<u8> {
    (0..400_000u64)
        .map(|i| (i.wrapping_mul(build + 7) >> 3) as u8)
        .collect()
}

fn release(server: &Server, build: u64) -> Release {
    let name = format!("Ledgera-3.0.{build}.msi");
    let content = installer(build);
    let file = ReleaseFile {
        platform: PLATFORM.to_owned(),
        name: name.clone(),
        size: content.len() as u64,
        sha256: hex(&Sha256::digest(&content)),
        url: format!("{}{name}", server.url),
    };
    server.put(&name, content);
    Release {
        version: format!("3.0.0-beta.{build}"),
        build,
        published_at: "2026-12-23T00:00:00Z".to_owned(),
        page: format!("{}page", server.url),
        important: false,
        reason: BTreeMap::new(),
        notes: BTreeMap::new(),
        files: vec![file],
    }
}

fn manifest(server: &Server, sequence: u64, build: u64) -> Manifest {
    Manifest {
        format: FORMAT,
        product: PRODUCT.to_owned(),
        channel: "beta".to_owned(),
        sequence,
        release: release(server, build),
        previous: (1..build).rev().map(|b| release(server, b)).collect(),
    }
}

fn sign(manifest: &Manifest, key: &KeyPair) -> SignedFeed {
    let text = serde_json::to_string(manifest).unwrap();
    let signature = minisign::sign(None, &key.sk, Cursor::new(text.as_bytes()), None, None)
        .unwrap()
        .into_string();
    SignedFeed {
        manifest: text,
        signature,
    }
}

struct Fixture {
    server: Server,
    key: KeyPair,
    folder: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("ledgera-updater-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Self {
            server: Server::start(),
            key: KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap(),
            folder,
        }
    }

    fn publish(&self, manifest: &Manifest) {
        self.publish_signed(&sign(manifest, &self.key));
    }

    fn publish_signed(&self, feed: &SignedFeed) {
        self.server
            .put("beta.json", serde_json::to_vec(feed).unwrap());
    }

    fn updater(&self, build: u64) -> Updater {
        Updater::new(self.settings(build)).unwrap()
    }

    fn settings(&self, build: u64) -> Settings {
        Settings {
            folder: self.folder.clone(),
            version: format!("3.0.0-beta.{build}"),
            build,
            platform: PLATFORM.to_owned(),
            channel: "beta".to_owned(),
            feed_url: format!("{}beta.json", self.server.url),
            trust: Trust {
                keys: vec!["not a key".to_owned(), self.key.pk.to_base64()],
                release_prefix: self.server.url.clone(),
            },
            https_only: false,
        }
    }

    fn requests(&self, name: &str) -> Vec<usize> {
        let files = self.server.files.lock().unwrap();
        files
            .requests
            .iter()
            .filter(|(path, _)| path == name)
            .map(|(_, start)| *start)
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn a_newer_version_is_offered_downloaded_and_remembered() {
    let fixture = Fixture::new("offer");
    fixture.publish(&manifest(&fixture.server, 1, 3));
    let updater = fixture.updater(2);
    assert_eq!(updater.status().phase, Phase::UpToDate);
    assert!(updater.check_due(DAY));

    assert_eq!(updater.check(DAY), Ok(CheckOutcome::Available));
    assert!(!updater.check_due(DAY * 2 - 1));
    assert!(updater.check_due(DAY * 2));
    assert!(
        updater.check_due(0),
        "a clock set back does not postpone it"
    );
    let offer = updater.status().offer.unwrap();
    assert_eq!((offer.release.build, offer.size), (3, 800_000));
    assert!(offer.installable);

    updater.download().unwrap();
    assert_eq!(updater.status().phase, Phase::Ready);
    assert_eq!(updater.status().downloaded, 800_000);
    // Known again after a restart, without the network.
    assert_eq!(fixture.updater(2).status().phase, Phase::Ready);
    // And of no interest once installed.
    assert_eq!(fixture.updater(3).status().phase, Phase::UpToDate);
}

#[test]
fn only_a_feed_signed_with_a_known_key_is_read() {
    let fixture = Fixture::new("signature");
    let updater = fixture.updater(1);
    let good = manifest(&fixture.server, 5, 2);

    let other = KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap();
    fixture.publish_signed(&sign(&good, &other));
    assert_eq!(updater.check(1).unwrap_err().code, Code::Untrusted);

    let mut changed = sign(&good, &fixture.key);
    changed.manifest = changed.manifest.replace("beta.2", "beta.9");
    fixture.publish_signed(&changed);
    assert_eq!(updater.check(1).unwrap_err().code, Code::Untrusted);

    let refuse = |change: fn(&mut Manifest)| {
        let mut manifest = good.clone();
        change(&mut manifest);
        fixture.publish(&manifest);
        assert_eq!(updater.check(1).unwrap_err().code, Code::Untrusted);
    };
    refuse(|m| m.channel = "stable".to_owned());
    refuse(|m| m.format = 2);
    refuse(|m| m.release.files[0].url = "https://example.com/x.msi".to_owned());
    refuse(|m| m.release.files[0].name = "..\\x.msi".to_owned());
    refuse(|m| m.previous[0].files[0].sha256 = "00".to_owned());
    assert_eq!(updater.status().last_check, None);

    // An old signed file cannot take a newer one back.
    fixture.publish(&good);
    updater.check(1).unwrap();
    fixture.publish(&manifest(&fixture.server, 4, 1));
    assert_eq!(updater.check(2).unwrap_err().code, Code::Untrusted);
    assert_eq!(updater.status().phase, Phase::Available);
    // A withdrawn release is published with a higher number.
    fixture.publish(&manifest(&fixture.server, 6, 1));
    assert_eq!(updater.check(3), Ok(CheckOutcome::UpToDate));
}

#[test]
fn a_broken_download_continues_where_it_stopped() {
    let fixture = Fixture::new("resume");
    fixture.publish(&manifest(&fixture.server, 1, 2));
    let updater = fixture.updater(1);
    updater.check(1).unwrap();
    fixture.server.files.lock().unwrap().breaks = vec![100_000, 50_000];
    updater.download().unwrap();
    let starts = fixture.requests("Ledgera-3.0.2.msi");
    assert_eq!(starts, [0, 100_000, 150_000]);
    assert_eq!(updater.status().phase, Phase::Ready);
}

#[test]
fn a_server_without_ranges_sends_the_file_again() {
    let fixture = Fixture::new("no-range");
    fixture.publish(&manifest(&fixture.server, 1, 2));
    let updater = fixture.updater(1);
    updater.check(1).unwrap();
    {
        let mut files = fixture.server.files.lock().unwrap();
        files.breaks = vec![100_000];
        files.ignore_range = true;
    }
    updater.download().unwrap();
    assert_eq!(updater.status().phase, Phase::Ready);
}

#[test]
fn a_file_that_differs_from_the_release_is_never_kept() {
    let fixture = Fixture::new("corrupt");
    fixture.publish(&manifest(&fixture.server, 1, 2));
    let updater = fixture.updater(1);
    updater.check(1).unwrap();
    let mut wrong = installer(2);
    wrong[1000] ^= 1;
    fixture.server.put("Ledgera-3.0.2.msi", wrong);
    assert_eq!(updater.download().unwrap_err().code, Code::Corrupt);
    assert_eq!(updater.status().phase, Phase::Available);
    assert_eq!(
        std::fs::read_dir(fixture.folder.join("files"))
            .unwrap()
            .count(),
        0
    );

    // A file damaged on disk is noticed at the next start and fetched again.
    fixture.server.put("Ledgera-3.0.2.msi", installer(2));
    updater.download().unwrap();
    for entry in std::fs::read_dir(fixture.folder.join("files")).unwrap() {
        std::fs::write(entry.unwrap().path(), b"damaged").unwrap();
    }
    let updater = fixture.updater(1);
    assert_eq!(updater.status().phase, Phase::Available);
    updater.download().unwrap();
    for entry in std::fs::read_dir(fixture.folder.join("files")).unwrap() {
        let path = entry.unwrap().path();
        let hash = sha256_file(&path).unwrap();
        assert!(
            [1, 2]
                .iter()
                .any(|b| hex(&Sha256::digest(installer(*b))) == hash)
        );
    }
}

#[test]
fn without_the_running_version_there_is_no_way_back_and_no_installation() {
    let fixture = Fixture::new("unknown");
    let mut feed = manifest(&fixture.server, 1, 3);
    feed.previous.clear();
    fixture.publish(&feed);
    let updater = fixture.updater(2);
    updater.check(1).unwrap();
    assert!(!updater.status().offer.unwrap().installable);
    assert_eq!(updater.download().unwrap_err().code, Code::Unsupported);
}

#[test]
fn skipping_reminding_and_announcing() {
    let fixture = Fixture::new("skip");
    fixture.publish(&manifest(&fixture.server, 1, 2));
    let updater = fixture.updater(1);
    updater.check(1).unwrap();
    assert!(updater.take_announcement());
    assert!(!updater.take_announcement(), "once per version");
    assert!(!updater.take_reminder(1), "only for important updates");

    updater.set_skipped(2, true).unwrap();
    assert!(fixture.updater(1).status().offer.unwrap().skipped);

    // The next version is offered again.
    let mut important = manifest(&fixture.server, 2, 3);
    important.release.important = true;
    fixture.publish(&important);
    updater.check(DAY).unwrap();
    assert!(!updater.status().offer.unwrap().skipped);
    assert_eq!(updater.set_skipped(3, true).unwrap_err().code, Code::State);
    assert!(updater.take_announcement());
    assert!(updater.take_reminder(DAY));
    assert!(!updater.take_reminder(DAY + 100), "once a day");
    assert!(updater.take_reminder(DAY * 2));

    updater.set_automatic(false).unwrap();
    assert!(!fixture.updater(1).check_due(DAY * 9));
}

#[cfg(unix)]
/// A program folder with build 1 whose helper is `helper` (a script).
fn request(fixture: &Fixture, helper: &str) -> PrepareRequest {
    let program = fixture.folder.join("program");
    let data = fixture.folder.join("data");
    std::fs::create_dir_all(program.join("app")).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        program.join("app/Ledgera.cfg"),
        "java-options=-Djpackage.app-version=3.0.1",
    )
    .unwrap();
    for (path, text) in [
        (program.join("Ledgera"), ""),
        (program.join("helper"), helper),
        (data.join("ledger.db"), "ledger"),
        (data.join("copy.db"), "ledger"),
    ] {
        std::fs::write(path, text).unwrap();
    }
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            program.join("helper"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    PrepareRequest {
        launcher: program.join("Ledgera"),
        install_dir: program.clone(),
        helper: program.join("helper"),
        processes: Vec::new(),
        app_lock: data.join("app.lock"),
        data: vec![(data.join("ledger.db"), data.join("copy.db"))],
        messages: Messages::default(),
    }
}

#[cfg(unix)]
#[test]
fn installing_hands_a_complete_job_to_the_helper() {
    let fixture = Fixture::new("install");
    // The updates live next to the program here, so give them their own folder.
    let settings_folder = fixture.folder.join("updates");
    fixture.publish(&manifest(&fixture.server, 1, 2));
    let open = |build| {
        let mut settings = fixture.settings(build);
        settings.folder.clone_from(&settings_folder);
        Updater::new(settings).unwrap()
    };
    let updater = open(1);
    let request = request(&fixture, "#!/bin/sh\necho \"$1\" > \"$1/ran\"\n");
    assert_eq!(
        updater.install(request.clone()).unwrap_err().code,
        Code::State
    );
    updater.check(1).unwrap();
    updater.download().unwrap();

    let mut inside = request.clone();
    inside.data[0].0 = request.install_dir.join("v3/ledger.db");
    assert_eq!(
        updater.install(inside).unwrap_err().code,
        Code::DataInProgramFolder
    );

    // Copied into a set, as the app does.
    let set = updater.new_copy_folder().unwrap();
    let copy = set.join("ledger.db");
    std::fs::copy(&request.data[0].1, &copy).unwrap();
    let mut request = request;
    request.data[0].1 = copy;
    updater.install(request).unwrap();
    // Until the update is over the helper may need them to take it back.
    let other = updater.new_copy_folder().unwrap();
    assert!(ledgera_engine_updater::forget_copies(&settings_folder).is_err());
    assert!(set.exists() && !other.exists());
    for _ in 0..5 {
        updater.new_copy_folder().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let sets = std::fs::read_dir(settings_folder.join("data")).unwrap();
    assert_eq!(sets.count(), 3);
    ledgera_engine_updater::forget_copies(&settings_folder).unwrap();
    let sets = std::fs::read_dir(settings_folder.join("data")).unwrap();
    assert_eq!(sets.count(), 0);
    let ran = settings_folder.join("ran");
    for _ in 0..100 {
        if ran.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(ran.exists(), "the helper copy was started");
    let job: Job =
        serde_json::from_slice(&std::fs::read(settings_folder.join(JOB_FILE)).unwrap()).unwrap();
    assert_eq!((job.from.build, job.to.build), (1, 2));
    assert_eq!(job.stage, Stage::Prepared);
    assert!(job.installer.intact() && job.previous_installer.intact());
    // What the part that runs as root checks: the helper in the program folder, not the copy.
    assert_eq!(job.helper, job.install_dir.join("helper"));
    let feed = std::fs::read(settings_folder.join(FEED_FILE)).unwrap();
    assert!(fixture.settings(1).trust.read(&feed).is_ok());

    // The helper vanished and the old version opened: said once.
    let result = updater.confirm_started().unwrap().unwrap();
    assert_eq!(result.stage, Stage::NotInstalled);
    assert_eq!(result.reason, Some(Reason::Interrupted));
    assert_eq!(updater.confirm_started().unwrap(), None);

    // The new version opened.
    std::fs::write(
        settings_folder.join(JOB_FILE),
        serde_json::to_vec(&job).unwrap(),
    )
    .unwrap();
    let result = open(2).confirm_started().unwrap().unwrap();
    assert_eq!(result.stage, Stage::Updated);

    // Brought back: not offered again until something newer comes out.
    let back = Job {
        stage: Stage::RolledBack,
        ..job
    };
    std::fs::write(
        settings_folder.join(JOB_FILE),
        serde_json::to_vec(&back).unwrap(),
    )
    .unwrap();
    let updater = open(1);
    updater.confirm_started().unwrap().unwrap();
    assert!(updater.status().offer.unwrap().skipped);
}
