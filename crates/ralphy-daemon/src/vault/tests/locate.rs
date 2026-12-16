//! The checkout that holds a folder of the CLI, on temp projects registered in a temp store.

use std::path::{Path, PathBuf};

use crate::checkout::WORKTREES_REL;
use crate::registry;
use crate::vault::locate::checkout_holding;

/// A registry in a temp store with each `(slug, folder)` of `projects`.
fn registry_of(store: &Path, projects: &[(&str, &Path)]) -> PathBuf {
    let mut repos = registry::RegistryStore::default();
    for (slug, folder) in projects {
        repos.upsert(slug, &folder.to_string_lossy());
    }
    let path = store.join("repos.toml");
    registry::save_to(&repos, &path).expect("the registry");
    path
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).expect("the folder is canonical")
}

#[test]
fn a_folder_of_a_project_inside_another_belongs_to_the_inner_one() {
    let store = tempfile::tempdir().expect("a temp store");
    let outer = tempfile::tempdir().expect("a temp project");
    let inner = outer.path().join("inner");
    std::fs::create_dir_all(inner.join("src")).expect("the inner project");
    let projects = [
        ("owner/outer", outer.path()),
        ("owner/inner", inner.as_path()),
    ];
    let registry = registry_of(store.path(), &projects);
    let found = checkout_holding(&registry, &inner.join("src")).expect("a checkout");
    assert_eq!(found, canonical(&inner));
    let found = checkout_holding(&registry, outer.path()).expect("a checkout");
    assert_eq!(found, canonical(outer.path()));
}

#[test]
fn a_folder_inside_an_agent_worktree_belongs_to_its_registered_checkout() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = tempfile::tempdir().expect("a temp project");
    let worktree = project.path().join(WORKTREES_REL).join("wt-a");
    std::fs::create_dir_all(worktree.join("src")).expect("the worktree");
    let pointer = format!(
        "gitdir: {}\n",
        project.path().join(".git/worktrees/wt-a").display()
    );
    std::fs::write(worktree.join(".git"), pointer).expect("the worktree's git pointer");
    let registry = registry_of(store.path(), &[("owner/demo", project.path())]);
    let found = checkout_holding(&registry, &worktree.join("src")).expect("a checkout");
    assert_eq!(found, canonical(project.path()));
}
