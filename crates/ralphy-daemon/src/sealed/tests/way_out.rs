//! The way out that the text of the store key names (ADR-0109 D5): it is proved here with the
//! actions that the texts ask for.

use super::*;
use crate::vault::{run as run_vault, VaultVerb};
use crate::{auth, device, enroll_totp_at, password, set_password_at, totp};

const PASSWORD: &str = "correct-horse-vault-way-out";

/// A header that DPAPI made the key, with bytes that no account opens, on every platform.
const UNOPENABLE: &[u8] = b"RALPHY-STORE-KEY 1 dpapi\n12345678not what DPAPI made";

fn start(store: &Path) -> FirstSealing {
    let first = first::run(
        store,
        &first::Host {
            mechanisms: &[],
            delete_old_telegram_config: &|_| Ok(()),
            in_settings: &[],
            add_passphrase: &|_| Ok(()),
        },
        &mut || {},
    );
    keep_standing(store, &first);
    first
}

fn delete(store: &Path, name: &str) {
    std::fs::remove_file(store.join(name)).unwrap();
}

fn listed(store: &Path) -> Vec<String> {
    KEPT.closed_in(store).iter().map(Closed::key).collect()
}

fn vault_verb(verb: VaultVerb, checkout: &Path, store: &Path) -> serde_json::Value {
    let payload = serde_json::json!({
        "repo": "demo", "password": PASSWORD, "confirm": PASSWORD,
    });
    run_vault(verb, checkout, store, &payload)
}

#[test]
fn a_store_key_that_does_not_open_has_a_way_out() {
    let (root, checkout) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let store = root.path();
    let token = auth::token_path_in(store);
    let seed = totp::seed_path_in(store);
    let key = device::key_path_in(store);

    auth::ensure_token_at(&token).unwrap();
    totp::ensure_seed_at(&seed).unwrap();
    device::DeviceKey::load_or_create(&key).unwrap();
    set_password_at(store, Some("a password")).unwrap();
    let created = vault_verb(VaultVerb::Create, checkout.path(), store);
    assert_eq!(created["status"], "ok", "{created}");
    assert!(start(store).closed.is_empty());
    assert_eq!(listed(store).len(), 0);

    // Before: no action of a secret works, and the one request is the store key's.
    std::fs::write(store.join("store-key"), UNOPENABLE).unwrap();
    assert!(matches!(
        start(store).level,
        Err(StoreKeyError::Mechanism(_))
    ));
    assert_eq!(listed(store), ["store-key"]);
    delete(store, "daemon-password");
    assert!(set_password_at(store, Some("a new password")).is_err());
    let refused = vault_verb(VaultVerb::Open, checkout.path(), store);
    assert_eq!(refused["status"], "error", "{refused}");

    // The way out: each old file fails for its own reason, and its own action is named.
    for name in ["store-key", "sealing.json"] {
        std::fs::rename(store.join(name), checkout.path().join(name)).unwrap();
    }
    let first = start(store);
    assert!(matches!(first.level, Ok(ProtectionLevel::OwnerOnly)));
    for error in &first.closed {
        assert!(matches!(error.reason, Reason::OtherStoreKey), "{error}");
        let advice = error.advice().to_lowercase();
        assert!(advice.contains("delete the file "), "{error}");
    }
    assert_eq!(listed(store).len(), 4, "{:?}", listed(store));

    // One secret at a time: each works while the others still do not open.
    set_password_at(store, Some("a new password")).unwrap();
    let hash = password::load_from(&password::password_path_in(store)).unwrap();
    assert!(hash.expect("a password").verify("a new password"));

    delete(store, "daemon-token");
    assert!(auth::ensure_token_at(&token).unwrap().1, "a new token");
    assert_eq!(listed(store).len(), 3);

    delete(store, "daemon-totp");
    enroll_totp_at(store).unwrap();
    let pending = totp::pending_seed_path_in(store);
    let new_seed = totp::load_seed_from(&pending).unwrap().expect("a seed");
    let code = new_seed.code_at(1);
    assert!(totp::confirm_pending_at(&pending, &seed, &code, 59).unwrap());

    delete(store, "daemon-device-key");
    device::DeviceKey::load_or_create(&key).unwrap();

    let state = |verb| vault_verb(verb, checkout.path(), store);
    assert_eq!(state(VaultVerb::State)["state"], "closed");
    let opened = state(VaultVerb::Open);
    assert_eq!(opened["status"], "ok", "{opened}");
    assert_eq!(state(VaultVerb::State)["state"], "open");

    assert_eq!(listed(store).len(), 0);
    // The next start has nothing left to seal, and refuses a plain file again.
    assert!(start(store).closed.is_empty());
    for path in [&token, &seed, &key] {
        assert!(blob::is_sealed(&std::fs::read(path).unwrap()));
        std::fs::write(path, "plain").unwrap();
    }
    assert!(matches!(reason(store, &Secret::DaemonToken), Reason::Plain));
}

#[test]
fn a_record_that_does_not_read_has_a_way_out() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    let token = auth::token_path_in(store);
    let value = auth::ensure_token_at(&token).unwrap().0;
    set_password_at(store, Some("a password")).unwrap();
    assert!(start(store).closed.is_empty());

    std::fs::write(store.join("sealing.json"), "not JSON").unwrap();
    assert!(matches!(start(store).level, Err(StoreKeyError::Record(_))));
    assert_eq!(listed(store), ["store-key"]);

    // With no store key, a new record alone would lose every secret: the backup comes first.
    let store_key = std::fs::read(store.join("store-key")).unwrap();
    delete(store, "store-key");
    start(store);
    let text = KEPT.closed_in(store)[0].text();
    let (_, action) = text
        .split_once("The file store-key is missing too: ")
        .expect(&text);
    assert!(
        action.starts_with("first put it back from a backup. Then stop the daemon, delete"),
        "{text}"
    );
    std::fs::write(store.join("store-key"), store_key).unwrap();

    delete(store, "sealing.json");
    assert!(start(store).closed.is_empty());
    assert_eq!(listed(store).len(), 0);
    assert_eq!(auth::ensure_token_at(&token).unwrap(), (value, false));
    std::fs::write(&token, "plain").unwrap();
    assert!(matches!(reason(store, &Secret::DaemonToken), Reason::Plain));
}
