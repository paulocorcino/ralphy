use super::*;

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git (CI and the build machine have git)");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A temp repo whose toplevel is what `resolve_toplevel` would hand the
/// registrar — canonical, so the hash key is stable across the test.
fn repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init"]);
    let top = git::resolve_toplevel(dir.path()).unwrap();
    (dir, top)
}

fn add_origin(dir: &Path, url: &str) {
    git(dir, &["remote", "add", "origin", url]);
}

fn registry_in(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path().join("repos.toml")
}

#[test]
fn register_repo_at_writes_entry() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (_repo, top) = repo();

    let reg = register_repo_at(&registry_path, &top).unwrap();
    assert!(
        reg.slug.starts_with("path-"),
        "remoteless → hash key: {}",
        reg.slug
    );
    assert_eq!(reg.project, reg.slug);
    assert!(reg.migrated_from.is_empty() && reg.declined.is_none());

    let store = registry::load_from(&registry_path).unwrap();
    assert_eq!(store.repos.len(), 1, "exactly one entry written");
    let entry = store.repos.values().next().unwrap();
    assert_eq!(entry.path, top.to_string_lossy());
    assert_eq!(
        entry.project, None,
        "an identity equal to the key is not written"
    );
}

#[test]
fn a_remote_gained_keeps_the_key_and_sets_the_project() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (dir, top) = repo();
    let hash = register_or_migrate(&registry_path, &top).unwrap().slug;

    add_origin(dir.path(), "https://github.com/o/r.git");
    let reg = register_or_migrate(&registry_path, &top).unwrap();

    assert_eq!(reg.slug, hash);
    assert_eq!(reg.project, "o/r");
    assert_eq!(reg.migrated_from, vec![hash.clone()]);
    assert_eq!(reg.declined, None);
    let store = registry::load_from(&registry_path).unwrap();
    assert_eq!(store.repos.len(), 1);
    let entry = store.entry(&hash).expect("the hash key stays");
    assert_eq!(entry.project.as_deref(), Some("o/r"));
    assert_eq!(entry.path, top.to_string_lossy());
    let text = std::fs::read_to_string(&registry_path).unwrap();
    assert!(!text.contains("former_slugs"), "{text}");
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the ledger and events roots are read from the environment; ENV_LOCK serializes"
)]
fn a_remote_gained_moves_the_ledger_to_the_new_project() {
    let _g = crate::events::config::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let reg_dir = tempfile::tempdir().unwrap();
    let usage = reg_dir.path().join("usage");
    std::fs::create_dir_all(&usage).unwrap();
    std::env::set_var("RALPHY_USAGE_DIR", &usage);
    std::env::set_var("RALPHY_EVENTS_DIR", reg_dir.path().join("events"));
    let registry_path = registry_in(&reg_dir);
    let (dir, top) = repo();
    let hash = register_or_migrate(&registry_path, &top).unwrap().slug;
    let line = format!("{{\"project\":\"{hash}\"}}\n");
    std::fs::write(usage.join(format!("{hash}.jsonl")), line).unwrap();

    add_origin(dir.path(), "https://github.com/o/r.git");
    migrate_side_stores(&register_or_migrate(&registry_path, &top).unwrap());
    std::env::remove_var("RALPHY_USAGE_DIR");
    std::env::remove_var("RALPHY_EVENTS_DIR");

    assert!(
        !usage.join(format!("{hash}.jsonl")).exists(),
        "the old ledger is gone"
    );
    let moved = std::fs::read_to_string(usage.join("o-r.jsonl")).expect("the ledger moved");
    assert!(moved.contains(r#""project":"o/r""#), "{moved}");
}

#[test]
fn registering_twice_changes_nothing() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (dir, top) = repo();
    register_or_migrate(&registry_path, &top).unwrap();
    add_origin(dir.path(), "https://github.com/o/r.git");
    let first = register_or_migrate(&registry_path, &top).unwrap();
    let before = std::fs::read_to_string(&registry_path).unwrap();

    let second = register_or_migrate(&registry_path, &top).unwrap();

    assert_eq!(
        (&second.slug, &second.project),
        (&first.slug, &first.project)
    );
    assert_eq!(
        second.migrated_from,
        Vec::<String>::new(),
        "nothing left to move"
    );
    assert_eq!(std::fs::read_to_string(&registry_path).unwrap(), before);
}

#[test]
fn register_or_migrate_merges_a_preexisting_duplicate_pair() {
    // The pre-migration registrar left BOTH keys for one path; the next
    // registration keeps the forge key and drops the hash one.
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (dir, top) = repo();
    let hash = register_or_migrate(&registry_path, &top).unwrap().slug;
    let mut store = registry::load_from(&registry_path).unwrap();
    store.upsert("o/r", &top.to_string_lossy());
    registry::save_to(&store, &registry_path).unwrap();
    add_origin(dir.path(), "https://github.com/o/r.git");

    let reg = register_or_migrate(&registry_path, &top).unwrap();
    assert_eq!((reg.slug.as_str(), reg.project.as_str()), ("o/r", "o/r"));
    assert_eq!(reg.migrated_from, vec![hash]);
    let store = registry::load_from(&registry_path).unwrap();
    assert_eq!(store.repos.len(), 1);
    let text = std::fs::read_to_string(&registry_path).unwrap();
    assert!(!text.contains("former_slugs"), "{text}");
}

#[test]
fn a_lost_remote_keeps_the_forge_project() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (dir, top) = repo();
    let hash = register_or_migrate(&registry_path, &top).unwrap().slug;
    add_origin(dir.path(), "https://github.com/o/r.git");
    register_or_migrate(&registry_path, &top).unwrap();

    git(dir.path(), &["remote", "remove", "origin"]);
    let reg = register_or_migrate(&registry_path, &top).unwrap();

    assert_eq!(reg.slug, hash);
    assert_eq!(reg.project, "o/r", "the forge identity stays");
    assert_eq!(reg.migrated_from, Vec::<String>::new());
    assert_eq!(reg.declined.as_deref(), Some(hash.as_str()));
    let store = registry::load_from(&registry_path).unwrap();
    assert_eq!(store.repos.len(), 1);
    assert_eq!(store.entry(&hash).unwrap().project.as_deref(), Some("o/r"));
}

