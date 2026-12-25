//! The token file: how it is written, refreshed, revoked and kept out of every text.

use jiff::SignedDuration;
use ralphy_cloud_storage::{CloudStorage, Connection, StorageError};

use super::fake::{Answer, ACCOUNT};
use super::{
    file_secret, granted, setup, store_token, token_requests, Client, Endpoints, GoogleDrive,
    ReadSecret, TokenFile, WriteSecret, REFRESH, WRITTEN,
};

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
fn the_refresh_token_is_never_shown() {
    let s = setup();
    store_token(&s.token_path, SignedDuration::from_hours(26 * 24));
    s.fake.answer_token(Answer::Json(
        400,
        format!(r#"{{"error":"invalid_grant","error_description":"{REFRESH} is bad"}}"#),
    ));
    let failed = s.drive.status().expect_err("a refused refresh is an error");
    let file = TokenFile::read(&s.drive.read_secret)
        .expect("it opens")
        .expect("the token file");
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
    let file = TokenFile::read(&s.drive.read_secret)
        .expect("it opens")
        .expect("the token file");
    assert!(!file.is_due(), "the refresh did not stamp the file");
    assert_eq!(file.refresh_token, REFRESH);
}

fn drive_over(read: ReadSecret, write: WriteSecret) -> GoogleDrive {
    let endpoints = Endpoints::new("http://127.0.0.1:1", "http://127.0.0.1:1").expect("loopback");
    GoogleDrive::new(endpoints, Client::new("id", "secret"), read, write)
}

#[test]
fn the_token_comes_from_the_given_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("token.json");
    store_token(&path, SignedDuration::ZERO);
    let stored = std::fs::read(&path).expect("the token file");
    std::fs::remove_file(&path).expect("remove");
    let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&reads);
    let read: ReadSecret = Box::new(move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Some(stored.clone()))
    });
    let (_, write) = file_secret(&path);
    let drive = drive_over(read, write);
    assert_eq!(
        drive.status(),
        Ok(Connection::Connected {
            account: ACCOUNT.to_owned()
        })
    );
    assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(!path.exists(), "the adapter read a file by itself");
}

#[test]
fn a_token_that_does_not_open_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (_, write) = file_secret(&dir.path().join("token.json"));
    let read: ReadSecret = Box::new(|| Err(anyhow::anyhow!("another store key")));
    let drive = drive_over(read, write);
    for result in [
        drive.status(),
        drive.disconnect().map(|()| Connection::Disconnected),
    ] {
        match result {
            Err(StorageError::Refused(why)) => {
                assert!(why.contains("another store key"), "no reason: {why}");
            }
            other => panic!("a token that does not open gave {other:?}"),
        }
    }
    let bytes: ReadSecret =
        Box::new(|| Ok(Some(format!("{{\"refresh_token\":\"{REFRESH}\"}}").into())));
    let (_, write) = file_secret(&dir.path().join("token.json"));
    let damaged = drive_over(bytes, write).status();
    match damaged {
        Err(StorageError::Refused(why)) => {
            assert_eq!(
                why,
                "the token file does not read: connect Google Drive again"
            );
        }
        other => panic!("a token that does not read gave {other:?}"),
    }
}

#[test]
fn a_disconnect_removes_the_token() {
    let s = setup();
    store_token(&s.token_path, SignedDuration::ZERO);
    let before = WRITTEN.lock().expect("lock").len();
    s.drive.disconnect().expect("disconnect");
    assert!(!s.token_path.exists(), "the sealed file is still there");
    assert!(
        WRITTEN.lock().expect("lock").len() > before,
        "no write of None"
    );
}
