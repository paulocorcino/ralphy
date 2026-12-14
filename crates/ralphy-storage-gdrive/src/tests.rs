use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use ralphy_cloud_storage::{
    contract, CloudStorage, Connection, Key, Meta, Object, Space, StorageError,
};

use super::token::TokenFile;
use super::{Client, Endpoints, GoogleDrive};

mod fake;

use fake::{Answer, Fake, ACCOUNT, VERIFY_URL};

const REFRESH: &str = "refresh-sEcReT-7f3a9c";

static WRITTEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn write_plain(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    WRITTEN.lock().expect("lock").push(path.to_owned());
    std::fs::write(path, bytes)?;
    Ok(())
}

struct Setup {
    fake: Fake,
    drive: GoogleDrive,
    token_path: PathBuf,
    _dir: tempfile::TempDir,
}

fn setup() -> Setup {
    let fake = Fake::start();
    let dir = tempfile::tempdir().expect("temp dir");
    let token_path = dir.path().join("cloud-storage").join("google-drive.json");
    let drive = GoogleDrive::new(
        fake.endpoints(),
        Client::new("client-id", "client-secret"),
        token_path.clone(),
        write_plain,
    );
    Setup {
        fake,
        drive,
        token_path,
        _dir: dir,
    }
}

fn granted() -> Answer {
    Answer::Json(
        200,
        format!(r#"{{"access_token":"access-1","refresh_token":"{REFRESH}","expires_in":3599}}"#),
    )
}

fn waiting(code: &str) -> Connection {
    Connection::Waiting {
        user_code: code.to_owned(),
        verify_url: VERIFY_URL.to_owned(),
        expires_at: Timestamp::UNIX_EPOCH,
    }
}

/// The connection with its expiry time set to the epoch, to compare the rest.
fn without_time(connection: Connection) -> Connection {
    match connection {
        Connection::Waiting {
            user_code,
            verify_url,
            ..
        } => Connection::Waiting {
            user_code,
            verify_url,
            expires_at: Timestamp::UNIX_EPOCH,
        },
        other @ (Connection::Disconnected
        | Connection::CodeExpired
        | Connection::Connected { .. }) => other,
    }
}

fn store_token(path: &Path, age: SignedDuration) {
    let mut file = TokenFile::new(REFRESH.to_owned(), ACCOUNT.to_owned());
    file.refreshed_at = Timestamp::now()
        .checked_sub(age)
        .expect("a time in range")
        .to_string();
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    std::fs::write(path, serde_json::to_vec(&file).expect("json")).expect("write");
}

fn token_requests(fake: &Fake) -> usize {
    fake.seen().iter().filter(|s| s.path == "/token").count()
}

#[test]
fn connect_returns_the_code_and_the_page() {
    let s = setup();
    let connection = s.drive.connect().expect("connect");
    assert_eq!(without_time(connection), waiting("CODE-1"));
}

#[test]
fn a_poll_that_fails_on_the_network_keeps_waiting() {
    let s = setup();
    s.fake.answer_token(Answer::Drop);
    s.fake.answer_token(granted());
    s.drive.connect().expect("connect");
    let first = s.drive.status().expect("a network failure is not an error");
    assert!(
        matches!(first, Connection::Waiting { .. }),
        "first poll gave {first:?}"
    );
    let second = s.drive.status().expect("status");
    assert_eq!(
        second,
        Connection::Connected {
            account: ACCOUNT.to_owned()
        }
    );
}

#[test]
fn an_expired_code_asks_for_a_new_one() {
    let s = setup();
    s.fake
        .answer_token(Answer::Json(400, r#"{"error":"expired_token"}"#.to_owned()));
    s.drive.connect().expect("connect");
    assert_eq!(s.drive.status(), Ok(Connection::CodeExpired));
    assert_eq!(s.drive.status(), Ok(Connection::CodeExpired));
    let again = s.drive.connect().expect("a second connect");
    assert!(
        matches!(&again, Connection::Waiting { user_code, .. } if user_code == "CODE-2"),
        "a second connect gave {again:?}"
    );
}

#[test]
fn a_granted_code_connects_and_writes_the_token() {
    let s = setup();
    s.fake.answer_token(granted());
    s.drive.connect().expect("connect");
    assert_eq!(
        s.drive.status(),
        Ok(Connection::Connected {
            account: ACCOUNT.to_owned()
        })
    );
    assert!(WRITTEN.lock().expect("lock").contains(&s.token_path));
    let stored = std::fs::read_to_string(&s.token_path).expect("the token file");
    assert!(stored.contains(REFRESH), "the file holds no refresh token");
    assert_eq!(
        s.drive.status(),
        Ok(Connection::Connected {
            account: ACCOUNT.to_owned()
        }),
        "the token file connects the next status"
    );
}

#[test]
fn disconnect_revokes_and_forgets_the_token() {
    let s = setup();
    store_token(&s.token_path, SignedDuration::ZERO);
    s.drive.disconnect().expect("disconnect");
    let seen = s.fake.seen();
    assert!(
        seen.iter()
            .any(|r| r.path == "/revoke" && r.body.contains(REFRESH)),
        "no revoke of the token: {seen:?}"
    );
    assert!(
        !seen.iter().any(|r| r.path.starts_with("/drive")),
        "disconnect called Drive: {seen:?}"
    );
    assert!(!s.token_path.exists(), "the token file is still there");
    assert_eq!(s.drive.status(), Ok(Connection::Disconnected));
}

#[test]
fn only_a_loopback_endpoint_may_be_plain_http() {
    for refused in [
        "http://example.com",
        "http://127.0.0.1.example.com",
        "http://localhost:1@evil.example",
        "https://user@example.com",
    ] {
        assert!(
            matches!(
                Endpoints::new(refused, "https://example.com"),
                Err(StorageError::Refused(_))
            ),
            "{refused} was accepted"
        );
    }
    let fake = Fake::start();
    assert!(Endpoints::new(&fake.base(), &fake.base()).is_ok());
    assert!(Endpoints::new("https://example.com", "https://example.com").is_ok());
}

#[test]
fn the_refresh_token_is_never_shown() {
    let s = setup();
    store_token(&s.token_path, SignedDuration::from_hours(26 * 24));
    s.fake.answer_token(Answer::Json(
        400,
        format!(r#"{{"error":"invalid_grant","error_description":"{REFRESH} is bad"}}"#),
    ));
    let failed = s.drive.status().expect_err("a refused refresh is an error");
    let file = TokenFile::read(&s.token_path).expect("the token file");
    let shown = [
        failed.to_string(),
        format!("{failed:?}"),
        format!("{:?}", s.drive),
        format!("{file:?}"),
    ];
    assert!(
        shown[0].contains("invalid_grant"),
        "the error says nothing: {shown:?}"
    );
    for text in shown {
        assert!(!text.contains(REFRESH), "the token is shown: {text}");
    }
}

#[test]
fn the_token_is_refreshed_once_a_month() {
    let s = setup();
    store_token(&s.token_path, SignedDuration::from_hours(24));
    assert!(matches!(s.drive.status(), Ok(Connection::Connected { .. })));
    assert_eq!(
        token_requests(&s.fake),
        0,
        "a token one day old was refreshed"
    );

    store_token(&s.token_path, SignedDuration::from_hours(26 * 24));
    s.fake.answer_token(Answer::Json(
        200,
        r#"{"access_token":"access-2"}"#.to_owned(),
    ));
    assert!(matches!(s.drive.status(), Ok(Connection::Connected { .. })));
    assert_eq!(
        token_requests(&s.fake),
        1,
        "a token 26 days old was not refreshed"
    );
    let file = TokenFile::read(&s.token_path).expect("the token file");
    assert!(!file.is_due(), "the refresh did not stamp the file");
    assert_eq!(file.refresh_token, REFRESH);
}

/// The adapter with its device flow run to the end, so `connect` gives `Connected`.
#[derive(Debug)]
struct Granting<'a>(&'a GoogleDrive);

impl CloudStorage for Granting<'_> {
    fn connect(&self) -> Result<Connection, StorageError> {
        self.0.connect()?;
        self.0.status()
    }
    fn disconnect(&self) -> Result<(), StorageError> {
        self.0.disconnect()
    }
    fn status(&self) -> Result<Connection, StorageError> {
        self.0.status()
    }
    fn create(&self, s: &Space, k: &Key, b: &[u8], m: &Meta) -> Result<Object, StorageError> {
        self.0.create(s, k, b, m)
    }
    fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        self.0.list(space, prefix)
    }
    fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError> {
        self.0.get(space, key)
    }
    fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError> {
        self.0.stat(space, key)
    }
    fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError> {
        self.0.delete(space, key)
    }
}

/// A setup whose token file is stored, so the file verbs refresh an access token.
fn connected() -> Setup {
    let s = setup();
    store_token(&s.token_path, SignedDuration::ZERO);
    s
}

fn vaults() -> Space {
    Space::new("vaults").expect("a space name")
}

fn key(path: &str) -> Key {
    Key::new(path).expect("a key")
}

#[test]
fn the_contract_holds_for_google_drive() {
    let s = setup();
    s.fake.answer_token(granted());
    contract::run_all(&Granting(&s.drive));
}

#[test]
fn a_large_file_uses_the_resumable_upload() {
    let s = connected();
    let bytes: Vec<u8> = (0..6 * 1024 * 1024u32)
        .map(|i| u8::try_from(i % 251).expect("below 251"))
        .collect();
    let k = key("copy-1/versions/big.vault");
    let created = s.drive.create(&vaults(), &k, &bytes, &Meta::default());
    assert_eq!(created.map(|o| o.size), Ok(6 * 1024 * 1024));
    let seen = s.fake.seen();
    assert!(
        seen.iter()
            .any(|r| r.method == "PUT" && r.path.contains("uploadType=resumable")),
        "no resumable upload: {:?}",
        seen.iter().map(|r| &r.path).collect::<Vec<_>>()
    );
    assert!(
        s.drive.get(&vaults(), &k) == Ok(bytes),
        "the bytes read back differ"
    );
}

#[test]
fn a_full_drive_is_quota_full() {
    let s = connected();
    s.fake.fill_quota();
    let created = s
        .drive
        .create(&vaults(), &key("copy-1/a.vault"), b"x", &Meta::default());
    assert_eq!(created, Err(StorageError::QuotaFull));
}

#[test]
fn folders_are_made_once() {
    let s = connected();
    for path in ["copy-1/versions/a.vault", "copy-1/versions/b.vault"] {
        let created = s
            .drive
            .create(&vaults(), &key(path), b"x", &Meta::default());
        assert!(created.is_ok(), "create {path}: {created:?}");
    }
    for folder in ["Ralphy", "vaults", "copy-1", "versions"] {
        assert_eq!(s.fake.folders_named(folder), 1, "the folder {folder}");
    }
}

#[test]
fn a_silent_server_is_unreachable() {
    let fake = Fake::start();
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let api = format!("http://{}", listener.local_addr().expect("addr"));
    let (stop, stopped) = mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _held = listener.accept();
        while stopped.recv().is_ok() {}
    });
    let dir = tempfile::tempdir().expect("temp dir");
    let token_path = dir.path().join("google-drive.json");
    store_token(&token_path, SignedDuration::ZERO);
    let endpoints = Endpoints::new(&fake.base(), &api).expect("loopback");
    let mut drive = GoogleDrive::new(
        endpoints,
        Client::new("id", "secret"),
        token_path,
        write_plain,
    );
    drive.agent = super::http::agent_with(Duration::from_millis(300));
    let started = Instant::now();
    let stat = drive.stat(&vaults(), &key("copy-1/a.vault"));
    assert!(
        matches!(stat, Err(StorageError::Unreachable(_))),
        "stat gave {stat:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    drop(stop);
    assert!(holder.join().is_ok(), "the silent server panicked");
}

