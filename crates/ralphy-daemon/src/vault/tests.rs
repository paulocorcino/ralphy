use std::path::PathBuf;

use super::body::{Anchor, Body, Entry, EntryState, Field, FieldKind, Secret, Value, Version};
use super::format::{self, VaultError, HEADER_V2, HEADER_V3};

mod capture;
mod changed;
mod cli;
mod cli_env;
mod cli_profiles;
mod conflict;
mod entries;
mod header;
mod keystore;
mod locate;
mod out_of_git;
mod outside;
mod password;
mod replace_identity;
mod restore;
mod secrets;

/// The password of the committed fixture vault; no other test uses it.
const FIXTURE_PASSWORD: &str = "correct-horse-vault-fixture-v1";
/// The hidden value inside the fixture; no other test uses it.
const FIXTURE_HIDDEN_VALUE: &str = "correct-horse-vault-hidden-fixture-v1";

fn fixture_path() -> PathBuf {
    [
        env!("CARGO_MANIFEST_DIR"),
        "tests",
        "fixtures",
        "vault",
        "v1.ralphy.vault",
    ]
    .iter()
    .collect()
}

/// The body the fixture holds: one file entry with one version, one secret.
fn fixture_body() -> Body {
    Body {
        entries: vec![Entry {
            path: "config/fixture-entry.env".to_owned(),
            anchor: Anchor::Checkout,
            executable: false,
            state: EntryState::Current,
            versions: vec![Version {
                hash: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".to_owned(),
                time: "2026-12-10T12:00:00Z".to_owned(),
                size: 4,
                content: b"test".to_vec(),
            }],
        }],
        secrets: vec![Secret {
            name: "fixture-secret-name".to_owned(),
            fields: vec![Field {
                name: "token".to_owned(),
                kind: FieldKind::Hidden,
                env: Some("FIXTURE_TOKEN".to_owned()),
                values: vec![Value {
                    value: FIXTURE_HIDDEN_VALUE.to_owned(),
                    time: "2026-12-10T12:00:00Z".to_owned(),
                }],
            }],
            profiles: Vec::new(),
        }],
        ..Body::default()
    }
}

#[test]
fn a_vault_round_trips_with_its_password() {
    let password = "correct-horse-vault-round-trip";
    let body = fixture_body();
    let created = format::create(password, &body).expect("create");
    let opened = format::open(&created.bytes, password).expect("open");
    assert_eq!(opened.body, body);
    let by_identity = format::read_body(&created.bytes, &opened.identity).expect("read body");
    assert_eq!(by_identity, body);
}

#[test]
fn a_body_written_with_the_identity_reads_back() {
    let password = "correct-horse-vault-write-body";
    let created = format::create(password, &Body::default()).expect("create");
    let body = fixture_body();
    let written = format::write_body(&created.bytes, &created.identity, &body).expect("write");
    assert_eq!(format::open(&written, password).expect("open").body, body);
}

#[test]
fn a_wrong_password_does_not_open_the_vault() {
    let created = format::create("correct-horse-vault-wrong-a", &fixture_body()).expect("create");
    let err = format::open(&created.bytes, "correct-horse-vault-wrong-b").expect_err("must fail");
    assert!(matches!(err, VaultError::WrongPassword), "{err:?}");
    assert_eq!(err.to_string(), "wrong password");
}

#[test]
fn a_password_of_14_characters_is_refused() {
    let fourteen = "correct-horse1";
    assert_eq!(fourteen.chars().count(), 14);
    let err = format::create(fourteen, &Body::default()).expect_err("14 must be refused");
    assert!(matches!(err, VaultError::PasswordTooShort), "{err:?}");
    assert!(!err.to_string().contains(fourteen));
    let fifteen = "correct-horse15";
    assert_eq!(fifteen.chars().count(), 15);
    format::create(fifteen, &Body::default()).expect("15 is enough");
}

#[test]
fn the_committed_fixture_vault_still_decrypts() {
    let bytes = std::fs::read(fixture_path()).expect("read the fixture");
    let opened = format::open(&bytes, FIXTURE_PASSWORD).expect("open the fixture");
    assert_eq!(opened.body, fixture_body());
}

#[test]
fn the_header_holds_only_the_format_version() {
    let body = fixture_body();
    let bytes = format::create(FIXTURE_PASSWORD, &body)
        .expect("create")
        .bytes;
    assert_eq!(HEADER_V2, b"RALPHY-VAULT 2 ");
    assert_eq!(HEADER_V3, b"RALPHY-VAULT 3 ");
    let line = bytes.split(|b| *b == b'\n').next().expect("a first line");
    assert_eq!(
        line.len(),
        HEADER_V2.len() + 36,
        "the header is the version and the id"
    );
    let words = [
        body.entries[0].path.as_str(),
        body.secrets[0].name.as_str(),
        body.secrets[0].fields[0].name.as_str(),
        FIXTURE_HIDDEN_VALUE,
        FIXTURE_PASSWORD,
    ];
    for word in words {
        let found = bytes.windows(word.len()).any(|w| w == word.as_bytes());
        assert!(!found, "{word:?} is readable in the vault file");
    }
}

#[test]
fn a_password_change_keeps_the_body_readable() {
    let old = "correct-horse-vault-change-old";
    let new = "correct-horse-vault-change-new";
    let body = fixture_body();
    let created = format::create(old, &body).expect("create");
    let changed = format::change_password(&created.bytes, &created.identity, new).expect("change");
    let err = format::open(&changed, old).expect_err("the old password must fail");
    assert!(matches!(err, VaultError::WrongPassword), "{err:?}");
    assert_eq!(
        format::open(&changed, new).expect("open with the new").body,
        body
    );
    let short =
        format::change_password(&changed, &created.identity, "too-short").expect_err("short");
    assert!(matches!(short, VaultError::PasswordTooShort), "{short:?}");
}

#[test]
fn a_file_without_the_header_is_not_a_vault() {
    let err = format::open(b"age-encryption.org/v1\n", "correct-horse-vault-no-header")
        .expect_err("must fail");
    assert!(matches!(err, VaultError::NotAVault), "{err:?}");
}

#[test]
fn a_body_of_a_newer_version_is_refused() {
    let password = "correct-horse-vault-newer-body";
    let body = Body {
        version: 2,
        ..Body::default()
    };
    let created = format::create(password, &body).expect("create");
    let err = format::open(&created.bytes, password).expect_err("must fail");
    assert!(matches!(err, VaultError::NewerBody(2)), "{err:?}");
}

/// The `logN` argument of the scrypt stanza that locks the identity.
fn scrypt_work_factor(bytes: &[u8]) -> u8 {
    let text = String::from_utf8_lossy(bytes);
    let line = text
        .lines()
        .find(|line| line.starts_with("-> scrypt "))
        .expect("the vault has a scrypt stanza");
    line.split(' ')
        .nth(3)
        .expect("a salt and a work factor")
        .parse()
        .expect("a number")
}

#[test]
fn a_new_vault_is_locked_at_a_fixed_work_factor() {
    let created =
        format::create("correct-horse-vault-work-factor", &Body::default()).expect("create");
    assert_eq!(scrypt_work_factor(&created.bytes), 18);
    let fixture = std::fs::read(fixture_path()).expect("read the fixture");
    assert_eq!(scrypt_work_factor(&fixture), 18);
}
