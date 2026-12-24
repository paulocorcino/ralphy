use super::*;

fn store() -> PathBuf {
    PathBuf::from("a-store")
}

#[test]
fn a_failure_is_one_entry_that_keeps_its_first_time() {
    let kept = Kept::default();
    kept.failed(&store(), &Secret::DeviceKey, &Reason::Damaged);
    let first = kept.closed_in(&store());
    kept.failed(&store(), &Secret::DeviceKey, &Reason::OtherStoreKey);
    let second = kept.closed_in(&store());
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].since(), first[0].since());
    assert!(second[0].text().contains("another store key"));
}

#[test]
fn a_secret_that_opens_again_is_not_listed() {
    let kept = Kept::default();
    kept.failed(&store(), &Secret::DeviceKey, &Reason::Damaged);
    kept.failed(&store(), &Secret::TotpSeed, &Reason::Damaged);
    kept.opened(&store(), &Secret::DeviceKey);
    let left = kept.closed_in(&store());
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].key(), "totp-seed");
}

#[test]
fn a_store_has_its_own_level_and_failures() {
    let kept = Kept::default();
    kept.level_read(&store(), &Ok(ProtectionLevel::ThisMachine));
    kept.failed(&store(), &Secret::PasswordHash, &Reason::Plain);
    let other = PathBuf::from("another-store");
    assert_eq!(kept.level_in(&store()), Some(ProtectionLevel::ThisMachine));
    assert_eq!(kept.level_in(&other), None);
    assert_eq!(kept.closed_in(&other).len(), 0);
}

#[test]
fn a_store_key_that_does_not_open_is_named_with_no_level() {
    let kept = Kept::default();
    kept.level_read(&store(), &Err(StoreKeyError::Missing));
    assert_eq!(kept.level_in(&store()), None);
    let [closed] = kept.closed_in(&store()).try_into().expect("one entry");
    assert_eq!(closed.key(), "store-key");
    assert!(closed
        .text()
        .starts_with("The store key does not open: the store key is missing."));
}

#[test]
fn each_vault_identity_has_its_own_key() {
    let id = |id: &str| Secret::VaultIdentity { id: id.to_owned() };
    let old = Secret::OldVaultIdentity { id: "a".to_owned() };
    let kept = Kept::default();
    for secret in [id("a"), id("b"), old] {
        kept.failed(&store(), &secret, &Reason::Damaged);
    }
    let keys: Vec<String> = kept.closed_in(&store()).iter().map(Closed::key).collect();
    assert_eq!(
        keys,
        [
            "vault-identity:a",
            "vault-identity:b",
            "vault-identity:a:old"
        ]
    );
}
