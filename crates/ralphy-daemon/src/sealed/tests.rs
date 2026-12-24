use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

mod way_out;

const VALUE: &[u8] = b"the value of the secret";

/// A store whose store key no mechanism protects, so a test runs the same everywhere.
fn sealed_store() -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    let level = ensure_store_key_with(store.path(), &[]).unwrap();
    assert_eq!(level, ProtectionLevel::OwnerOnly);
    store
}

/// Records that the first sealing reached `kind`.
fn record_sealed(store: &Path, kind: &str) {
    let record =
        format!(r#"{{"version":1,"secrets":{{"{kind}":"sealed"}},"done":[],"pending":[]}}"#);
    std::fs::write(store.join("sealing.json"), record).unwrap();
}

fn vault(id: &str) -> Secret {
    Secret::VaultIdentity { id: id.to_owned() }
}

fn every_secret() -> Vec<Secret> {
    vec![
        Secret::DaemonToken,
        Secret::TotpSeed,
        Secret::PendingTotpSeed,
        Secret::DeviceKey,
        Secret::PasswordHash,
        vault("a"),
        vault("b"),
        Secret::PeerGrants,
    ]
}

fn reason(store: &Path, secret: &Secret) -> Reason {
    open_sealed(store, secret).expect_err("it opened").reason
}

fn contains(file: &[u8], part: &[u8]) -> bool {
    file.windows(part.len()).any(|window| window == part)
}

#[test]
fn a_sealed_secret_opens_again() {
    let store = sealed_store();
    for secret in every_secret() {
        assert!(open_sealed(store.path(), &secret).unwrap().is_none());
        seal_owner_only(store.path(), &secret, VALUE).unwrap();

        let path = secret.path_in(store.path());
        let file = std::fs::read(&path).unwrap();
        assert!(!contains(&file, VALUE), "{secret} is in clear");
        assert!(owner_only::is_owner_only(&path).unwrap());
        let opened = open_sealed(store.path(), &secret).unwrap().unwrap();
        assert_eq!(opened.as_slice(), VALUE);
    }
}

/// The file format is on disk of every host: this is its layout, written out by hand.
#[test]
fn the_sealed_file_keeps_the_layout_of_version_1() {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};

    let store = sealed_store();
    seal_owner_only(store.path(), &vault("a1"), VALUE).unwrap();

    let key_file = std::fs::read(store.path().join("store-key")).unwrap();
    let key = key_file
        .strip_prefix(b"RALPHY-STORE-KEY 1 owner-only\n")
        .unwrap();
    let (key_id, key) = key.split_at(8);
    let file = std::fs::read(store.path().join("vaults/a1.identity")).unwrap();
    let body = file.strip_prefix(b"RALPHY-SEALED 1\n").unwrap();
    let (file_key_id, body) = body.split_at(8);
    let (nonce, sealed) = body.split_at(24);
    assert_eq!(file_key_id, key_id);

    let aad = [
        b"\x10\0\0\0\0\0\0\0RALPHY-SEALED 1\n\x08\0\0\0\0\0\0\0".as_slice(),
        key_id,
        b"\x0e\0\0\0\0\0\0\0vault-identity\x02\0\0\0\0\0\0\0a1",
    ]
    .concat();
    let cipher = chacha20poly1305::XChaCha20Poly1305::new_from_slice(key).unwrap();
    let nonce = chacha20poly1305::XNonce::try_from(nonce).unwrap();
    let payload = Payload {
        msg: sealed,
        aad: &aad,
    };
    assert_eq!(cipher.decrypt(&nonce, payload).unwrap(), VALUE);
}

#[test]
fn a_file_of_another_secret_does_not_open() {
    let store = sealed_store();
    for from in every_secret() {
        seal_owner_only(store.path(), &from, VALUE).unwrap();
        let file = std::fs::read(from.path_in(store.path())).unwrap();
        for to in every_secret().into_iter().filter(|to| *to != from) {
            std::fs::create_dir_all(store.path().join("vaults")).unwrap();
            std::fs::write(to.path_in(store.path()), &file).unwrap();
            let reason = reason(store.path(), &to);
            assert!(matches!(reason, Reason::Damaged), "{from:?} as {to:?}");
        }
    }
}

/// A conflict sets the vault identity aside, and takes it back, with a rename.
#[test]
fn a_renamed_vault_identity_opens_as_the_old_one() {
    let store = sealed_store();
    let old = Secret::OldVaultIdentity { id: "a".to_owned() };
    seal_owner_only(store.path(), &vault("a"), VALUE).unwrap();
    std::fs::rename(vault("a").path_in(store.path()), old.path_in(store.path())).unwrap();
    let opened = open_sealed(store.path(), &old).unwrap().unwrap();
    assert_eq!(opened.as_slice(), VALUE);
}