#[test]
fn a_renamed_remote_keeps_the_key_and_changes_the_project() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (dir, top) = repo();
    add_origin(dir.path(), "https://github.com/o/r.git");
    register_or_migrate(&registry_path, &top).unwrap();
    git(
        dir.path(),
        &["remote", "set-url", "origin", "https://github.com/o/s.git"],
    );

    let reg = register_or_migrate(&registry_path, &top).unwrap();

    assert_eq!((reg.slug.as_str(), reg.project.as_str()), ("o/r", "o/s"));
    assert_eq!(reg.migrated_from, vec!["o/r".to_owned()]);
    let store = registry::load_from(&registry_path).unwrap();
    assert_eq!(store.repos.len(), 1);
    let entry = store.entry("o/r").expect("the forge key stays");
    assert_eq!(entry.project.as_deref(), Some("o/s"));
    let text = std::fs::read_to_string(&registry_path).unwrap();
    assert!(!text.contains("former_slugs"), "{text}");
}

/// The first clone's entry has a hash key and the project `o/r`; a second
/// clone of `o/r` is refused, and the registry file is unchanged.
#[test]
fn a_second_clone_is_refused_by_project_identity() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (first_dir, first) = repo();
    let (second_dir, second) = repo();
    let key = register_or_migrate(&registry_path, &first).unwrap().slug;
    for dir in [first_dir.path(), second_dir.path()] {
        add_origin(dir, "https://github.com/o/r.git");
    }
    register_or_migrate(&registry_path, &first).unwrap();
    let before = std::fs::read_to_string(&registry_path).unwrap();

    let err = register_or_migrate(&registry_path, &second).expect_err("refused");

    let expected = second_clone_refusal(&first, &key);
    assert_eq!(err.to_string(), expected);
    assert_eq!(std::fs::read_to_string(&registry_path).unwrap(), before);
}

/// Two clones of one `owner/repo`: the first stays registered, the second
/// is refused, and the registry file is unchanged.
#[test]
fn register_or_migrate_refuses_a_second_clone() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = reg_dir.path().join("repos.toml");
    let (first_dir, first) = repo();
    let (second_dir, second) = repo();
    for dir in [first_dir.path(), second_dir.path()] {
        git(
            dir,
            &["remote", "add", "origin", "https://github.com/o/r.git"],
        );
    }
    register_or_migrate(&registry_path, &first).unwrap();
    let before = std::fs::read_to_string(&registry_path).unwrap();

    let err = register_or_migrate(&registry_path, &second).expect_err("refused");

    assert_eq!(err.to_string(), second_clone_refusal(&first, "o/r"));
    assert_eq!(std::fs::read_to_string(&registry_path).unwrap(), before);
}

/// The moved-repo case: the registered path is gone, so the same slug at a
/// new path updates the entry.
#[test]
fn register_or_migrate_updates_a_slug_whose_path_is_gone() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = reg_dir.path().join("repos.toml");
    let (dir, top) = repo();
    git(
        dir.path(),
        &["remote", "add", "origin", "https://github.com/o/r.git"],
    );
    let mut store = registry::load_from(&registry_path).unwrap();
    let gone = reg_dir.path().join("moved-away");
    store.upsert("o/r", &gone.to_string_lossy());
    registry::save_to(&store, &registry_path).unwrap();

    let reg = register_or_migrate(&registry_path, &top).unwrap();

    assert_eq!(reg.slug, "o/r");
    let store = registry::load_from(&registry_path).unwrap();
    assert_eq!(store.entry("o/r").unwrap().path, top.to_string_lossy());
}

