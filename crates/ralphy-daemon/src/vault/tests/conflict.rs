//! A merge conflict picks one whole vault (ADR-0092 D16), on a temp repo where a real merge
//! leaves the vault file unmerged, and a temp daemon store.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::owner_only::is_owner_only;
use crate::vault::body::{Body, Field, FieldKind, Secret, Value as FieldValue};
use crate::vault::capture;
use crate::vault::entries::{self, Snapshot, ENTRY_LIMIT, VAULT_LIMIT};
use crate::vault::format;
use crate::vault::keystore::{vault_id, KeyStore};
use crate::vault::{run, VaultVerb, FILE_NAME};

const T1: &str = "2026-12-10T12:00:00Z";
const T2: &str = "2026-12-10T13:00:00Z";
const ENV: &str = "config/app.env";
const BASE: &[u8] = b"TOKEN=base\n";
const OURS: &[u8] = b"TOKEN=ours\n";
const THEIRS: &[u8] = b"TOKEN=theirs\n";
const ON_DISK: &[u8] = b"TOKEN=on-disk\n";
/// The secret only the branch `theirs` adds.
const SECRET: &str = "deploy-key";

/// A temp repo whose vault keeps `ENV`. The branch `theirs` changes the vault, `main` changes
/// it too, and `main` is merging `theirs`: git reports the vault file as unmerged.
struct Merge {
    repo: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Merge {
    /// Both branches keep the vault of one identity; `theirs` also adds `SECRET`, whose
    /// hidden field holds `hidden`.
    fn new(password: &str, hidden: &str) -> Merge {
        let merge = Merge::base(password);
        merge.keep(ENV, THEIRS, T2);
        let secret = hidden_secret(hidden);
        let (_, ()) = capture::change(merge.path(), &merge.keys(), |body| {
            body.secrets.push(secret);
        })
        .expect("the vault is open");
        merge.conflict()
    }

    /// The branch `theirs` replaces the vault with a new one, made with `other_password`,
    /// so its identity is another one.
    fn with_another_identity(password: &str, other_password: &str) -> Merge {
        let merge = Merge::base(password);
        let created = format::create(other_password, &Body::default()).expect("a new vault");
        std::fs::write(merge.path().join(FILE_NAME), created.bytes).expect("the vault file");
        merge.conflict()
    }

    /// A repo on `main` with a vault that keeps `BASE`, checked out on `theirs`.
    fn base(password: &str) -> Merge {
        let merge = Merge {
            repo: tempfile::tempdir().expect("a temp repo"),
            store: tempfile::tempdir().expect("a temp store"),
        };
        merge.git(&["init", "-q", "-b", "main"]);
        merge.write(".gitattributes", b".ralphy.vault binary\n");
        merge.write(".gitignore", b"/config/\n");
        let create = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_eq!(merge.run(VaultVerb::Create, &create)["status"], "ok");
        merge.keep(ENV, BASE, T1);
        // A vault git still tracks, as before the vault left git (D2d): the exclude line
        // keeps `git add -A` from adding it.
        merge.git(&["add", "-f", "--", FILE_NAME]);
        merge.commit("base");
        merge.git(&["checkout", "-q", "-b", "theirs"]);
        merge
    }

    /// Commits `theirs`, changes the vault on `main`, and merges `theirs` into `main`.
    fn conflict(self) -> Merge {
        self.commit("theirs");
        self.git(&["checkout", "-q", "main"]);
        // The switch changed the vault file outside the daemon: keep the file of `main` (D2c).
        assert_eq!(self.pick("disk")["status"], "ok");
        self.keep(ENV, OURS, T2);
        self.commit("ours");
        let out = self.git_output(&["merge", "-q", "theirs"]);
        assert!(
            !out.status.success(),
            "the merge leaves a conflict: {out:?}"
        );
        assert_eq!(
            ralphy_git_read::unmerged(self.path()).expect("the status reads"),
            [FILE_NAME]
        );
        self
    }

    fn path(&self) -> &Path {
        self.repo.path()
    }

    fn keys(&self) -> KeyStore {
        KeyStore::in_store(self.store.path())
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.path(), self.store.path(), payload)
    }

    fn pick(&self, side: &str) -> Value {
        self.run(VaultVerb::Pick, &json!({ "repo": "demo", "side": side }))
    }