#[test]
fn a_changed_byte_does_not_open() {
    let store = sealed_store();
    let secret = Secret::DaemonToken;
    seal_owner_only(store.path(), &secret, VALUE).unwrap();
    record_sealed(store.path(), "daemon-token");
    let path = secret.path_in(store.path());
    let good = std::fs::read(&path).unwrap();
    for at in 0..good.len() {
        let mut changed = good.clone();
        changed[at] ^= 1;
        std::fs::write(&path, &changed).unwrap();
        assert!(open_sealed(store.path(), &secret).is_err(), "byte {at}");
        std::fs::write(&path, &good[..at]).unwrap();
        assert!(open_sealed(store.path(), &secret).is_err(), "cut at {at}");
    }
}

#[test]
fn another_store_key_is_a_named_error() {
    let (here, elsewhere) = (sealed_store(), sealed_store());
    let secret = Secret::DaemonToken;
    seal_owner_only(elsewhere.path(), &secret, VALUE).unwrap();
    std::fs::copy(
        secret.path_in(elsewhere.path()),
        secret.path_in(here.path()),
    )
    .unwrap();
    let error = open_sealed(here.path(), &secret).unwrap_err();
    assert!(matches!(error.reason, Reason::OtherStoreKey));
    assert_eq!(
        error.to_string(),
        "the daemon token cannot be used: it was sealed with another store key"
    );
}

#[test]
fn a_store_with_no_store_key_keeps_plain_files() {
    let store = tempfile::tempdir().unwrap();
    let secret = Secret::DaemonToken;
    seal_owner_only(store.path(), &secret, VALUE).unwrap();
    let path = secret.path_in(store.path());
    assert_eq!(std::fs::read(&path).unwrap(), VALUE);
    assert!(owner_only::is_owner_only(&path).unwrap());
    assert_eq!(protection_level(store.path()).unwrap(), None);
    // The first sealing reads the plain value after the store key is made.
    ensure_store_key_with(store.path(), &[]).unwrap();
    let opened = open_sealed(store.path(), &secret).unwrap().unwrap();
    assert_eq!(opened.as_slice(), VALUE);
}

#[test]
fn a_recorded_kind_refuses_a_plain_file() {
    let store = sealed_store();
    record_sealed(store.path(), "daemon-token");
    for secret in [Secret::DaemonToken, Secret::DeviceKey] {
        std::fs::write(secret.path_in(store.path()), VALUE).unwrap();
    }
    assert!(matches!(
        reason(store.path(), &Secret::DaemonToken),
        Reason::Plain
    ));
    assert!(open_sealed(store.path(), &Secret::DeviceKey)
        .unwrap()
        .is_some());
}

#[test]
fn a_lost_store_key_is_an_error_and_is_not_made_again() {
    let store = sealed_store();
    let secret = Secret::DaemonToken;
    seal_owner_only(store.path(), &secret, VALUE).unwrap();
    record_sealed(store.path(), "daemon-token");
    std::fs::remove_file(store.path().join("store-key")).unwrap();

    let missing = Reason::StoreKey(StoreKeyError::Missing).to_string();
    assert_eq!(reason(store.path(), &secret).to_string(), missing);
    let error = seal_owner_only(store.path(), &secret, VALUE).unwrap_err();
    assert_eq!(error.reason.to_string(), missing);
    assert!(matches!(
        ensure_store_key(store.path()),
        Err(StoreKeyError::Missing)
    ));
    assert!(!store.path().join("store-key").exists());
}

#[test]
fn a_record_that_does_not_read_is_an_error() {
    let store = sealed_store();
    let secret = Secret::DaemonToken;
    std::fs::write(secret.path_in(store.path()), VALUE).unwrap();
    for record in ["", r#"{"version":2,"secrets":{}}"#] {
        std::fs::write(store.path().join("sealing.json"), record).unwrap();
        assert!(matches!(reason(store.path(), &secret), Reason::Record(_)));
    }
}

#[test]
fn a_file_that_does_not_open_is_not_minted_again() {
    let store = sealed_store();
    let path = Secret::DaemonToken.path_in(store.path());
    for file in [b"".as_slice(), b"RALPHY-SEALED 1\n", b"RALPHY-SEALED 2\n"] {
        std::fs::write(&path, file).unwrap();
        let mint = || panic!("minted in place of a file that exists");
        assert!(open_or_mint(store.path(), &Secret::DaemonToken, mint).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), file);
    }
}

/// The daemon token, the two seeds and the device key: each is minted sealed, once, and never
/// in place of a file that does not open.
#[test]
fn token_seed_and_device_key_are_minted_by_one_function() {
    use crate::{auth, device, totp};

    type Mint = fn(&Path) -> anyhow::Result<()>;
    let token: Mint = |path| auth::ensure_token_at(path).map(|_| ());
    let seed: Mint = |path| totp::ensure_seed_at(path).map(|_| ());
    let device_key: Mint = |path| device::DeviceKey::load_or_create(path).map(|_| ());
    let store = sealed_store();
    for (secret, mint) in [
        (Secret::DaemonToken, token),
        (Secret::TotpSeed, seed),
        (Secret::PendingTotpSeed, seed),
        (Secret::DeviceKey, device_key),
    ] {
        let path = secret.path_in(store.path());
        mint(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        assert!(blob::is_sealed(&file), "{secret} is in clear");
        mint(&path).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            file,
            "{secret} is minted again"
        );

        for kept in [b"".as_slice(), &file[..file.len() - 1]] {
            std::fs::write(&path, kept).unwrap();
            let error = mint(&path).unwrap_err().to_string();
            let named = format!("the {secret} cannot be used: ");
            assert!(error.starts_with(&named), "{error}");
            assert_eq!(std::fs::read(&path).unwrap(), kept, "{secret} is replaced");
        }
    }
}

