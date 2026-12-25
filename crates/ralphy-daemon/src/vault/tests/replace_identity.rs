//! The identity of a vault is replaced once, when its password is typed (ADR-0109 D6), on temp
//! repos and temp daemon stores that seal their secrets.

use std::path::{Path, PathBuf};
use std::process::Command;

use age::secrecy::ExposeSecret;
use serde_json::{json, Value};

use super::fixture_body;
use crate::vault::body::Body;
use crate::vault::format;
use crate::vault::keystore::KeyStore;
use crate::vault::{capture, relay, run, VaultVerb, FILE_NAME};

/// One host: a checkout in a git repo, and a daemon store.
struct Host {
    repo: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Host {
    /// A host whose checkout has no vault, with a store that keeps its secrets in plain files.
    fn plain() -> Host {
        let host = Host {
            repo: tempfile::tempdir().expect("a temp repo"),
            store: tempfile::tempdir().expect("a temp store"),
        };
        let out = Command::new("git")
            .arg("-C")
            .arg(host.path())
            .args(["init", "-q"])
            .output()
            .expect("git is on PATH in the test environment");
        assert!(out.status.success(), "git init: {out:?}");
        host
    }

    fn sealed() -> Host {
        let host = Host::plain();
        crate::sealed::ensure_store_key(host.store.path()).expect("a store key");
        host
    }

    /// The vault of `password` open on this host, as a host that never typed it again has it.
    fn with_open_vault(self, password: &str) -> Host {
        let created = format::create(password, &fixture_body()).expect("the vault is made");
        self.write(&created.bytes);
        let keys = self.keys();
        keys.keep(self.path(), &created.identity).expect("kept");
        keys.keep_last(self.path(), &created.bytes).expect("kept");
        self
    }

    fn path(&self) -> &Path {
        self.repo.path()
    }

    fn vault(&self) -> PathBuf {
        self.path().join(FILE_NAME)
    }

    fn read(&self) -> Vec<u8> {
        std::fs::read(self.vault()).expect("the vault reads")
    }

    fn write(&self, bytes: &[u8]) {
        std::fs::write(self.vault(), bytes).expect("the vault is written");
    }

    fn keys(&self) -> KeyStore {
        KeyStore::in_store(self.store.path())
    }

    /// The text of the identity the store keeps.
    fn identity(&self) -> String {
        let identity = self.keys().identity(self.path()).expect("it opens");
        text(&identity.expect("the vault is open"))
    }

    fn has_old_identity(&self) -> bool {
        let old = self.keys().old_identity(self.path());
        old.expect("it opens").is_some()
    }

    fn was_replaced(&self) -> bool {
        format::identity_was_replaced(&self.read()).expect("a vault")
    }

    /// Runs `verb` with `password`; the vault then opens with it and has the same body.
    fn types(&self, verb: VaultVerb, password: &str) {
        let payload = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_ok(&self.run(verb, &payload));
        let opened = format::open(&self.read(), password).expect("the password opens it");
        assert_eq!(opened.body, fixture_body());
    }

    fn state(&self) -> Value {
        self.run(VaultVerb::State, &json!({ "repo": "demo" }))["state"].clone()
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.path(), self.store.path(), payload)
    }
}