    fn state(&self) -> Value {
        self.run(VaultVerb::State, &json!({ "repo": "demo" }))["state"].clone()
    }

    /// Keeps `content` as the current version of `path`, at a fixed time.
    fn keep(&self, path: &str, content: &[u8], time: &str) {
        let file = Snapshot {
            content,
            executable: false,
            time,
        };
        let (_, kept) = capture::change(self.path(), &self.keys(), |body| {
            entries::add(body, path, file)
        })
        .expect("the vault is open");
        kept.expect("the version is kept");
    }

    fn body(&self) -> Body {
        let bytes = std::fs::read(self.path().join(FILE_NAME)).expect("the vault reads");
        let identity = self.keys().identity(self.path()).expect("the store reads");
        format::read_body(&bytes, &identity.expect("the vault is open")).expect("the body")
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path().join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the folder is made");
        }
        std::fs::write(path, bytes).expect("the file is written");
    }

    /// The file `<id>.<suffix>` of the key store.
    fn store_file(&self, suffix: &str) -> PathBuf {
        let canonical = std::fs::canonicalize(self.path()).expect("the repo resolves");
        let id = vault_id(&canonical);
        self.store
            .path()
            .join("vaults")
            .join(format!("{id}.{suffix}"))
    }

    /// The names of the identity files of the key store.
    fn identity_files(&self) -> Vec<String> {
        let listing = std::fs::read_dir(self.store.path().join("vaults")).expect("the store");
        let names = listing.map(|item| item.expect("an item").file_name());
        let names = names.map(|name| name.to_string_lossy().into_owned());
        let mut found: Vec<String> = names.filter(|n| n.ends_with(".identity")).collect();
        found.sort();
        found
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn git(&self, args: &[&str]) {
        let out = self.git_output(args);
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn git_output(&self, args: &[&str]) -> std::process::Output {
        let who = ["-c", "user.email=t@e", "-c", "user.name=T"];
        Command::new("git")
            .arg("-C")
            .arg(self.path())
            .args(who)
            .args(args)
            .output()
            .expect("git is on PATH in the test environment")
    }
}

fn hidden_secret(hidden: &str) -> Secret {
    Secret {
        name: SECRET.to_owned(),
        fields: vec![Field {
            name: "token".to_owned(),
            kind: FieldKind::Hidden,
            env: None,
            values: vec![FieldValue {
                value: hidden.to_owned(),
                time: T2.to_owned(),
            }],
        }],
        profiles: Vec::new(),
    }
}

/// The reply equals the shared reply file the UI tests read (`ui-tests/fixtures/`).
fn assert_shared(reply: &Value, fixture: &str) {
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(reply, &shared, "the reply differs from its shared fixture");
}

fn contents(body: &Body, path: &str) -> Vec<Vec<u8>> {
    let entry = body.entries.iter().find(|e| e.path == path);
    let versions = entry.expect("the vault keeps the file").versions.iter();
    versions.map(|v| v.content.clone()).collect()
}

#[test]
fn an_unmerged_vault_offers_two_sides() {
    let merge = Merge::new(
        "correct-horse-vault-v3-sides",
        "correct-horse-vault-v3-sides-hidden",
    );
    let reply = merge.run(VaultVerb::Sides, &json!({ "repo": "demo" }));
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.sides.json"),
    );
}

#[test]
fn picking_a_side_writes_it_and_recaptures_changed_files() {
    let merge = Merge::new(
        "correct-horse-vault-v3-pick",
        "correct-horse-vault-v3-pick-hidden",
    );
    merge.write(ENV, ON_DISK);
    let reply = merge.pick("theirs");
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.pick.json"),
    );
    let body = merge.body();
    assert_eq!(contents(&body, ENV), [BASE, THEIRS, ON_DISK]);
    assert!(
        body.secrets.iter().any(|s| s.name == SECRET),
        "theirs is the vault"
    );
}

#[test]
fn the_other_side_is_kept_owner_only() {
    let merge = Merge::new(
        "correct-horse-vault-v3-other-kept",
        "correct-horse-vault-v3-other-kept-hidden",
    );
    assert_eq!(merge.pick("theirs")["status"], "ok");
    let kept = merge.store_file("other.ralphy.vault");
    let ours = ralphy_git_read::index_stage(merge.path(), FILE_NAME, 2).expect("our side");
    assert_eq!(std::fs::read(&kept).expect("the other side is kept"), ours);
    assert!(is_owner_only(&kept).expect("the permissions read"));
}