/// The list is oldest first, so a failure that starts again goes to its end.
#[test]
fn a_value_that_does_not_read_is_listed_once_from_its_first_time() {
    use crate::{device, totp};

    let store = sealed_store();
    let (seed, key) = (Secret::TotpSeed, Secret::DeviceKey);
    for secret in [&seed, &key] {
        seal_owner_only(store.path(), secret, b"not a value").unwrap();
    }
    let read_seed = || totp::load_seed_from(&seed.path_in(store.path())).is_err();
    let read_key = || device::DeviceKey::load_or_create(&key.path_in(store.path())).is_err();
    assert!(read_seed() && read_key() && read_seed());
    let listed = KEPT.closed_in(store.path());
    let keys: Vec<String> = listed.iter().map(Closed::key).collect();
    assert_eq!(keys, ["totp-seed", "device-key"]);
}

/// Names the store for the copies of this test binary that mint in it.
const MINT_STORE: &str = "RALPHY_TEST_MINT_STORE";

/// Runs as the test and, with [`MINT_STORE`], as each process that mints. The pause inside the
/// mint makes the processes overlap.
#[test]
fn two_mints_end_with_one_secret() {
    if let Some(store) = std::env::var_os(MINT_STORE) {
        let mint = || {
            std::thread::sleep(std::time::Duration::from_secs(1));
            Zeroizing::new(format!("minted by {}", std::process::id()).into_bytes())
        };
        let (value, minted) = open_or_mint(Path::new(&store), &Secret::DaemonToken, mint).unwrap();
        println!("result={minted}:{}", String::from_utf8_lossy(&value));
        return;
    }
    let store = sealed_store();
    let children: Vec<_> = (0..2)
        .map(|_| {
            Command::new(std::env::current_exe().unwrap())
                .args(["two_mints_end_with_one_secret", "--nocapture"])
                .env(MINT_STORE, store.path())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut results: Vec<String> = children
        .into_iter()
        .map(|child| {
            let output = child.wait_with_output().unwrap();
            let text = String::from_utf8(output.stdout).unwrap();
            let (_, result) = text
                .split_once("result=")
                .expect("the child minted nothing");
            result.lines().next().unwrap().to_owned()
        })
        .collect();
    results.sort();

    let kept = open_sealed(store.path(), &Secret::DaemonToken)
        .unwrap()
        .unwrap();
    let kept = String::from_utf8_lossy(&kept);
    assert_eq!(results, [format!("false:{kept}"), format!("true:{kept}")]);
}

#[test]
fn no_mechanism_keeps_the_key_owner_only() {
    let store = sealed_store();
    let path = store.path().join("store-key");
    let file = std::fs::read(&path).unwrap();
    assert!(file.starts_with(b"RALPHY-STORE-KEY 1 owner-only\n"));
    assert!(owner_only::is_owner_only(&path).unwrap());
    assert_eq!(
        protection_level(store.path()).unwrap(),
        Some(ProtectionLevel::OwnerOnly)
    );
    // The mechanism is chosen once: a stronger one that works now does not replace the key.
    ensure_store_key(store.path()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), file);
}

/// A mechanism that protects the key and does not open it again would leave a key file that no
/// start can use: the next mechanism of the order takes its place.
#[test]
fn a_mechanism_that_does_not_open_is_not_chosen() {
    let order = [Mechanism::Unopenable, Mechanism::OwnerOnly];
    for mechanisms in [&order[..], &order[..1]] {
        let store = tempfile::tempdir().unwrap();
        let level = ensure_store_key_with(store.path(), mechanisms).unwrap();
        assert_eq!(level, ProtectionLevel::OwnerOnly);
        assert!(store_key::open(store.path()).unwrap().is_some());
    }
}

#[cfg(windows)]
#[test]
fn dpapi_protects_and_opens_the_store_key() {
    let store = tempfile::tempdir().unwrap();
    let level = ensure_store_key(store.path()).unwrap();
    assert_eq!(level, ProtectionLevel::System);
    let path = store.path().join("store-key");
    let file = std::fs::read(&path).unwrap();
    assert!(file.starts_with(b"RALPHY-STORE-KEY 1 dpapi\n"));
    let key = store_key::open(store.path()).unwrap().unwrap();
    assert!(!contains(&file, key.bytes()), "the store key is in clear");

    let mut changed = file.clone();
    *changed.last_mut().unwrap() ^= 1;
    std::fs::write(&path, &changed).unwrap();
    assert!(matches!(
        ensure_store_key(store.path()),
        Err(StoreKeyError::Mechanism(_))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), changed);
}
