//! Updates copies of Sone from a local stand-in for GitHub, signed with a key made for the test.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    reason = "the lints only excuse test functions, not their helpers"
)]

use std::{
    collections::HashMap,
    fs,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header::LOCATION},
    response::{IntoResponse as _, Response},
};
use minisign::{KeyAlgorithm, KeyPair};
use minisign_verify::PublicKey;
use rstest::{fixture, rstest};
use semver::Version;
use sone_update::{Found, ReleaseError, Source, check, sweep};
use tempfile::TempDir;

const ASSET: &str = "Sone-test";
const OLD: Version = Version::new(1, 0, 1);
const NEW: Version = Version::new(1, 1, 0);

/// Answers like GitHub: the latest release redirects to the one with that version.
#[derive(Clone, Default)]
struct GitHub {
    latest: String,
    files: HashMap<String, Vec<u8>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl GitHub {
    fn publish(download: Vec<u8>, signature: String) -> Self {
        let at = |name: &str| format!("/download/v{NEW}/{name}");
        let files = HashMap::from([
            (at(ASSET), download),
            (at(&format!("{ASSET}.minisig")), signature.into_bytes()),
        ]);
        Self {
            latest: format!("/download/v{NEW}/"),
            files,
            asked: Arc::default(),
        }
    }

    fn start(&self) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new().fallback(answer).with_state(self.clone());
        thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                    axum::serve(listener, app).await.unwrap();
                });
        });
        url
    }

    fn downloads(&self) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|path| path.ends_with(ASSET)).count()
    }
}

async fn answer(State(github): State<GitHub>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    if let Some(name) = path.strip_prefix("/latest/download/") {
        let to = HeaderValue::from_str(&format!("{}{name}", github.latest)).unwrap();
        return (StatusCode::FOUND, [(LOCATION, to)]).into_response();
    }
    github.asked.lock().unwrap().push(path.clone());
    let file = github.files.get(&path).cloned();
    file.ok_or(StatusCode::NOT_FOUND).into_response()
}

fn sign(keys: &KeyPair, download: &[u8], comment: &str) -> String {
    minisign::sign(None, &keys.sk, download, Some(comment), None)
        .unwrap()
        .into_string()
}

fn source(github: &GitHub, keys: &KeyPair) -> Source {
    let key = PublicKey::from_base64(&keys.pk.to_base64()).unwrap();
    Source::new(github.start(), ASSET, key)
}

#[fixture]
fn keys() -> KeyPair {
    KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
}

/// A Sone in a folder of its own, laid out the way the download for this system leaves it.
struct Copy {
    dir: TempDir,
}

impl Copy {
    fn new(version: &Version) -> Self {
        let dir = tempfile::tempdir().unwrap();
        lay_out(dir.path(), version);
        Self { dir }
    }

    fn exe(&self) -> PathBuf {
        self.dir.path().join(EXE)
    }

    fn version(&self) -> Version {
        let text = fs::read_to_string(self.dir.path().join(VERSION)).unwrap();
        text.parse().unwrap()
    }

