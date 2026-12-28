//! Read and restore a vault entry (ADR-0092 D10, D15) on a temp checkout and a temp daemon store.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::owner_only::is_owner_only;
use crate::vault::capture;
use crate::vault::entries::{self, Snapshot};
use crate::vault::keystore::KeyStore;
use crate::vault::{refusal, run, VaultCaller, VaultVerb};
use crate::DaemonFailure;

const T1: &str = "2026-12-10T12:00:00Z";
const T2: &str = "2026-12-10T13:00:00Z";
const ENV: &str = "config/app.env";
const ENV_OLD: &[u8] = b"TOKEN=old\n";
const ENV_NEW: &[u8] = b"TOKEN=new\n";
const EDITED: &[u8] = b"TOKEN=edited\n";
const BLOB: &str = "bin/blob.dat";
const BLOB_BYTES: &[u8] = &[0x00, 0x9f, 0x92, 0x96, 0xff];
/// SHA-256 of `ENV_OLD`.
const ENV_OLD_HASH: &str = "a185cfd59d8f7ade83edd578a2a43a691f8b2237ab4171035b3ab60a0d346ea5";

/// A temp checkout with an open vault that keeps two versions of `ENV` and one of `BLOB`;
/// neither file is on the disk.
struct Scene {
    checkout: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Scene {
    fn new(password: &str) -> Scene {
        let scene = Scene {
            checkout: tempfile::tempdir().expect("a temp checkout"),
            store: tempfile::tempdir().expect("a temp store"),
        };
        let create = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_eq!(scene.run(VaultVerb::Create, &create)["status"], "ok");
        scene.keep(ENV, ENV_OLD, false, T1);
        scene.keep(ENV, ENV_NEW, false, T2);
        scene.keep(BLOB, BLOB_BYTES, false, T1);
        scene
    }

    /// Keeps `content` as the current version of `path`, at a fixed time.
    fn keep(&self, path: &str, content: &[u8], executable: bool, time: &str) {
        let keys = KeyStore::in_store(self.store.path());
        let file = Snapshot {
            content,
            executable,
            time,
        };
        let (_, kept) = capture::change(self.checkout.path(), &keys, |body| {
            entries::add(body, path, file)
        })
        .expect("the vault is open");
        kept.expect("the version is kept");
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.checkout.path(), self.store.path(), payload)
    }

    fn read(&self, payload: &Value) -> Value {
        self.run(VaultVerb::Read, payload)
    }

    fn restore(&self, payload: &Value) -> Value {
        self.run(VaultVerb::Restore, payload)
    }

    fn file(&self, rel: &str) -> PathBuf {
        self.checkout.path().join(rel)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.file(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the folder is made");
        }
        std::fs::write(path, bytes).expect("the file is written");
    }
}

fn bytes_of(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("the file reads")
}

/// The reply equals the shared reply file the UI tests read (`ui-tests/fixtures/`).
fn assert_shared(reply: &Value, fixture: &str) {
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(reply, &shared, "the reply differs from its shared fixture");
}

fn assert_failure(reply: &Value, code: &str) {
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply["failure"]["code"], code, "{reply}");
}

#[test]
fn read_gives_text_or_size_hash_and_dates() {
    let scene = Scene::new("correct-horse-vault-v3-read");
    let text = scene.read(&json!({ "repo": "demo", "path": ENV }));
    assert_shared(
        &text,
        include_str!("../../../ui-tests/fixtures/vault.read.json"),
    );
    let older = scene.read(&json!({ "repo": "demo", "path": ENV, "hash": ENV_OLD_HASH }));
    assert_eq!(older["text"], "TOKEN=old\n", "{older}");
    assert_eq!(older["time"], T1, "{older}");

    let binary = scene.read(&json!({ "repo": "demo", "path": BLOB }));
    assert_shared(
        &binary,
        include_str!("../../../ui-tests/fixtures/vault.read--binary.json"),
    );
    assert_eq!(binary.get("text"), None, "a binary entry has no text");
    let encoded = binary["base64"].as_str().expect("the download bytes");
    let decoded = data_encoding::BASE64
        .decode(encoded.as_bytes())
        .expect("base64");
    assert_eq!(decoded, BLOB_BYTES);

    let unknown = json!({ "repo": "demo", "path": ENV, "hash": "0".repeat(64) });
    assert_failure(&scene.read(&unknown), "vault-no-version");
    let missing = json!({ "repo": "demo", "path": "config/other.env" });
    assert_failure(&scene.read(&missing), "vault-no-entry");
}

