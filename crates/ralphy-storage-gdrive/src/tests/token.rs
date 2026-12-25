//! The token file: how it is written, refreshed, revoked and kept out of every text.

use jiff::SignedDuration;
use ralphy_cloud_storage::{CloudStorage, Connection};

use super::fake::{Answer, ACCOUNT};
use super::{granted, setup, store_token, token_requests, TokenFile, REFRESH, WRITTEN};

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
