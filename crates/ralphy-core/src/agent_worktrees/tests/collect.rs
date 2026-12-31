use super::*;

/// A repo with one Agent worktree per name, each on a new branch cut from
/// `main`, recorded by the closed origin `run:r1`.
fn repo_with_agent_trees(names: &[&str]) -> (TempDir, PathBuf) {
    let (dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    for name in names {
        add_tree(&root, name, &inside(&root, name));
    }
    close_origin(&root, &run("r1")).expect("close");
    (dir, root)
}

fn listed(root: &Path) -> String {
    git(root, &["worktree", "list", "--porcelain"]).expect("git worktree list")
}

fn branch_exists(root: &Path, branch: &str) -> bool {
    let rev = format!("refs/heads/{branch}");
    crate::git::commitish_exists(root, &rev)
}

fn path_of(root: &Path, name: &str) -> String {
    tree(&inventory(root).expect("inventory"), name)
        .path
        .clone()
}

/// The pid of a child process that has exited.
pub(super) fn dead_pid() -> u32 {
    let mut child = std::process::Command::new("git")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("spawn git");
    let pid = child.id();
    child.wait().expect("wait for git");
    pid
}

#[test]
fn collect_removes_a_finished_tree_and_its_merged_branch() {
    let (_dir, root) = repo_with_agent_trees(&["agent-x"]);
    let path = path_of(&root, "agent-x");

    let report = collect(&root, Mode::Apply).expect("collect");

    assert_eq!(report.removed, vec![path.clone()], "{report:#?}");
    assert!(!Path::new(&path).exists(), "the folder is gone");
    assert!(!listed(&root).contains(&path), "git no longer lists it");
    assert!(!branch_exists(&root, "agent-x"), "the branch is gone");
    let recorded = record::load(&root).trees;
    assert!(recorded.is_empty(), "its origins are gone: {recorded:?}");
}

#[test]
fn a_collection_with_nothing_to_drop_writes_nothing_in_the_project() {
    let (_dir, root) = repo();

    collect(&root, Mode::Apply).expect("collect");

    assert!(!root.join(".ralphy").exists(), "the project has no change");
}

#[test]
fn collect_keeps_each_unfinished_tree_with_its_reason() {
    let (_dir, root) = repo_with_agent_trees(&["t-dirty", "t-commit", "t-locked"]);
    std::fs::write(inside(&root, "t-dirty").join("new.txt"), "x\n").expect("writable");
    let commit = inside(&root, "t-commit");
    std::fs::write(commit.join("work.txt"), "work\n").expect("writable");
    git(&commit, &["add", "."]).expect("git add");
    git(&commit, &["commit", "-q", "-m", "work"]).expect("git commit");
    let locked = inside(&root, "t-locked");
    let locked_arg = locked.to_str().expect("a temp path is UTF-8");
    let reason = format!("agent session (pid {})", me());
    git(
        &root,
        &["worktree", "lock", "--reason", &reason, locked_arg],
    )
    .expect("git lock");
    crate::checkouts::add(&root, "co-1", None).expect("a Checkout");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let report = collect(&root, Mode::Apply).expect("collect");

    let table = [
        ("t-dirty", KeepReason::PendingChanges),
        ("t-commit", KeepReason::UniqueCommits),
        ("t-locked", KeepReason::LockedLive),
        ("co-1", KeepReason::Checkout),
        ("by-hand", KeepReason::Operator),
    ];
    for (name, reason) in table {
        let suffix = format!("/{name}");
        let kept = report.kept.iter().find(|k| k.path.ends_with(&suffix));
        assert_eq!(kept.map(|k| k.reason), Some(reason), "{name}: {report:#?}");
        assert!(Path::new(&path_of(&root, name)).is_dir(), "{name} stays");
    }
    assert!(report.removed.is_empty(), "{report:#?}");
    git(&root, &["worktree", "unlock", locked_arg]).expect("git unlock");
}

#[test]
fn collect_unlocks_and_removes_a_tree_locked_by_a_dead_process() {
    let (_dir, root) = repo_with_agent_trees(&["t-dead"]);
    let path = path_of(&root, "t-dead");
    let reason = format!("agent session (pid {})", dead_pid());
    git(&root, &["worktree", "lock", "--reason", &reason, &path]).expect("git lock");

    let report = collect(&root, Mode::Apply).expect("collect");

    assert_eq!(report.removed, vec![path.clone()], "{report:#?}");
    assert!(!Path::new(&path).exists(), "the folder is gone");
    assert!(!listed(&root).contains(&path), "git no longer lists it");
}

#[test]
fn collect_prunes_a_tree_whose_folder_is_gone() {
    let (_dir, root) = repo_with_agent_trees(&["t-gone"]);
    let path = path_of(&root, "t-gone");
    std::fs::remove_dir_all(&path).expect("delete the tree's folder");
    assert!(listed(&root).contains(&path), "git still lists it");

    let report = collect(&root, Mode::Apply).expect("collect");

    assert_eq!(report.pruned, vec![path.clone()], "{report:#?}");
    assert!(!listed(&root).contains(&path), "git no longer lists it");
}

#[test]
fn a_dry_run_removes_nothing_and_lists_what_it_would_remove() {
    let (_dir, root) = repo_with_agent_trees(&["agent-x"]);
    let path = path_of(&root, "agent-x");

    let report = collect(&root, Mode::DryRun).expect("collect");

    assert_eq!(report.removed, vec![path.clone()], "{report:#?}");
    assert!(Path::new(&path).is_dir(), "the folder stays");
    assert!(listed(&root).contains(&path), "git still lists it");
    assert!(branch_exists(&root, "agent-x"), "the branch stays");
}