fn text(identity: &age::pq::Identity) -> String {
    identity.to_string().expose_secret().to_owned()
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

#[test]
fn a_typed_password_replaces_the_identity() {
    let password = "correct horse vault s3 typed";
    for verb in [VaultVerb::Open, VaultVerb::Check, VaultVerb::Password] {
        let host = Host::sealed().with_open_vault(password);
        let old = host.identity();
        let grant = relay::make(host.store.path(), host.path()).expect("a grant");
        host.types(verb, password);

        assert!(host.was_replaced(), "{verb:?}");
        assert_ne!(host.identity(), old, "{verb:?}");
        let old: age::pq::Identity = old.parse().expect("an identity");
        format::read_body(&host.read(), &old).expect_err("the old identity opens nothing new");
        assert!(!host.has_old_identity(), "the old identity is deleted");
        assert_eq!(host.state(), "open");
        let held = relay::holds(host.store.path(), grant.as_bytes(), host.path());
        assert!(!held, "{verb:?} ends the relay grants");
    }
}

#[test]
fn a_replaced_identity_is_not_replaced_again() {
    let password = "correct horse vault s3 once";
    let host = Host::sealed().with_open_vault(password);
    host.types(VaultVerb::Check, password);
    let (identity, vault) = (host.identity(), host.read());

    host.types(VaultVerb::Check, password);
    host.types(VaultVerb::Open, password);
    assert_eq!(host.read(), vault, "the vault file is not written");
    host.types(VaultVerb::Password, "correct horse vault s3 once new");
    assert!(host.was_replaced());
    assert_eq!(host.identity(), identity);
}

#[test]
fn a_stopped_replacement_still_opens() {
    let password = "correct horse vault s3 stop";
    for steps in 1..=3 {
        let host = Host::sealed().with_open_vault(password);
        let (keys, loaded) = (host.keys(), host.read());
        let old = keys.identity(host.path()).unwrap().expect("open");
        let new = format::replace_identity(&loaded, &fixture_body(), password).expect("new");
        // The old identity is set aside; the new one is kept; the vault file is written.
        let current = if steps == 1 { &old } else { &new.identity };
        keys.replace(host.path(), &old, current).expect("kept");
        if steps == 3 {
            capture::write_over(host.path(), &keys, &loaded, &new.bytes).expect("written");
        }

        let body = capture::read_open(host.path(), &keys);
        assert_eq!(body.expect("it opens with no password"), fixture_body());
        assert_eq!(host.state(), "open", "after {steps} steps");
        host.types(VaultVerb::Check, password);
        assert!(host.was_replaced(), "after {steps} steps");
        assert!(!host.has_old_identity(), "after {steps} steps");
        assert_eq!(host.state(), "open");
    }
}

/// The daemon stops after the vault file is written and before its copy in the store.
#[test]
fn a_stop_between_the_vault_file_and_its_copy_opens_on_each_side() {
    let password = "correct horse vault s3 copy stop";
    for side in ["disk", "saved"] {
        let host = Host::sealed().with_open_vault(password);
        let (keys, loaded) = (host.keys(), host.read());
        let old = keys.identity(host.path()).unwrap().expect("open");
        let new = format::replace_identity(&loaded, &fixture_body(), password).expect("new");
        keys.replace(host.path(), &old, &new.identity)
            .expect("kept");
        capture::replace(&host.vault(), &loaded, &new.bytes).expect("written");
        assert_eq!(host.state(), "changed", "{side}");

        let pick = json!({ "repo": "demo", "side": side });
        assert_ok(&host.run(VaultVerb::Pick, &pick));
        assert_eq!(host.state(), "open", "{side}");
        host.types(VaultVerb::Check, password);
        assert!(host.was_replaced(), "{side}");
        assert!(!host.has_old_identity(), "{side}");
    }
}

#[test]
fn a_second_host_takes_the_new_identity() {
    let password = "correct horse vault s3 hosts";
    let first = Host::sealed().with_open_vault(password);
    let second = Host::sealed();
    second.write(&first.read());
    second
        .keys()
        .keep(
            second.path(),
            &format::open(&first.read(), password).unwrap().identity,
        )
        .expect("the vault is open on both hosts");
    assert_eq!(second.state(), "open");

    first.types(VaultVerb::Check, password);
    second.write(&first.read());
    assert_eq!(second.state(), "changed");
    assert_ok(&second.run(VaultVerb::Pick, &json!({ "repo": "demo", "side": "disk" })));
    assert_eq!(second.state(), "closed", "the old identity opens nothing");
    second.types(VaultVerb::Open, password);
    assert_eq!(second.identity(), first.identity());
    assert_eq!(
        second.read(),
        first.read(),
        "the second host writes nothing"
    );
}

/// In a plain store the new identity would lie in clear, as the old one did.
#[test]
fn a_store_that_seals_nothing_keeps_the_identity() {
    let password = "correct horse vault s3 plain";
    let host = Host::plain().with_open_vault(password);
    host.types(VaultVerb::Check, password);
    assert!(!host.was_replaced());
    crate::sealed::ensure_store_key(host.store.path()).expect("a store key");
    host.types(VaultVerb::Check, password);
    assert!(host.was_replaced(), "the next typed password does it");
}

/// Another program holds the vault file open, so a rename over it is refused.
#[cfg(windows)]
#[test]
fn a_vault_that_cannot_be_written_keeps_its_identity() {
    use std::os::windows::fs::OpenOptionsExt;
    /// `FILE_SHARE_READ` only.
    const SHARE_READ: u32 = 1;
    let password = "correct horse vault s3 unwritable";
    let host = Host::sealed().with_open_vault(password);
    let (identity, vault) = (host.identity(), host.read());
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(host.vault())
        .expect("a handle that refuses a rename");
    host.types(VaultVerb::Check, password);
    drop(held);
    assert_eq!(host.read(), vault);
    assert_eq!(host.identity(), identity);
    assert!(!host.has_old_identity());

    host.types(VaultVerb::Check, password);
    assert!(host.was_replaced(), "the next typed password does it");
}

/// The vault file is written and its kept copy is not: the vault file is written back.
#[test]
fn a_vault_whose_copy_is_not_kept_keeps_its_identity() {
    let password = "correct horse vault s3 no copy";
    let host = Host::sealed().with_open_vault(password);
    let (keys, loaded, identity) = (host.keys(), host.read(), host.identity());
    let old = keys.identity(host.path()).unwrap().expect("open");
    let new = format::replace_identity(&loaded, &Body::default(), password).expect("new");
    keys.replace(host.path(), &old, &new.identity)
        .expect("kept");
    let last = keys.last_path(host.path()).expect("the path of the copy");
    std::fs::remove_file(&last).expect("the copy goes");
    std::fs::create_dir(&last).expect("a folder in its place");
    std::fs::write(last.join("file"), b"x").expect("the folder is not empty");

    capture::write_or_undo(host.path(), &keys, &loaded, &new.bytes).expect_err("no copy");
    assert_eq!(host.read(), loaded);
    assert_eq!(host.identity(), identity);
}

/// The old identity cannot be set aside: the new one is not kept, so the vault still opens.
#[test]
fn the_old_identity_is_set_aside_before_the_new_one_is_kept() {
    let password = "correct horse vault s3 order";
    let host = Host::sealed().with_open_vault(password);
    let (keys, loaded, identity) = (host.keys(), host.read(), host.identity());
    let old = keys.identity(host.path()).unwrap().expect("open");
    let new = format::replace_identity(&loaded, &fixture_body(), password).expect("new");
    let aside = keys.old_identity_path(host.path()).expect("a path");
    std::fs::create_dir_all(&aside).expect("a folder in its place");
    std::fs::write(aside.join("file"), b"x").expect("the folder is not empty");

    keys.replace(host.path(), &old, &new.identity)
        .expect_err("the old identity is not set aside");
    assert_eq!(host.identity(), identity, "the new identity is not kept");
}

/// The proof that the new file opens fails: the replacement is not done, and the old identity
/// stays set aside, so the caller deletes nothing.
#[test]
fn the_old_identity_stays_set_aside_when_the_new_file_does_not_open() {
    let password = "correct horse vault s3 proof";
    let host = Host::sealed().with_open_vault(password);
    let keys = host.keys();
    let refused = capture::replace_identity_proved(host.path(), &keys, password, |_, _| {
        Err(capture::BodyError::Gone)
    });
    assert!(refused.is_err(), "the proof is not ignored");
    assert!(host.has_old_identity());
}