/// After a rename the entry keeps the key `o/r` with the project `o/s`. A new
/// clone of `o/r` is refused, and nothing of `o/s` moves.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the ledger and events roots are read from the environment; ENV_LOCK serializes"
)]
fn a_new_clone_never_takes_the_key_of_a_renamed_project() {
    let _g = crate::events::config::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let reg_dir = tempfile::tempdir().unwrap();
    let usage = reg_dir.path().join("usage");
    std::fs::create_dir_all(&usage).unwrap();
    std::env::set_var("RALPHY_USAGE_DIR", &usage);
    std::env::set_var("RALPHY_EVENTS_DIR", reg_dir.path().join("events"));
    let registry_path = registry_in(&reg_dir);
    let (renamed_dir, renamed) = repo();
    let (clone_dir, clone) = repo();
    add_origin(renamed_dir.path(), "https://github.com/o/r.git");
    register_or_migrate(&registry_path, &renamed).unwrap();
    let rename = ["remote", "set-url", "origin", "https://github.com/o/s.git"];
    git(renamed_dir.path(), &rename);
    register_or_migrate(&registry_path, &renamed).unwrap();
    std::fs::write(usage.join("o-s.jsonl"), "{\"project\":\"o/s\"}\n").unwrap();
    let mut events = EventsStore::load().unwrap();
    events.set_url("o/s", "https://example.test/hook").unwrap();
    events.save().unwrap();
    let before = std::fs::read_to_string(&registry_path).unwrap();
    add_origin(clone_dir.path(), "https://github.com/o/r.git");

    let result = register_or_migrate(&registry_path, &clone);
    if let Ok(reg) = &result {
        migrate_side_stores(reg);
    }
    let events = EventsStore::load().unwrap();
    std::env::remove_var("RALPHY_USAGE_DIR");
    std::env::remove_var("RALPHY_EVENTS_DIR");

    let expected = format!(
        "o/r is the key of the project o/s at {}; clone from the project's current URL, \
         or remove that entry first with `ralphy daemon remove o/r`",
        renamed.to_string_lossy()
    );
    assert_eq!(result.expect_err("refused").to_string(), expected);
    assert_eq!(std::fs::read_to_string(&registry_path).unwrap(), before);
    assert!(usage.join("o-s.jsonl").exists(), "the ledger of o/s stays");
    assert!(
        events.entry("o/s").is_some(),
        "the events sink of o/s stays"
    );
}

/// Two remoteless clones that both gain `o/r`: the first takes the project,
/// and the second is refused after its project is chosen.
#[test]
fn a_second_registered_clone_cannot_take_the_same_project() {
    let reg_dir = tempfile::tempdir().unwrap();
    let registry_path = registry_in(&reg_dir);
    let (first_dir, first) = repo();
    let (second_dir, second) = repo();
    let key = register_or_migrate(&registry_path, &first).unwrap().slug;
    register_or_migrate(&registry_path, &second).unwrap();
    for dir in [first_dir.path(), second_dir.path()] {
        add_origin(dir, "https://github.com/o/r.git");
    }
    assert_eq!(
        register_or_migrate(&registry_path, &first).unwrap().project,
        "o/r"
    );
    let before = std::fs::read_to_string(&registry_path).unwrap();

    let err = register_or_migrate(&registry_path, &second).expect_err("refused");

    assert_eq!(err.to_string(), second_clone_refusal(&first, &key));
    assert_eq!(std::fs::read_to_string(&registry_path).unwrap(), before);
}

/// The refusal of a second clone of `o/r` whose first clone is at `first`
/// with the entry `key`.
fn second_clone_refusal(first: &Path, key: &str) -> String {
    format!(
        "o/r is already added from {}; use that clone, or remove it first with \
         `ralphy daemon remove {key}`",
        first.to_string_lossy()
    )
}

#[test]
fn adding_a_project_on_a_slow_disk_says_so() {
    let reg = Registration {
        slug: "owner/fincal".to_owned(),
        project: "owner/fincal".to_owned(),
        ..Registration::default()
    };
    let repo = Path::new("/mnt/c/Dev/FinCal");
    let slow = report_lines(&reg, repo, FsClass::SendsNone);
    assert_eq!(slow.len(), 2, "{slow:?}");
    assert!(
        slow.last()
            .is_some_and(|l| l.starts_with("owner/fincal is on a disk")),
        "{slow:?}"
    );
    let fast = report_lines(&reg, repo, FsClass::SendsEvents);
    assert_eq!(fast.len(), 1, "{fast:?}");
}