#[test]
fn restore_without_confirmation_writes_nothing() {
    let scene = Scene::new("correct-horse-vault-v3-no-confirm");
    let asked = scene.restore(&json!({ "repo": "demo", "path": ENV }));
    assert_shared(
        &asked,
        include_str!("../../../ui-tests/fixtures/vault.restore--confirm.json"),
    );
    for confirm in [json!(false), json!("yes"), json!(1)] {
        let payload = json!({ "repo": "demo", "path": ENV, "confirm": confirm, "overwrite": true });
        assert_eq!(scene.restore(&payload)["restored"], false, "{confirm}");
    }
    assert!(!scene.file(ENV).exists(), "the target is not written");
    assert!(!scene.file("config").exists(), "no folder is made");
}

#[test]
fn restore_over_an_existing_file_needs_the_second_confirmation() {
    let scene = Scene::new("correct-horse-vault-v3-overwrite");
    scene.write(ENV, EDITED);
    let confirmed = json!({ "repo": "demo", "path": ENV, "confirm": true });
    let asked = scene.restore(&confirmed);
    assert_shared(
        &asked,
        include_str!("../../../ui-tests/fixtures/vault.restore--overwrite.json"),
    );
    assert_eq!(bytes_of(&scene.file(ENV)), EDITED, "the file is unchanged");

    scene.write(BLOB, b"other bytes");
    let blob = scene.restore(&json!({ "repo": "demo", "path": BLOB, "confirm": true }));
    assert_eq!(blob["ask"], "overwrite", "{blob}");
    let difference = &blob["difference"];
    assert_eq!(difference["kind"], "binary", "{blob}");
    assert_eq!(difference["file"]["size"], 11, "{blob}");
    assert_eq!(difference["version"]["size"], 5, "{blob}");
    let blob_hash = "e92ad0d01485ac7095ffc21874b70b74f9667cf2c937b8ab2527a96d847fb21e";
    assert_eq!(difference["version"]["hash"], blob_hash, "{blob}");
    assert_eq!(difference["file"]["hash"].as_str().map(str::len), Some(64));
    assert_eq!(bytes_of(&scene.file(BLOB)), b"other bytes");

    let both = json!({ "repo": "demo", "path": ENV, "confirm": true, "overwrite": true });
    assert_eq!(scene.restore(&both)["restored"], true);
    assert_eq!(bytes_of(&scene.file(ENV)), ENV_NEW);
}

#[test]
fn a_restored_file_is_owner_only() {
    let scene = Scene::new("correct-horse-vault-v3-owner-only");
    let payload = json!({ "repo": "demo", "path": ENV, "confirm": true });
    assert_eq!(scene.restore(&payload)["restored"], true);
    assert!(is_owner_only(&scene.file(ENV)).expect("the protection reads"));

    scene.write(BLOB, b"a file anyone may read");
    let over = json!({ "repo": "demo", "path": BLOB, "confirm": true, "overwrite": true });
    assert_eq!(scene.restore(&over)["restored"], true);
    assert_eq!(bytes_of(&scene.file(BLOB)), BLOB_BYTES);
    assert!(is_owner_only(&scene.file(BLOB)).expect("the protection reads"));
}

#[test]
fn a_restored_file_is_executable_only_when_the_captured_one_was() {
    let scene = Scene::new("correct-horse-vault-v3-executable");
    scene.keep("bin/run.sh", b"#!/bin/sh\necho run\n", true, T2);
    for path in ["bin/run.sh", ENV] {
        let payload = json!({ "repo": "demo", "path": path, "confirm": true });
        assert_eq!(scene.restore(&payload)["restored"], true, "{path}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |rel: &str| {
            let meta = std::fs::metadata(scene.file(rel)).expect("the file is there");
            meta.permissions().mode() & 0o777
        };
        assert_eq!(mode("bin/run.sh"), 0o700);
        assert_eq!(mode(ENV), 0o600);
    }
    // Windows has no execute bit: both files get the one protected DACL.
    #[cfg(windows)]
    for path in ["bin/run.sh", ENV] {
        assert!(
            is_owner_only(&scene.file(path)).expect("the DACL reads"),
            "{path}"
        );
    }
}