    fn entries(&self) -> Vec<PathBuf> {
        let mut entries: Vec<_> = fs::read_dir(self.dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        entries
    }
}

#[fixture]
fn copy() -> Copy {
    Copy::new(&OLD)
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[cfg(target_os = "macos")]
const EXE: &str = "Sone.app/Contents/MacOS/Sone";
#[cfg(target_os = "macos")]
const VERSION: &str = "Sone.app/Contents/Resources/version";

#[cfg(target_os = "macos")]
fn lay_out(dir: &Path, version: &Version) {
    const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.markovejnovic.sone.test</string>
<key>CFBundleExecutable</key><string>Sone</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>"#;
    write(&dir.join(VERSION), version.to_string().as_bytes());
    write(&dir.join("Sone.app/Contents/Info.plist"), INFO.as_bytes());
    fs::create_dir_all(dir.join(EXE).parent().unwrap()).unwrap();
    fs::copy(std::env::current_exe().unwrap(), dir.join(EXE)).unwrap();
    let signed = Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(dir.join("Sone.app"))
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(signed.success());
}

#[cfg(target_os = "linux")]
const EXE: &str = "bin/sone";
#[cfg(target_os = "linux")]
const VERSION: &str = "share/doc/sone/version";

#[cfg(target_os = "linux")]
fn lay_out(dir: &Path, version: &Version) {
    write(&dir.join(VERSION), version.to_string().as_bytes());
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::copy(std::env::current_exe().unwrap(), dir.join(EXE)).unwrap();
}

#[cfg(windows)]
const EXE: &str = "Sone-windows.exe";
#[cfg(windows)]
const VERSION: &str = EXE;

#[cfg(windows)]
fn lay_out(dir: &Path, version: &Version) {
    write(&dir.join(EXE), version.to_string().as_bytes());
}

#[cfg(unix)]
fn download(version: &Version) -> Vec<u8> {
    let copy = Copy::new(version);
    let output = Command::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-C")
        .arg(copy.dir.path())
        .args(["-czf", "-", "."])
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout
}

#[cfg(windows)]
fn download(version: &Version) -> Vec<u8> {
    version.to_string().into_bytes()
}

fn announce(version: &Version) -> String {
    format!("{ASSET} {version}")
}

#[rstest]
fn a_newer_release_takes_the_place_of_this_one(keys: KeyPair, copy: Copy) {
    let download = download(&NEW);
    let signature = sign(&keys, &download, &announce(&NEW));
    let github = GitHub::publish(download, signature);
    let found = check(&source(&github, &keys), &copy.exe(), &OLD).unwrap();
    let Found::Staged(staged) = found else {
        panic!("{found:?}");
    };
    assert_eq!(*staged.version(), NEW);
    assert_eq!(copy.version(), OLD, "nothing changes before the install");
    staged.install().unwrap();
    assert_eq!(copy.version(), NEW);
    sweep(&copy.exe());
    assert_eq!(copy.entries(), Copy::new(&NEW).in_place_of(&copy));
}

impl Copy {
    /// What this folder would hold if it were `other`'s.
    fn in_place_of(&self, other: &Self) -> Vec<PathBuf> {
        self.entries()
            .iter()
            .map(|path| other.dir.path().join(path.file_name().unwrap()))
            .collect()
    }
}

/// Stands in for Sone when a test needs the program to be running: it waits for its input to end.
#[test]
#[ignore = "only run by `a_program_can_be_replaced_while_it_runs`"]
fn wait_for_the_end_of_input() {
    println!("running");
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
}

struct Running(Child);

impl Running {
    fn start(exe: &Path) -> Self {
        let mut child = Command::new(exe)
            .args([
                "--ignored",
                "--exact",
                "--nocapture",
                "wait_for_the_end_of_input",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut seen = Vec::new();
        let mut byte = [0];
        let out = child.stdout.as_mut().unwrap();
        while !seen.ends_with(b"running\n") {
            out.read_exact(&mut byte).unwrap();
            seen.push(byte[0]);
        }
        Self(child)
    }

    fn finish(mut self) -> bool {
        self.0.stdin.take().unwrap().flush().unwrap();
        self.0.wait_with_output().unwrap().status.success()
    }
}

#[rstest]
fn a_program_can_be_replaced_while_it_runs(keys: KeyPair, copy: Copy) {
    fs::copy(std::env::current_exe().unwrap(), copy.exe()).unwrap();
    let running = Running::start(&copy.exe());
    let download = download(&NEW);
    let signature = sign(&keys, &download, &announce(&NEW));
    let github = GitHub::publish(download, signature);
    let found = check(&source(&github, &keys), &copy.exe(), &OLD).unwrap();
    let Found::Staged(staged) = found else {
        panic!("{found:?}");
    };
    staged.install().unwrap();
    assert_eq!(copy.version(), NEW);
    assert!(running.finish(), "the old program still runs to its end");
    sweep(&copy.exe());
    assert_eq!(copy.entries(), Copy::new(&NEW).in_place_of(&copy));
}

#[rstest]
#[case::same(NEW)]
#[case::older_than_this_build(Version::new(1, 1, 1))]
fn nothing_newer_is_not_downloaded(keys: KeyPair, copy: Copy, #[case] current: Version) {
    let signature = sign(&keys, b"", &announce(&NEW));
    let github = GitHub::publish(Vec::new(), signature);
    let found = check(&source(&github, &keys), &copy.exe(), &current).unwrap();
    assert!(matches!(found, Found::Nothing), "{found:?}");
    assert_eq!(github.downloads(), 0);
}

#[derive(Clone, Copy, Debug)]
enum Attack {
    /// The download is not the one that was signed.
    Download,
    /// Somebody else signed it.
    Key,
    /// An old release is passed off as a new one.
    Version,
}

#[rstest]
#[case::download(Attack::Download)]
#[case::key(Attack::Key)]
#[case::version(Attack::Version)]
fn a_forged_release_changes_nothing(keys: KeyPair, copy: Copy, #[case] attack: Attack) {
    let real = download(&NEW);
    let (download, signature) = match attack {
        Attack::Download => {
            let signature = sign(&keys, &real, &announce(&NEW));
            ([real, b"!".to_vec()].concat(), signature)
        }
        Attack::Key => {
            let signature = sign(&self::keys(), &real, &announce(&NEW));
            (real, signature)
        }
        Attack::Version => {
            let signature = sign(&keys, &real, &announce(&OLD));
            (real, signature.replace(&OLD.to_string(), &NEW.to_string()))
        }
    };
    let github = GitHub::publish(download, signature);
    let before = copy.entries();
    let err = check(&source(&github, &keys), &copy.exe(), &OLD).unwrap_err();
    assert!(matches!(err, ReleaseError::Forged { .. }), "{err}");
    assert_eq!(copy.version(), OLD);
    assert_eq!(copy.entries(), before);
}

#[rstest]
#[case::another_download("Sone-other 1.1.0")]
#[case::no_version("Sone-test")]
#[case::not_a_version("Sone-test latest")]
#[case::minisigns_own("timestamp:1766822400\tfile:Sone-test\thashed")]
fn a_signature_has_to_name_this_download_and_a_version(
    keys: KeyPair,
    copy: Copy,
    #[case] comment: &str,
) {
    let github = GitHub::publish(Vec::new(), sign(&keys, b"", comment));
    let err = check(&source(&github, &keys), &copy.exe(), &OLD).unwrap_err();
    let ReleaseError::OtherDownload { comment: said, .. } = &err else {
        panic!("{err}");
    };
    assert_eq!(said, comment);
    assert_eq!(github.downloads(), 0);
}

#[rstest]
fn an_update_that_is_dropped_leaves_nothing_behind(keys: KeyPair, copy: Copy) {
    let download = download(&NEW);
    let signature = sign(&keys, &download, &announce(&NEW));
    let github = GitHub::publish(download, signature);
    let before = copy.entries();
    drop(check(&source(&github, &keys), &copy.exe(), &OLD).unwrap());
    assert_eq!(copy.version(), OLD);
    assert_eq!(copy.entries(), before);
}

#[rstest]
fn what_a_killed_sone_left_behind_is_swept_up(copy: Copy) {
    let before = copy.entries();
    write(
        &copy.dir.path().join(".sone-update-Ab12Cd/half"),
        b"a download",
    );
    fs::create_dir(copy.dir.path().join(".sone")).unwrap();
    sweep(&copy.exe());
    fs::remove_dir(copy.dir.path().join(".sone")).expect("only Sone's own folders are deleted");
    assert_eq!(copy.entries(), before);
}

#[cfg(unix)]
#[rstest]
fn a_copy_this_user_may_not_write_is_left_to_them(keys: KeyPair, copy: Copy) {
    use std::os::unix::fs::PermissionsExt as _;

    let mode = |mode| fs::set_permissions(copy.dir.path(), fs::Permissions::from_mode(mode));
    let github = GitHub::publish(Vec::new(), sign(&keys, b"", &announce(&NEW)));
    let source = source(&github, &keys);
    mode(0o555).unwrap();
    let found = check(&source, &copy.exe(), &OLD);
    mode(0o755).unwrap();
    let Ok(Found::ByHand { version, .. }) = found else {
        panic!("{found:?}");
    };
    assert_eq!(version, NEW);
    assert_eq!(github.downloads(), 0);
}

#[cfg(unix)]
#[rstest]
#[case::cargo("target/release/sone")]
#[case::moved_out("Desktop/Sone")]
fn a_program_that_is_not_a_download_is_left_alone(keys: KeyPair, #[case] exe: &str) {
    let github = GitHub::publish(Vec::new(), sign(&keys, b"", &announce(&NEW)));
    let dir = tempfile::tempdir().unwrap();
    let found = check(&source(&github, &keys), &dir.path().join(exe), &OLD).unwrap();
    assert!(matches!(found, Found::ByHand { .. }), "{found:?}");
    assert_eq!(github.downloads(), 0);
}

#[cfg(target_os = "macos")]
#[rstest]
fn an_app_macos_would_call_damaged_is_refused(keys: KeyPair, copy: Copy) {
    let broken = Copy::new(&NEW);
    fs::write(broken.dir.path().join(VERSION), "1.1.0 and more").unwrap();
    let download = Command::new("tar")
        .arg("-C")
        .arg(broken.dir.path())
        .args(["-czf", "-", "Sone.app"])
        .output()
        .unwrap()
        .stdout;
    let signature = sign(&keys, &download, &announce(&NEW));
    let github = GitHub::publish(download, signature);
    let found = check(&source(&github, &keys), &copy.exe(), &OLD).unwrap();
    let Found::ByHand { version, reason } = found else {
        panic!("{found:?}");
    };
    assert_eq!(version, NEW);
    assert!(
        reason.to_string().starts_with("codesign refused"),
        "{reason}"
    );
    assert_eq!(copy.version(), OLD);
}
