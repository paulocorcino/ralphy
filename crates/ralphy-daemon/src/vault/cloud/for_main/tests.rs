//! What a peer gives its main daemon: the vault list of its registry, and the record of the
//! result of a send, as a send of its own is recorded.

use std::path::{Path, PathBuf};

use serde_json::json;
use sha2::{Digest, Sha256};

use super::super::super::verbs::{run_with_cloud, VaultVerb};
use super::super::super::FILE_NAME;
use super::{record_result, vault_list, ListedState, Outcome, SendResult};
use crate::attention::{cloud, Kind};

const PASSWORD: &str = "for-main-test-password";
const REPO: &str = "owner/project";

/// A new vault in `folder`, with the key store of the daemon store `store`.
fn make_vault(store: &Path, folder: &Path) {
    std::fs::create_dir_all(folder).expect("a folder");
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = crate::vault::run(VaultVerb::Create, folder, store, &payload);
    assert_eq!(made["status"], "ok", "{made}");
}

/// A store whose registry holds `REPO` at `<store>/project`, with a vault there.
fn registered(store: &Path) -> PathBuf {
    let project = store.join("project");
    make_vault(store, &project);
    let mut repos = crate::registry::RegistryStore::default();
    repos.upsert(REPO, &project.to_string_lossy());
    crate::registry::save_to(&repos, &store.join("repos.toml")).expect("a registry");
    project
}

fn sha256_hex(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

fn vault_state(store: &Path, checkout: &Path) -> serde_json::Value {
    let reply = run_with_cloud(VaultVerb::State, checkout, store, &json!({}), None);
    assert_eq!(reply["status"], "ok", "{reply}");
    reply["cloud"].clone()
}

fn result(store: &Path, checkout: &Path, outcome: Outcome) -> SendResult {
    let id = vault_state(store, checkout)["vault_id"]
        .as_str()
        .expect("a vault id")
        .to_owned();
    SendResult {
        vault_id: id,
        hash: "b".repeat(64),
        outcome,
        version: Some("20261214T090000Z-peer-0000abcd.vault".to_owned()),
        at: "2026-12-14T09:00:00Z".to_owned(),
        error: None,
    }
}

#[test]
fn the_vault_list_names_each_vault_checkout_with_its_size_and_hash() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let worktree = project.join(".ralphy/worktrees/wt-a");
    make_vault(store.path(), &worktree);
    std::fs::write(
        worktree.join(".git"),
        "gitdir: ../../../.git/worktrees/wt-a\n",
    )
    .expect("a worktree pointer");

    let list = vault_list(&store.path().join("repos.toml"), store.path(), false, "vps")
        .expect("a vault list");
    assert_eq!(list.host, "vps");
    let rels: Vec<&str> = list.vaults.iter().map(|v| v.rel.as_str()).collect();
    assert_eq!(rels, ["", ".ralphy/worktrees/wt-a"]);
    for (listed, folder) in list.vaults.iter().zip([&project, &worktree]) {
        let bytes = std::fs::read(folder.join(FILE_NAME)).expect("the vault file");
        assert_eq!(listed.repo, REPO);
        assert_eq!(usize::try_from(listed.size).ok(), Some(bytes.len()));
        assert_eq!(listed.hash, sha256_hex(&bytes));
        assert_eq!(listed.state, ListedState::None);
    }
    assert_eq!(list.vaults[0].checkout, None);
    assert_eq!(list.vaults[1].checkout.as_deref(), Some("wt-a"));
}

#[test]
fn a_sent_result_shows_in_the_vault_state_of_the_peer() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    assert_eq!(vault_state(store.path(), &project)["available"], false);

    let sent = result(store.path(), &project, Outcome::Sent);
    let state = record_result(&project, store.path(), &sent).expect("a recorded result");
    assert_eq!(state, ListedState::Sent);

    let cloud = vault_state(store.path(), &project);
    assert_eq!(cloud["state"], "sent", "{cloud}");
    assert_eq!(cloud["sent_at"], "2026-12-14T09:00:00Z", "{cloud}");
    assert_eq!(cloud["available"], true, "{cloud}");
}

#[test]
fn a_quota_full_result_raises_the_quota_request_on_the_peer() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let full = result(store.path(), &project, Outcome::QuotaFull);
    let state = record_result(&project, store.path(), &full).expect("a recorded result");
    assert_eq!(state, ListedState::Failed);
    assert_eq!(vault_state(store.path(), &project)["state"], "failed");

    let registry = store.path().join("repos.toml");
    let mine: Vec<_> = crate::vault::send_problems(store.path(), &registry)
        .into_iter()
        .filter(|p| p.vault_id == full.vault_id)
        .collect();
    let located = cloud::located(&Vec::new(), mine);
    let request = cloud::request(located.first().expect("a request of the vault"));
    assert_eq!(request.kind, Kind::CloudQuotaFull);
    assert_eq!(located[0].problem.checkout, project);
}
