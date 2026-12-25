use std::sync::Barrier;
use std::time::Duration;

use data_encoding::BASE64;

use super::*;

/// The public half is the bytes `PEER`.
pub(super) const PUBLIC: &str = "ssh-ed25519 UEVFUg== ralphy-peer@anvil\n";

fn string(bytes: &[u8]) -> Vec<u8> {
    let length = u32::try_from(bytes.len()).unwrap();
    [&length.to_be_bytes(), bytes].concat()
}

/// A private key file whose header names `cipher`.
pub(super) fn private(cipher: &str) -> String {
    private_of(b"PEER", cipher)
}

/// [`private`] with the public half `public`.
pub(super) fn private_of(public: &[u8], cipher: &str) -> String {
    let parts = [
        b"openssh-key-v1\0".to_vec(),
        string(cipher.as_bytes()),
        string(b"bcrypt"),
        string(b"options"),
        1u32.to_be_bytes().to_vec(),
        string(public),
        string(b"the private half"),
    ];
    let label = "OPENSSH PRIVATE KEY";
    let body = BASE64.encode(&parts.concat());
    let (first, last) = body.split_at(40);
    format!("-----BEGIN {label}-----\n{first}\n{last}\n-----END {label}-----\n")
}

pub(super) fn write_key(path: &Path, cipher: &str) -> Result<()> {
    std::fs::write(path, private(cipher))?;
    std::fs::write(generation::public_path(path), PUBLIC)?;
    Ok(())
}

pub(super) fn encrypted(key: &NewKey<'_>) -> Result<()> {
    write_key(key.path, "aes256-ctr")
}

pub(super) fn no_keygen(_: &NewKey<'_>) -> Result<()> {
    panic!("a key was generated")
}

#[test]
fn peer_key_is_owner_only_and_generated_once() {
    let store = tempfile::tempdir().expect("a temp store");
    let first = ensure_peer_key(store.path(), encrypted).expect("a first key");
    assert_eq!(first.public_line, PUBLIC.trim());
    assert!(owner_only::is_owner_only(&first.path).unwrap());
    let passphrase = first.passphrase.clone().expect("a passphrase");
    assert_eq!(passphrase.expose().len(), 43, "32 bytes in base64url");
    assert!(!format!("{first:?}").contains(passphrase.expose()));

    let second = ensure_peer_key(store.path(), no_keygen).expect("the same key");
    assert_eq!(second, first);
}

#[test]
fn a_key_with_no_generation_keeps_working() {
    let store = tempfile::tempdir().unwrap();
    let path = key_path_in(store.path());
    std::fs::create_dir(store.path().join("ssh")).unwrap();
    write_key(&path, "none").unwrap();
    let key = ensure_peer_key(store.path(), no_keygen).unwrap();
    assert_eq!((&key.path, &key.passphrase), (&path, &None));
    assert_eq!(current_key_path(store.path()).unwrap(), Some(path));
}

#[test]
fn a_pointer_that_does_not_read_is_never_no_key() {
    let store = tempfile::tempdir().unwrap();
    let pointer = store.path().join("ssh").join("peer-key.json");
    std::fs::create_dir(store.path().join("ssh")).unwrap();
    write_key(&key_path_in(store.path()), "none").unwrap();
    for text in [
        "not JSON",
        r#"{"version":2,"current":"0011223344556677"}"#,
        r#"{"version":1,"current":"../../notes"}"#,
        r#"{"version":1,"current":""}"#,
    ] {
        std::fs::write(&pointer, text).unwrap();
        let why = ensure_peer_key(store.path(), no_keygen).unwrap_err();
        assert!(format!("{why:#}").contains("peer-key.json"), "{why:#}");
        assert!(current_key_path(store.path()).is_err(), "{text}");
        assert_eq!(std::fs::read_to_string(&pointer).unwrap(), text);
    }
}

#[test]
fn two_flows_at_once_make_one_key() {
    let store = tempfile::tempdir().unwrap();
    let start = Barrier::new(2);
    let slow = |key: &NewKey<'_>| {
        std::thread::sleep(Duration::from_millis(200));
        encrypted(key)
    };
    let flow = || {
        start.wait();
        ensure_peer_key(store.path(), slow).unwrap()
    };
    let (one, two) = std::thread::scope(|scope| {
        let other = scope.spawn(flow);
        (flow(), other.join().unwrap())
    });
    assert_eq!(one, two);
}

#[test]
fn the_header_says_if_the_key_has_a_passphrase() {
    let header = |cipher| read_header(private(cipher).as_bytes()).unwrap();
    assert!(!header("none").encrypted);
    assert!(header("aes256-ctr").encrypted);
    assert_eq!(header("none").public_body, "UEVFUg==");
    // A length that goes past the end of the file.
    let long = private("none").replace("b3BlbnNzaC1rZXktdjEAAAAA", "b3BlbnNzaC1rZXktdjEA////");
    let whole = private("none");
    let (cut, _) = whole.rsplit_once("-----END").unwrap();
    for file in ["", "PRIVATE", PUBLIC, &long, cut] {
        assert!(read_header(file.as_bytes()).is_err(), "{file}");
    }
}

#[test]
fn peer_key_body_is_the_second_field() {
    assert_eq!(key_body(PUBLIC), Some("UEVFUg=="));
    assert_eq!(key_body("ssh-ed25519"), None);
}
