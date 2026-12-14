use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jiff::{SignedDuration, Timestamp};
use ralphy_cloud_storage::{CloudStorage, Connection, StorageError};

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
    for refused in ["http://example.com", "http://127.0.0.1.example.com"] {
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