#[test]
fn an_answer_of_the_wrong_shape_is_refused() {
    let s = connected();
    s.fake.break_list();
    let stat = s.drive.stat(&vaults(), &key("copy-1/a.vault"));
    assert!(
        matches!(stat, Err(StorageError::BadAnswer(_))),
        "stat gave {stat:?}"
    );
}

#[test]
fn a_body_over_the_cap_is_refused() {
    const CAP: u64 = 64 * 1024;
    const SENT: usize = 32 * 1024 * 1024;
    let Setup {
        fake,
        mut drive,
        _dir,
        ..
    } = connected();
    drive.body_cap = CAP;
    let k = key("copy-1/a.vault");
    assert!(drive.create(&vaults(), &k, b"x", &Meta::default()).is_ok());
    fake.serve_endless_media(SENT);
    let got = drive.get(&vaults(), &k);
    assert!(
        matches!(got, Err(StorageError::BadAnswer(_))),
        "get gave {got:?}"
    );
    drop(drive);
    let written = fake.finish();
    assert!(written < SENT, "the client read all {written} bytes");
}

#[test]
fn a_refused_access_token_is_renewed_once() {
    let s = connected();
    let held = s.drive.stat(&vaults(), &key("copy-1/a.vault"));
    assert!(held.is_ok(), "stat gave {held:?}");
    let before = token_requests(&s.fake);
    s.fake.refuse_next_drive_call();
    let stat = s.drive.stat(&vaults(), &key("copy-1/a.vault"));
    assert!(stat.is_ok(), "stat gave {stat:?}");
    assert_eq!(token_requests(&s.fake), before + 1);
}

#[test]
fn a_blank_build_client_is_no_client() {
    for (id, secret) in [(None, Some("s")), (Some("i"), None), (Some(""), Some("s"))] {
        assert!(
            Client::from_build(id, secret).is_none(),
            "{id:?} {secret:?}"
        );
    }
    assert!(Client::from_build(Some("i"), Some(" \t")).is_none());
    let client = Client::from_build(Some("i"), Some("s")).expect("a client");
    assert_eq!((client.id.as_str(), client.secret.as_str()), ("i", "s"));
}