#[test]
fn an_item_only_in_the_other_side_can_be_copied_in() {
    let hidden = "correct-horse-vault-v3-copy-hidden";
    let merge = Merge::new("correct-horse-vault-v3-copy", hidden);
    assert_eq!(merge.pick("ours")["status"], "ok");
    assert!(merge.body().secrets.is_empty(), "ours has no secret");
    let other = merge.run(VaultVerb::Other, &json!({ "repo": "demo" }));
    assert_shared(
        &other,
        include_str!("../../../ui-tests/fixtures/vault.other.json"),
    );
    let copy = json!({ "repo": "demo", "secret": SECRET });
    let copied = merge.run(VaultVerb::Copy, &copy);
    assert_shared(
        &copied,
        include_str!("../../../ui-tests/fixtures/vault.copy.json"),
    );
    assert!(
        !copied.to_string().contains(hidden),
        "no reply holds the value"
    );
    let body = merge.body();
    let secret = body.secrets.iter().find(|s| s.name == SECRET);
    assert_eq!(secret, Some(&hidden_secret(hidden)));
}

#[test]
fn a_picked_side_with_another_identity_closes_the_vault() {
    let ours = "correct-horse-vault-v3-closes-ours";
    let theirs = "correct-horse-vault-v3-closes-theirs";
    let merge = Merge::with_another_identity(ours, theirs);
    assert_eq!(merge.state(), "open");
    let picked = merge.pick("theirs");
    assert_eq!(picked["state"], "closed", "{picked}");
    assert_eq!(merge.state(), "closed");
    let open = |password: &str| {
        let payload = json!({ "repo": "demo", "password": password });
        merge.run(VaultVerb::Open, &payload)
    };
    let wrong = open(ours);
    assert_eq!(wrong["failure"]["code"], "vault-wrong-password", "{wrong}");
    assert_eq!(merge.state(), "closed");
    assert_eq!(open(theirs)["status"], "ok");
    assert_eq!(merge.state(), "open");
}

#[test]
fn the_old_identity_is_deleted_after_the_password_opens_the_side() {
    let ours = "correct-horse-vault-v3-old-identity-ours";
    let theirs = "correct-horse-vault-v3-old-identity-theirs";
    let merge = Merge::with_another_identity(ours, theirs);
    let name = |suffix: &str| {
        let file = merge.store_file(suffix);
        file.file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned()
    };
    assert_eq!(merge.pick("theirs")["status"], "ok");
    assert_eq!(merge.identity_files(), [name("old.identity")]);

    let payload = json!({ "repo": "demo", "password": theirs });
    assert_eq!(merge.run(VaultVerb::Open, &payload)["status"], "ok");
    assert_eq!(merge.identity_files(), [name("identity")]);
    let other = merge.run(VaultVerb::Other, &json!({ "repo": "demo" }));
    assert_eq!(
        other["opens"], true,
        "the new identity reads the other side: {other}"
    );
    assert_eq!(other["entries"][0]["path"], ENV, "{other}");
}

/// The identity file is not replaced and not renamed: the password of the side opens the vault.
#[test]
fn a_pick_with_an_identity_that_does_not_open_leaves_the_vault_closed() {
    let password = "correct-horse-vault-s2-pick-fails";
    let merge = Merge::new(password, "correct-horse-vault-s2-pick-fails-hidden");
    let identity = merge.store_file("identity");
    let damaged = b"RALPHY-SEALED 1\n";
    std::fs::write(&identity, damaged).expect("the identity is damaged");

    let picked = merge.pick("theirs");
    assert_eq!(picked["state"], "closed", "{picked}");
    assert_eq!(std::fs::read(&identity).expect("the file"), damaged);
    assert_eq!(merge.state(), "closed");
    let payload = json!({ "repo": "demo", "password": password });
    assert_eq!(merge.run(VaultVerb::Open, &payload)["status"], "ok");
    assert_eq!(merge.state(), "open");
}

