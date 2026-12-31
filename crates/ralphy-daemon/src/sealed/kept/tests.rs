use super::*;
use crate::sealed::{RecordError, WindowsAccountError};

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

/// The secrets that wait for the store key are one request with one action: the store key's.
#[test]
fn a_store_key_that_does_not_open_is_one_entry() {
    let kept = Kept::default();
    let refused = || Reason::StoreKey(StoreKeyError::Mechanism("no answer".to_owned()));
    kept.failed(&store(), &Secret::DaemonToken, &refused());
    kept.failed(&store(), &Secret::DeviceKey, &Reason::Damaged);
    kept.failed(&store(), &Secret::TotpSeed, &refused());
    let closed = kept.closed_in(&store());
    let keys: Vec<String> = closed.iter().map(Closed::key).collect();
    assert_eq!(keys, ["store-key", "device-key"]);
    let text = closed[0].text();
    let steps = [
        "The store key does not open: the system does not open the store key: no answer. ",
        "First start the daemon again. When that does not help, ",
        "open the store as the account and on the computer that sealed it. ",
        "first keep a copy of the one that is there now, then put the backup in its place",
        "Only when nothing helps: ",
        "move the files store-key and sealing.json from the Ralphy store to another folder",
        "start the daemon again. ",
        "Then replace each secret, one by one.",
    ];
    let mut rest = text.as_str();
    for step in steps {
        rest = rest
            .split_once(step)
            .unwrap_or_else(|| panic!("{step}: {text}"))
            .1;
    }
    assert_eq!(rest, "");
}

/// The key can be good: a slow disk, an older Ralphy or a full disk is no reason to end it.
#[test]
fn no_advice_deletes_a_store_key_that_is_there() {
    let some = || "a reason".to_owned();
    for (reason, first) in [
        (
            StoreKeyError::Mechanism(some()),
            "First start the daemon again. ",
        ),
        (
            StoreKeyError::WindowsAccount(WindowsAccountError::Refused(some())),
            "First start the Ralphy daemon on Windows once, or update Ralphy on Windows, and start",
        ),
        (
            StoreKeyError::WindowsAccount(WindowsAccountError::NotStarted(some())),
            "First wait some minutes: a running daemon tries again by itself. If it stays so, \
             start the Ralphy daemon on Windows once, or update Ralphy on Windows. ",
        ),
        (
            StoreKeyError::WindowsAccount(WindowsAccountError::NoAnswer(some())),
            "First wait some minutes: a running daemon tries again by itself. If it stays so, \
             start the Ralphy daemon on Windows once, or update Ralphy on Windows. ",
        ),
        (
            StoreKeyError::Read(some()),
            "First start the daemon again. ",
        ),
        (StoreKeyError::Damaged, "First update Ralphy, "),
        (
            StoreKeyError::Write(some()),
            "Check that the disk has free space ",
        ),
    ] {
        let text = advice::of_store_key(&reason);
        assert!(text.contains(&format!(". {first}")), "{text}");
        assert!(!text.contains("delete"), "{text}");
    }
    let other = advice::of_secret(&Secret::DeviceKey, &Reason::OtherStoreKey);
    let copy = "First put the file store-key that sealed it back, if you have a copy of it, \
                after you keep a copy of the one that is there now";
    assert!(other.contains(copy), "{other}");
}

/// A record that does not read says nothing against the store key: to delete a good one loses
/// every secret.
#[test]
fn an_unreadable_record_asks_to_keep_the_store_key() {
    let kept = Kept::default();
    let error = RecordError {
        why: "not JSON".to_owned(),
        store_key_absent: false,
    };
    kept.level_read(&store(), &Err(StoreKeyError::Record(error)));
    let text = kept.closed_in(&store())[0].text();
    assert!(text.contains("delete the file sealing.json"), "{text}");
    assert!(text.ends_with("Keep the file store-key."), "{text}");
}

#[test]
fn a_store_that_cannot_be_written_is_not_listed() {
    let kept = Kept::default();
    kept.level_read(
        &store(),
        &Err(StoreKeyError::Write("the disk is full".to_owned())),
    );
    assert_eq!(kept.closed_in(&store()), []);
}

/// Nothing opens an old vault identity again until a conflict: only a start ends its request.
#[test]
fn an_old_vault_identity_asks_for_a_start() {
    let secret = Secret::OldVaultIdentity { id: "a".to_owned() };
    let text = advice::of_secret(&secret, &Reason::Damaged);
    assert!(text.contains("vaults/a.old.identity"), "{text}");
    assert!(text.ends_with(", and start it again."), "{text}");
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

/// The value of such a file can be good, and a file that was not written does not exist.
#[test]
fn a_delete_is_not_the_first_advice_for_a_value_that_can_be_good() {
    let text = |reason| advice::of_secret(&Secret::TotpSeed, &reason);
    let read = text(Reason::Read("access is denied".to_owned()));
    assert!(
        read.contains("First check that this account can read the file"),
        "{read}"
    );
    let newer = text(Reason::UnknownFormat);
    assert!(newer.contains("First update Ralphy"), "{newer}");
    let write = text(Reason::Write("the disk is full".to_owned()));
    assert!(!write.contains("delete"), "{write}");
}