#[test]
fn restore_is_refused_to_a_bearer_caller() {
    for verb in [VaultVerb::Restore, VaultVerb::Read] {
        assert_eq!(
            refusal(verb, VaultCaller::Bearer, true),
            Some(DaemonFailure::VaultOperatorOnly),
            "{verb:?}"
        );
    }
}

#[test]
fn read_and_restore_are_refused_where_a_secret_may_not_travel() {
    for verb in [VaultVerb::Read, VaultVerb::Restore] {
        assert_eq!(
            refusal(verb, VaultCaller::Operator, false),
            Some(DaemonFailure::VaultSecretInClear),
            "{verb:?}"
        );
        assert_eq!(refusal(verb, VaultCaller::Operator, true), None, "{verb:?}");
    }
}

#[test]
fn restore_to_another_path_writes_there() {
    let scene = Scene::new("correct-horse-vault-v3-restore-to");
    scene.write(ENV, EDITED);
    let target = "config/app.env.restored";
    let payload = json!({ "repo": "demo", "path": ENV, "target": target, "confirm": true });
    assert_shared(
        &scene.restore(&payload),
        include_str!("../../../ui-tests/fixtures/vault.restore.json"),
    );
    assert_eq!(bytes_of(&scene.file(target)), ENV_NEW);
    assert_eq!(
        bytes_of(&scene.file(ENV)),
        EDITED,
        "the entry's path is untouched"
    );

    let deep = "restored/deep/app.env";
    let old = json!({
        "repo": "demo", "path": ENV, "hash": ENV_OLD_HASH, "target": deep, "confirm": true,
    });
    assert_eq!(scene.restore(&old)["restored"], true);
    assert_eq!(bytes_of(&scene.file(deep)), ENV_OLD);

    for outside in [
        "../outside.env",
        "/abs.env",
        ".git/config",
        ".ralphy.vault",
        ".RALPHY.VAULT",
        ".ralphy.vault.",
        "./.Ralphy.Vault .",
        "config",
    ] {
        let payload = json!({ "repo": "demo", "path": ENV, "target": outside, "confirm": true });
        assert_failure(&scene.restore(&payload), "vault-bad-target");
    }
    let parent = scene.checkout.path().parent().expect("a parent");
    assert!(!parent.join("outside.env").exists());
    assert!(!scene.file(".git").exists());
}

/// The path of an entry can come from a vault that another host wrote.
#[test]
fn an_entry_never_goes_back_into_git() {
    let checkout = tempfile::tempdir().expect("a temp checkout");
    std::fs::create_dir_all(checkout.path().join(".git/hooks")).expect("a git folder");
    let said = crate::vault::restore::Confirmed {
        restore: true,
        overwrite: true,
    };
    for target in [".git/hooks/x", ".GIT/hooks/x", ".git./hooks/x", "a/../../x"] {
        let done = crate::vault::restore::restore(checkout.path(), target, (b"x", true), said);
        assert!(done.is_err(), "{target}");
    }
    let hooks = std::fs::read_dir(checkout.path().join(".git/hooks")).expect("the hooks");
    assert_eq!(hooks.count(), 0);
}

#[cfg(unix)]
#[test]
fn an_entry_never_goes_back_into_git_through_a_link() {
    let checkout = tempfile::tempdir().expect("a temp checkout");
    std::fs::create_dir_all(checkout.path().join(".git/hooks")).expect("a git folder");
    std::os::unix::fs::symlink(".git/hooks", checkout.path().join("tools")).expect("a link");
    let said = crate::vault::restore::Confirmed {
        restore: true,
        overwrite: true,
    };
    let done = crate::vault::restore::restore(checkout.path(), "tools/x", (b"x", true), said);
    assert!(done.is_err());
    assert!(!checkout.path().join(".git/hooks/x").exists());
}

#[cfg(unix)]
#[test]
fn ignore_adds_no_line_to_a_file_outside_the_checkout() {
    let scene = Scene::new("correct-horse-vault-v3-ignore-link");
    let outside = tempfile::tempdir().expect("another folder");
    let theirs = outside.path().join("profile");
    std::fs::write(&theirs, b"theirs\n").expect("a file");
    std::os::unix::fs::symlink(&theirs, scene.file(".gitignore")).expect("a link");
    let reply = scene.run(
        VaultVerb::Ignore,
        &json!({ "repo": "demo", "path": ".env" }),
    );
    assert_failure(&reply, "vault-bad-path");
    assert_eq!(bytes_of(&theirs), b"theirs\n");
}
