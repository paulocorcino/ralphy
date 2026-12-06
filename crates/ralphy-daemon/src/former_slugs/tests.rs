use super::*;
use crate::desk::{DeskNote, DeskRecord};

fn window(id: &str, repo: &str) -> DeskRecord {
    DeskRecord {
        id: id.into(),
        repo: repo.into(),
        ..DeskRecord::default()
    }
}

/// A desk saved before the repo id was fixed opens with every window, note
/// and checkout in its project, and `repos.toml` loses its former keys.
#[test]
fn a_desk_saved_before_the_fixed_repo_id_opens_in_its_project() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let registry_path = dir.path().join("repos.toml");
    let desk_path = dir.path().join("desk.toml");
    std::fs::write(
        &registry_path,
        "[repos.\"o/r\"]\npath = \"/repo\"\nformer_slugs = [\"path-abc\"]\n",
    )
    .expect("write repos.toml");
    let mut old = DeskStore {
        windows: vec![window("w1", "path-abc"), window("w2", "o/other")],
        notes: vec![DeskNote {
            id: "n1".into(),
            repo: "path-abc".into(),
            ..DeskNote::default()
        }],
        ..DeskStore::default()
    };
    old.checkouts.insert("path-abc".into(), "tree".into());
    desk::save_to(&old, &desk_path).expect("save the old desk");

    assert!(convert_at_start(&registry_path, &desk_path).expect("convert"));

    let desk = desk::load_from(&desk_path).expect("load the desk");
    let repos: Vec<_> = desk.windows.iter().map(|w| w.repo.as_str()).collect();
    assert_eq!(repos, ["o/r", "o/other"]);
    assert_eq!(desk.notes[0].repo, "o/r");
    assert_eq!(
        desk.checkouts,
        BTreeMap::from([("o/r".to_owned(), "tree".to_owned())])
    );
    let text = std::fs::read_to_string(&registry_path).expect("read repos.toml");
    assert!(!text.contains("former_slugs"), "{text}");
    assert!(
        !convert_at_start(&registry_path, &desk_path).expect("second start"),
        "the conversion runs once"
    );
}

#[test]
fn a_checkout_under_the_current_key_wins_over_a_former_one() {
    let mut store = DeskStore::default();
    store.checkouts.insert("path-abc".into(), "stale".into());
    store.checkouts.insert("o/r".into(), "live".into());
    let aliases = BTreeMap::from([("path-abc".to_owned(), "o/r".to_owned())]);
    let out = desk_through(store, &aliases);
    assert_eq!(
        out.checkouts,
        BTreeMap::from([("o/r".to_owned(), "live".to_owned())])
    );
}
