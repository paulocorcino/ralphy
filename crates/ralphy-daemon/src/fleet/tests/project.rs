use super::*;

#[test]
fn a_local_fleet_row_carries_the_project_identity() {
    let mut local = store(&[("path-abc", "/a"), ("owner/plain", "/b")]);
    local.repos.get_mut("path-abc").unwrap().project = Some("owner/repo".to_owned());
    let rows = aggregate(("01ABC", "anvil", "Windows", &local), &[]);
    let project = |slug: &str| {
        rows.iter()
            .find(|r| r.slug == slug)
            .unwrap()
            .project
            .clone()
    };
    assert_eq!(project("path-abc"), "owner/repo");
    assert_eq!(project("owner/plain"), "owner/plain");
}

#[test]
fn a_peer_row_without_a_project_reads_its_slug() {
    let body = br#"[{"slug":"owner/old","path":"/p","reachable":true},
        {"slug":"path-x","path":"/q","reachable":true,"project":"owner/new"}]"#;
    let theirs = store_from_repos_json(body).expect("rows parse");
    let d = peer("01XYZ", "wsl-box", "WSL");
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &store(&[])),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let project = |slug: &str| {
        rows.iter()
            .find(|r| r.slug == slug)
            .unwrap()
            .project
            .clone()
    };
    assert_eq!(project("owner/old"), "owner/old");
    assert_eq!(project("path-x"), "owner/new");
}

#[test]
fn a_fleet_row_is_named_by_its_project_identity() {
    let mut local = store(&[("path-abc", "/a")]);
    local.repos.get_mut("path-abc").unwrap().project = Some("o/r".to_owned());
    let body = br#"[{"slug":"path-def","path":"/q","reachable":true,"project":"o/p"}]"#;
    let theirs = store_from_repos_json(body).expect("rows parse");
    let d = peer("01XYZ", "wsl-box", "WSL");
    let rows = aggregate(
        ("01ABC", "anvil", "Windows", &local),
        &[(&d, &PeerStatus::Reachable, Some(&theirs))],
    );
    let name = |slug: &str| rows.iter().find(|r| r.slug == slug).unwrap().name.clone();
    assert_eq!(name("path-abc"), "o/r");
    assert_eq!(name("path-def"), "o/p");
}
