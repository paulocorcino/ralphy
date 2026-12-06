use super::*;
use crate::peer::PeerDescriptor;

fn peer(daemon_id: &str, name: &str, environment: &str) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: daemon_id.into(),
        name: name.into(),
        avatar: "🐺".into(),
        address: "127.0.0.1".into(),
        port: 7257,
        environment: environment.into(),
        os: String::new(),
        token: "tok".into(),
        protocol_version: crate::peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    }
}

fn store(pairs: &[(&str, &str)]) -> RegistryStore {
    let mut s = RegistryStore::default();
    for (slug, path) in pairs {
        s.upsert(slug, path);
    }
    s
}

/// A peer's repos as that peer would serve them: reachable, clean, remoteless,
/// on no named branch unless a test says otherwise.
fn peer_store(pairs: &[(&str, &str)]) -> PeerRepoStore {
    pairs
        .iter()
        .map(|(slug, path)| {
            (
                (*slug).to_owned(),
                PeerRepoRow {
                    path: (*path).to_owned(),
                    reachable: true,
                    branch: None,
                    dirty: false,
                    remote: None,
                    former_slugs: Vec::new(),
                    root: None,
                    project: None,
                },
            )
        })
        .collect()
}

/// A peer repo's `remote`/`dirty` reach the federated row, and a local row
/// carries neither.
///
/// Found live: a WSL peer's repo with a github.com origin rendered as "local
/// only" and got no GitHub links, because the fold dropped the peer's `remote`
/// and the workbench hard-coded the peer rows as local. The local rows stay
/// `None` on purpose — `/api/repos` derives those two facts with a `git` spawn
/// each, and this fold must not pay that again.
#[test]
fn a_peer_rows_remote_and_dirty_ride_through_and_a_local_row_has_neither() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let mut theirs = peer_store(&[("owner/forge", "/home/forge")]);
    let row = theirs.get_mut("owner/forge").expect("the seeded row");
    row.remote = Some("https://github.com/owner/forge.git".to_owned());
    row.dirty = true;
    row.root = Some("/mnt/c/forge".to_owned());
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );

    let forge = rows
        .iter()
        .find(|r| r.key == "01XYZ/owner/forge")
        .expect("the peer row folds");
    assert_eq!(
        forge.remote.as_deref(),
        Some("https://github.com/owner/forge.git"),
        "the peer's origin is carried through: {forge:?}"
    );
    assert_eq!(forge.dirty, Some(true), "{forge:?}");
    assert_eq!(forge.root.as_deref(), Some("/mnt/c/forge"), "{forge:?}");

    let mine = rows
        .iter()
        .find(|r| r.key == "01ABC/owner/local")
        .expect("the local row folds");
    assert_eq!(
        mine.remote, None,
        "a local row is not re-derived here: {mine:?}"
    );
    assert_eq!(mine.dirty, None, "{mine:?}");
    assert_eq!(mine.root, None, "{mine:?}");
}

#[test]
fn every_row_carries_its_owners_os() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let theirs = peer_store(&[("owner/forge", "/home/forge")]);
    let mut d = peer("01XYZ", "svrapp", "Ubuntu 24.04");
    d.os = "linux".into();
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let os = |key: &str| {
        rows.iter()
            .find(|r| r.key == key)
            .map(|r| r.os.clone())
            .expect("the row folds")
    };
    assert_eq!(os("01XYZ/owner/forge"), "linux", "the peer's own OS");
    assert_eq!(
        os("01ABC/owner/local"),
        std::env::consts::OS,
        "this daemon's OS"
    );
}

#[test]
fn same_slug_from_two_daemons_yields_two_entries() {
    let local = store(&[("owner/repo", "C:/Dev/repo")]);
    let theirs = peer_store(&[("owner/repo", "/home/p/repo")]);
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );

    assert_eq!(rows.len(), 2, "the same slug on two daemons is two rows");
    let by_key = |k: &str| {
        rows.iter()
            .find(|r| r.key == k)
            .unwrap_or_else(|| panic!("missing key {k}; got {rows:?}"))
    };
    assert_eq!(by_key("01ABC/owner/repo").path, "C:/Dev/repo");
    assert_eq!(by_key("01XYZ/owner/repo").path, "/home/p/repo");
    assert!(by_key("01ABC/owner/repo").local);
    assert!(!by_key("01XYZ/owner/repo").local);
}