/// The identity stays while git reports the conflict; then the new one reads the kept side too.
#[test]
fn a_vault_in_conflict_keeps_its_identity_until_the_conflict_ends() {
    let password = "correct-horse-vault-s3-conflict";
    let merge = Merge::new(password, "correct-horse-vault-s3-conflict-hidden");
    crate::sealed::ensure_store_key(merge.store.path()).expect("a store key");
    let check = json!({ "repo": "demo", "password": password });
    let version = || {
        let bytes = std::fs::read(merge.path().join(FILE_NAME)).expect("the vault reads");
        format::identity_was_replaced(&bytes).expect("a vault")
    };
    assert_eq!(merge.run(VaultVerb::Check, &check)["right"], true);
    assert!(!version(), "the vault is in conflict");

    assert_eq!(merge.pick("ours")["status"], "ok");
    merge.git(&["add", "-f", "--", FILE_NAME]);
    merge.commit("merged");
    assert_eq!(merge.run(VaultVerb::Check, &check)["right"], true);
    assert!(version(), "the conflict ended");
    let other = merge.run(VaultVerb::Other, &json!({ "repo": "demo" }));
    assert_eq!(other["opens"], true, "{other}");
    assert_eq!(other["secrets"][0]["name"], SECRET, "{other}");
}

#[test]
fn discard_removes_the_kept_side() {
    let merge = Merge::new(
        "correct-horse-vault-v3-discard",
        "correct-horse-vault-v3-discard-hidden",
    );
    assert_eq!(merge.pick("theirs")["status"], "ok");
    let kept = merge.store_file("other.ralphy.vault");
    assert!(kept.exists(), "the other side is kept");
    let reply = merge.run(VaultVerb::Discard, &json!({ "repo": "demo" }));
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.discard.json"),
    );
    assert!(!kept.exists(), "the other side is gone");
    let copy = json!({ "repo": "demo", "secret": SECRET });
    let refused = merge.run(VaultVerb::Copy, &copy);
    assert_eq!(
        refused["failure"]["code"], "vault-no-other-side",
        "{refused}"
    );
}

#[test]
fn a_second_pick_waits_until_the_other_side_is_discarded() {
    let merge = Merge::new(
        "correct-horse-vault-v3-second-pick",
        "correct-horse-vault-v3-second-pick-hidden",
    );
    assert_eq!(merge.pick("theirs")["status"], "ok");
    let before = std::fs::read(merge.path().join(FILE_NAME)).expect("the vault reads");
    let refused = merge.pick("ours");
    assert_eq!(
        refused["failure"]["code"], "vault-other-side-kept",
        "{refused}"
    );
    let after = std::fs::read(merge.path().join(FILE_NAME)).expect("the vault reads");
    assert_eq!(before, after, "the vault file is unchanged");
}

#[test]
fn the_kept_side_is_reported_while_the_picked_vault_is_closed() {
    let merge = Merge::with_another_identity(
        "correct-horse-vault-v3-closed-other-ours",
        "correct-horse-vault-v3-closed-other-theirs",
    );
    assert_eq!(merge.pick("theirs")["state"], "closed");
    let other = merge.run(VaultVerb::Other, &json!({ "repo": "demo" }));
    assert_shared(
        &other,
        include_str!("../../../ui-tests/fixtures/vault.other--closed.json"),
    );
}

#[test]
fn a_secret_copy_that_passes_the_vault_limit_is_refused() {
    let hidden = "correct-horse-vault-v3-full-hidden";
    let merge = Merge::new("correct-horse-vault-v3-full", hidden);
    assert_eq!(merge.pick("ours")["status"], "ok");
    let entry = usize::try_from(ENTRY_LIMIT).expect("2 MB fits a usize");
    let limit = usize::try_from(VAULT_LIMIT).expect("20 MB fits a usize");
    let room_left = hidden.len() - 1;
    let mut free = limit - OURS.len() - room_left;
    for n in 0.. {
        if free == 0 {
            break;
        }
        let size = free.min(entry);
        merge.keep(&format!("fill/{n}.bin"), &vec![b'x'; size], T2);
        free -= size;
    }
    let before = std::fs::read(merge.path().join(FILE_NAME)).expect("the vault reads");
    let copy = json!({ "repo": "demo", "secret": SECRET });
    let refused = merge.run(VaultVerb::Copy, &copy);
    assert_eq!(refused["failure"]["code"], "vault-is-full", "{refused}");
    let after = std::fs::read(merge.path().join(FILE_NAME)).expect("the vault reads");
    assert_eq!(before, after, "the vault file is unchanged");
}
