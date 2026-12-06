use super::*;

fn store_with_project(project: Option<&str>) -> RegistryStore {
    let mut store = RegistryStore::default();
    store.upsert("path-abc", "/repo");
    store.repos.get_mut("path-abc").unwrap().project = project.map(str::to_owned);
    store
}

#[test]
fn a_project_attribute_round_trips_through_toml() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("repos.toml");
    save_to(&store_with_project(Some("owner/repo")), &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("project = \"owner/repo\""), "written: {text}");
    let loaded = load_from(&file).unwrap();
    let entry = loaded.entry("path-abc").unwrap();
    assert_eq!(entry.project.as_deref(), Some("owner/repo"));
    assert_eq!(entry.project_identity("path-abc"), "owner/repo");
}

#[test]
fn an_entry_without_a_project_reads_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("repos.toml");
    save_to(&store_with_project(None), &file).unwrap();
    assert!(!std::fs::read_to_string(&file).unwrap().contains("project"));
    let loaded = load_from(&file).unwrap();
    assert_eq!(
        loaded
            .entry("path-abc")
            .unwrap()
            .project_identity("path-abc"),
        "path-abc"
    );
}

#[test]
fn upsert_keeps_the_project_attribute() {
    let mut store = store_with_project(Some("owner/repo"));
    store.upsert("path-abc", "/moved");
    let entry = store.entry("path-abc").unwrap();
    assert_eq!(entry.path, "/moved");
    assert_eq!(entry.project.as_deref(), Some("owner/repo"));
}

#[test]
fn project_name_reads_the_project_identity() {
    let store = store_with_project(Some("o/r"));
    let entry = store.entry("path-abc").unwrap();
    assert_eq!(entry.project_name("path-abc"), "o/r");
}