#[test]
fn unreachable_peer_still_contributes_its_repos() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let theirs = peer_store(&[("owner/a", "/home/a"), ("owner/b", "/home/b")]);
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");

    let up = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let down = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(
            &d,
            &PeerStatus::Unreachable {
                why: "connection refused".into(),
            },
            Some(&theirs),
        )],
    );

    assert_eq!(
        up.len(),
        down.len(),
        "an unreachable peer is MARKED, never dropped"
    );
    let peer_rows: Vec<&FederatedRepo> = down.iter().filter(|r| !r.local).collect();
    assert_eq!(peer_rows.len(), 2);
    for row in peer_rows {
        assert_eq!(row.peer_state, "unreachable");
        assert!(
            !row.reachable,
            "an unreachable peer's repos are not actionable"
        );
    }
    assert_eq!(
        down.iter().filter(|r| r.local).count(),
        1,
        "the local rows are untouched"
    );
}

#[test]
fn a_peer_with_no_store_contributes_no_rows() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Unreachable { why: "down".into() }, None)],
    );
    assert_eq!(rows.len(), 1, "only the local row: {rows:?}");
}

#[test]
fn ordering_is_deterministic() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let a_store = peer_store(&[("owner/a", "/a")]);
    let b_store = peer_store(&[("owner/b", "/b")]);
    let a = peer("01AAA", "alpha", "WSL: Ubuntu-22.04");
    let b = peer("01BBB", "beta", "WSL: Debian");

    let forward = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[
            (&a, &PeerStatus::Reachable, Some(&a_store)),
            (&b, &PeerStatus::Reachable, Some(&b_store)),
        ],
    );
    let reversed = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[
            (&b, &PeerStatus::Reachable, Some(&b_store)),
            (&a, &PeerStatus::Reachable, Some(&a_store)),
        ],
    );

    let keys =
        |rows: &[FederatedRepo]| -> Vec<String> { rows.iter().map(|r| r.key.clone()).collect() };
    assert_eq!(
        keys(&forward),
        keys(&reversed),
        "the order peers arrive in must not change the view"
    );
}

#[test]
fn store_from_repos_json_keeps_the_peers_own_verdict_and_ignores_extra_fields() {
    let body = br#"[
      {"slug":"owner/a","path":"/home/a","reachable":true,"branch":"main","dirty":false,
        "remote":"https://github.com/owner/a.git","root":"/home/a","extra":1},
      {"slug":"owner/b","path":"/home/b","reachable":false,"branch":null,
        "dirty":true,"remote":null},
      {"slug":"owner/old","path":"/home/old","reachable":true}
    ]"#;
    let store = store_from_repos_json(body).expect("a well-formed /api/repos body folds");
    assert_eq!(store.len(), 3);
    let a = store.get("owner/a").expect("owner/a folds");
    assert_eq!(a.path, "/home/a");
    assert!(a.reachable);
    assert_eq!(a.branch.as_deref(), Some("main"));
    assert!(!a.dirty);
    assert_eq!(a.remote.as_deref(), Some("https://github.com/owner/a.git"));
    assert_eq!(a.root.as_deref(), Some("/home/a"));
    // The row this fold used to lose: a peer repo whose directory is gone.
    let b = store.get("owner/b").expect("owner/b folds");
    assert!(!b.reachable, "the peer said its own path is not there");
    assert_eq!(b.branch, None);
    assert!(b.dirty);
    assert_eq!(b.remote, None);
    // An older peer that serves neither working-tree field still folds.
    let old = store.get("owner/old").expect("owner/old folds");
    assert!(!old.dirty);
    assert_eq!(old.remote, None);
    assert_eq!(old.root, None);
}

