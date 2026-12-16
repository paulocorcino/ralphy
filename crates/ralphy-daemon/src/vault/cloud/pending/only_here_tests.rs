//! A vault with no cloud copy raises a request, until a good send or the operator's dismissal.

use std::path::{Path, PathBuf};

use ralphy_cloud_storage::{CloudStorage, InMemory};
use serde_json::json;

use super::super::super::set_vault_space;
use super::super::super::verbs::{run_with_cloud, VaultVerb};
use super::super::send;
use super::tests::{cloud_state, registered, vault_id};
use super::{only_here, Problem};
use crate::attention::dismissals::Dismissals;
use crate::attention::{cloud, AttentionRequest, Kind, RunsRead};

const REPO: &str = "owner/project";

fn requests(store: &Path) -> Vec<AttentionRequest> {
    let registry = store.join("repos.toml");
    let found = only_here(store, &registry, jiff::Timestamp::now());
    let root = std::fs::canonicalize(store.join("project")).expect("the project folder");
    cloud::located(&vec![(REPO.to_owned(), root)], found)
        .iter()
        .map(cloud::request)
        .collect()
}

fn only_here_request(store: &Path, id: &str) -> Option<AttentionRequest> {
    let wanted = format!("vault-only-here:{id}");
    requests(store).into_iter().find(|r| r.id == wanted)
}

fn sent_vault(store: &Path, project: &Path) -> String {
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    let at = jiff::Timestamp::now();
    send(&storage, project, store, "host", at).expect("a send");
    vault_id(store, project)
}

#[test]
fn a_vault_with_the_cloud_space_off_raises_the_only_here_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    set_vault_space(store.path(), false).expect("the switch is off");
    let id = sent_vault(store.path(), &project);

    let request = only_here_request(store.path(), &id).expect("an only-here request");
    assert_eq!(request.kind, Kind::VaultOnlyHere);
    assert_eq!(request.repo.as_deref(), Some(REPO));
    assert_eq!(request.detail, None);
    assert!(request.dismissable);
    let volatile = ["/requests/0/id", "/requests/0/since"];
    let reply = json!({ "requests": [request] });
    crate::tests::golden::check("api-attention--vault-only-here", reply, &volatile);
}

#[test]
fn a_vault_excluded_from_the_cloud_space_raises_the_only_here_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let id = sent_vault(store.path(), &project);
    assert!(only_here_request(store.path(), &id).is_none());
    let made = run_with_cloud(
        VaultVerb::CloudExclude,
        &project,
        store.path(),
        &json!({ "excluded": true }),
        None,
    );
    assert_eq!(made["status"], "ok", "{made}");
    assert_eq!(cloud_state(store.path(), &project)["excluded"], true);

    assert!(only_here_request(store.path(), &id).is_some());
}

#[test]
fn a_successful_send_ends_the_only_here_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let id = vault_id(store.path(), &project);
    assert!(
        only_here_request(store.path(), &id).is_some(),
        "before a send"
    );

    sent_vault(store.path(), &project);
    assert!(
        only_here_request(store.path(), &id).is_none(),
        "after a send"
    );
}

fn listed(store: &Path, dismissed: &Dismissals) -> Vec<AttentionRequest> {
    let registry = store.join("repos.toml");
    let found = only_here(store, &registry, jiff::Timestamp::now());
    let root: PathBuf = std::fs::canonicalize(store.join("project")).expect("a folder");
    let runs = RunsRead {
        cloud: cloud::located(&vec![(REPO.to_owned(), root)], found),
        ..RunsRead::default()
    };
    crate::attention::list(&[], &runs, &|id| dismissed.contains(id))
}

fn none() -> Vec<AttentionRequest> {
    Vec::new()
}

#[test]
fn a_dismissed_only_here_request_stays_dismissed_after_a_restart() {
    let store = tempfile::tempdir().expect("a temp store");
    registered(store.path());
    let registry = store.path().join("repos.toml");
    let mut dismissed = Dismissals::in_store_of(&registry);
    let open = listed(store.path(), &dismissed);
    assert_eq!(open.len(), 1, "{open:?}");
    dismissed.dismiss(&open[0].id).expect("a dismissal");
    assert_eq!(listed(store.path(), &dismissed), none());

    let restarted = Dismissals::in_store_of(&registry);
    assert_eq!(listed(store.path(), &restarted), none());
}

#[test]
fn a_vault_with_a_cloud_copy_raises_no_only_here_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let id = sent_vault(store.path(), &project);

    assert!(only_here_request(store.path(), &id).is_none());
    let found = only_here(
        store.path(),
        &store.path().join("repos.toml"),
        jiff::Timestamp::now(),
    );
    assert!(found.iter().all(|p| p.problem == Problem::OnlyHere));
    assert!(found.is_empty(), "{found:?}");
}