/// A peer that re-keyed a project serves the old key in `former_slugs`; the
/// host maps it in the form a desk record names a peer's repo. A row from an
/// older peer carries no field and maps nothing (ADR-0036 amendment 2026-10-15).
#[test]
fn a_peers_former_slugs_map_to_the_federated_keys() {
    let body = br#"[
      {"slug":"owner/repo","path":"/home/repo","reachable":true,
        "former_slugs":["path-abc","path-def"]},
      {"slug":"owner/old","path":"/home/old","reachable":true}
    ]"#;
    let store = store_from_repos_json(body).expect("the body folds");
    let map = peer_former_slug_map("peer1", &store);
    assert_eq!(
        map,
        BTreeMap::from([
            ("peer1/path-abc".to_owned(), "peer1/owner/repo".to_owned()),
            ("peer1/path-def".to_owned(), "peer1/owner/repo".to_owned()),
        ])
    );
}

/// A peer repo whose path is gone is listed as gone, on a live peer.
///
/// Found in the #353 capstone: the fold kept only `slug -> path`, so the row's
/// `reachable` was re-derived from whether the *peer daemon* answered — and a
/// registered repo whose directory had been deleted inside the distro was shown
/// as healthy. This daemon must not stat a peer path to check (ADR-0052 §1), so
/// carrying the owner's verdict through is the only way to be right.
#[test]
fn a_live_peers_missing_repo_is_not_reachable() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let mut theirs = peer_store(&[("owner/here", "/home/here"), ("owner/gone", "/home/gone")]);
    theirs
        .get_mut("owner/gone")
        .expect("fixture has owner/gone")
        .reachable = false;
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");

    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let by_key = |k: &str| {
        rows.iter()
            .find(|r| r.key == k)
            .unwrap_or_else(|| panic!("missing key {k}; got {rows:?}"))
    };
    assert!(by_key("01XYZ/owner/here").reachable);
    assert!(
        !by_key("01XYZ/owner/gone").reachable,
        "a live peer's missing repo must not read as healthy"
    );
    assert_eq!(
        by_key("01XYZ/owner/gone").peer_state,
        "reachable",
        "the PEER is up; only its repo is gone — the two verdicts are distinct"
    );
}

/// A peer row carries the branch its owner reported.
#[test]
fn a_peer_row_carries_the_owners_branch() {
    let local = store(&[("owner/local", "C:/Dev/local")]);
    let mut theirs = peer_store(&[("owner/a", "/home/a")]);
    theirs
        .get_mut("owner/a")
        .expect("fixture has owner/a")
        .branch = Some("ralphy/init".to_owned());
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");

    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let row = rows
        .iter()
        .find(|r| r.key == "01XYZ/owner/a")
        .expect("the peer row is present");
    assert_eq!(row.branch.as_deref(), Some("ralphy/init"));
}

#[test]
fn store_from_repos_json_rejects_a_non_list_body() {
    assert!(store_from_repos_json(b"not json").is_none());
    assert!(store_from_repos_json(br#"{"error":"nope"}"#).is_none());
}

/// Every row carries the name the operator uses, built from the path here, so
/// an older peer that serves no name still has one.
#[test]
fn every_row_names_a_remoteless_repo_by_its_folder() {
    let local = store(&[("path-aaa", "C:/Dev/widget"), ("owner/repo", "C:/Dev/repo")]);
    let theirs = peer_store(&[("path-bbb", "/home/p/gadget")]);
    let d = peer("01XYZ", "wsl-box", "WSL: Ubuntu-22.04");
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let name = |k: &str| {
        rows.iter()
            .find(|r| r.key == k)
            .unwrap_or_else(|| panic!("missing key {k}; got {rows:?}"))
            .name
            .clone()
    };
    assert_eq!(name("01ABC/path-aaa"), "widget");
    assert_eq!(name("01ABC/owner/repo"), "owner/repo");
    assert_eq!(name("01XYZ/path-bbb"), "gadget");
}

mod project;
