use super::*;
use crate::git::git;
use std::path::PathBuf;
use tempfile::TempDir;

mod collect;

fn run(id: &str) -> OriginId {
    OriginId::Run(id.to_owned())
}

/// A repo on `main` with one commit, in its own temp dir.
fn repo() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ralphy-aw-")
        .tempdir()
        .expect("a temp dir");
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).expect("the temp dir is writable");
    git(&root, &["init", "-q", "-b", "main"]).expect("git init");
    for (key, value) in [
        ("user.email", "t@example.com"),
        ("user.name", "Test"),
        ("core.autocrlf", "false"),
    ] {
        git(&root, &["config", key, value]).expect("git config");
    }
    std::fs::write(root.join("README.md"), "hello\n").expect("the repo is writable");
    git(&root, &["add", "."]).expect("git add");
    git(&root, &["commit", "-q", "-m", "init"]).expect("git commit");
    (dir, root)
}

/// Add a tree at `path` on the new branch `branch`, cut from `main`.
fn add_tree(root: &Path, branch: &str, path: &Path) {
    let path = path.to_str().expect("a temp path is UTF-8");
    git(
        root,
        &[
            "worktree",
            "add",
            "-q",
            "--no-track",
            "-b",
            branch,
            path,
            "main",
        ],
    )
    .expect("git worktree add");
}

/// A tree path under the primary's `.claude/worktrees/`.
fn inside(root: &Path, name: &str) -> PathBuf {
    root.join(".claude").join("worktrees").join(name)
}

/// The tree whose path ends with `/<name>`.
fn tree<'a>(trees: &'a [Tree], name: &str) -> &'a Tree {
    let suffix = format!("/{name}");
    trees
        .iter()
        .find(|t| t.path.ends_with(&suffix))
        .unwrap_or_else(|| panic!("no tree named {name} in {trees:#?}"))
}

fn origin_names(tree: &Tree) -> Vec<&str> {
    tree.origins.iter().map(|o| o.origin.as_str()).collect()
}

fn me() -> u32 {
    std::process::id()
}

#[test]
fn inventory_sorts_checkout_agent_and_operator_trees() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    add_tree(&root, "agent-x", &inside(&root, "agent-x"));
    close_origin(&root, &run("r1")).expect("close");
    crate::checkouts::add(&root, "co-1", None).expect("a Checkout");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let trees = inventory(&root).expect("inventory");
    let kinds: Vec<TreeKind> = trees.iter().map(|t| t.kind).collect();
    assert_eq!(kinds.first(), Some(&TreeKind::Primary), "{trees:#?}");
    assert_eq!(tree(&trees, "co-1").kind, TreeKind::Checkout);
    assert_eq!(tree(&trees, "agent-x").kind, TreeKind::AgentWorktree);
    assert_eq!(tree(&trees, "by-hand").kind, TreeKind::Operator);
    assert_eq!(trees.len(), 4, "{trees:#?}");
}

#[test]
fn a_closed_origin_records_only_new_trees_that_are_not_checkouts() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    add_tree(&root, "agent-x", &inside(&root, "agent-x"));
    crate::checkouts::add(&root, "co-1", None).expect("a Checkout");
    let new = close_origin(&root, &run("r1")).expect("close");

    let record = record::load(&root);
    assert_eq!(record.trees.len(), 1, "{record:#?}");
    let (path, origins) = record.trees.iter().next().expect("one entry");
    assert!(path.ends_with("/agent-x"), "{path}");
    assert_eq!(new, vec![path.clone()]);
    let names: Vec<&str> = origins.iter().map(|o| o.origin.as_str()).collect();
    assert_eq!(names, vec!["run:r1"]);
    assert_eq!(origins.first().map(|o| o.vendor.as_str()), Some("agent-a"));
    assert!(origins.iter().all(|o| o.branch_created), "{origins:#?}");
    assert!(record.open.is_empty(), "the origin is closed: {record:#?}");
}

#[test]
fn a_tree_made_by_hand_has_no_origin() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    close_origin(&root, &run("r1")).expect("close");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let trees = inventory(&root).expect("inventory");
    let by_hand = tree(&trees, "by-hand");
    assert!(by_hand.origins.is_empty(), "{by_hand:#?}");
    assert_eq!(by_hand.kind, TreeKind::Operator);
    assert_eq!(by_hand.state, TreeState::NotAgent);
    let head = by_hand.head.as_ref().expect("the tree has a commit");
    assert_eq!(head.subject, "init");
    assert!(head.hash.len() >= 7, "{head:#?}");
    assert!(head.date.contains('T'), "an RFC 3339 date: {head:#?}");
}

#[test]
fn a_tree_of_the_operator_names_what_a_removal_would_lose() {
    let (_dir, root) = repo();
    add_tree(&root, "by-hand-dirty", &inside(&root, "by-hand-dirty"));
    add_tree(&root, "by-hand-branch", &inside(&root, "by-hand-branch"));
    let dirty = inside(&root, "by-hand-dirty");
    std::fs::write(dirty.join("new.txt"), "x\n").expect("the tree is writable");
    let detached = inside(&root, "by-hand-detached");
    let detached_arg = detached.to_str().expect("a temp path is UTF-8");
    git(
        &root,
        &["worktree", "add", "-q", "--detach", detached_arg, "main"],
    )
    .expect("add");
    // Not the commit of `by-hand-branch`: the same tree, message and second
    // would give the same hash, and that branch would hold it.
    std::fs::write(detached.join("detached.txt"), "detached\n").expect("the tree is writable");
    git(&detached, &["add", "."]).expect("git add");
    git(&detached, &["commit", "-q", "-m", "detached work"]).expect("git commit");
    let branch = inside(&root, "by-hand-branch");
    std::fs::write(branch.join("work.txt"), "work\n").expect("the tree is writable");
    git(&branch, &["add", "."]).expect("git add");
    git(&branch, &["commit", "-q", "-m", "work"]).expect("git commit");

    let trees = inventory(&root).expect("inventory");

    assert_eq!(
        tree(&trees, "by-hand-dirty").state,
        TreeState::PendingChanges
    );
    assert_eq!(
        tree(&trees, "by-hand-detached").state,
        TreeState::UniqueCommits
    );
    assert_eq!(
        tree(&trees, "by-hand-branch").state,
        TreeState::NotAgent,
        "its branch stays, so its commits are not lost"
    );
}

#[test]
fn states_name_changes_commits_live_locks_and_finished_trees() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    for name in ["t-dirty", "t-commit", "t-locked", "t-done"] {
        add_tree(&root, name, &inside(&root, name));
    }
    let dirty = inside(&root, "t-dirty");
    std::fs::write(dirty.join("new.txt"), "x\n").expect("the tree is writable");
    let commit = inside(&root, "t-commit");
    std::fs::write(commit.join("work.txt"), "work\n").expect("the tree is writable");
    git(&commit, &["add", "."]).expect("git add");
    git(&commit, &["commit", "-q", "-m", "work"]).expect("git commit");
    let locked = inside(&root, "t-locked");
    let reason = format!("agent session (pid {})", me());
    let locked_arg = locked.to_str().expect("a temp path is UTF-8");
    git(
        &root,
        &["worktree", "lock", "--reason", &reason, locked_arg],
    )
    .expect("git lock");
    close_origin(&root, &run("r1")).expect("close");

    let trees = inventory(&root).expect("inventory");
    let states: Vec<TreeState> = ["t-dirty", "t-commit", "t-locked", "t-done"]
        .iter()
        .map(|name| tree(&trees, name).state)
        .collect();
    assert_eq!(
        states,
        vec![
            TreeState::PendingChanges,
            TreeState::UniqueCommits,
            TreeState::LockedLive,
            TreeState::Finished,
        ],
        "{trees:#?}"
    );
    git(&root, &["worktree", "unlock", locked_arg]).expect("git unlock");
}

#[test]
fn an_unreadable_lock_reason_counts_as_alive() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    for name in ["t-reason", "t-bare"] {
        add_tree(&root, name, &inside(&root, name));
    }
    let with_reason = inside(&root, "t-reason");
    let bare = inside(&root, "t-bare");
    let reason_arg = with_reason.to_str().expect("a temp path is UTF-8");
    let bare_arg = bare.to_str().expect("a temp path is UTF-8");
    git(
        &root,
        &["worktree", "lock", "--reason", "held by hand", reason_arg],
    )
    .expect("lock");
    git(&root, &["worktree", "lock", bare_arg]).expect("lock");
    close_origin(&root, &run("r1")).expect("close");

    let trees = inventory(&root).expect("inventory");
    assert_eq!(
        tree(&trees, "t-reason").state,
        TreeState::LockedLive,
        "{trees:#?}"
    );
    assert_eq!(
        tree(&trees, "t-bare").state,
        TreeState::LockedLive,
        "{trees:#?}"
    );
    for arg in [reason_arg, bare_arg] {
        git(&root, &["worktree", "unlock", arg]).expect("git unlock");
    }
}

#[test]
fn a_record_entry_whose_tree_git_no_longer_lists_is_dropped() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    let gone = inside(&root, "agent-x");
    add_tree(&root, "agent-x", &gone);
    close_origin(&root, &run("r1")).expect("close");
    assert_eq!(record::load(&root).trees.len(), 1, "recorded first");

    let gone_arg = gone.to_str().expect("a temp path is UTF-8");
    git(&root, &["worktree", "remove", gone_arg]).expect("git worktree remove");
    open_origin(&root, &run("r2"), "agent-a", me()).expect("open again");

    let record = record::load(&root);
    assert!(record.trees.is_empty(), "{record:#?}");
}

#[test]
fn two_overlapping_origins_both_record_the_tree() {
    let (_dir, root) = repo();
    let console = OriginId::Console("c1".to_owned());
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open the run");
    open_origin(&root, &console, "agent-b", me()).expect("open the console");
    add_tree(&root, "agent-x", &inside(&root, "agent-x"));

    close_origin(&root, &run("r1")).expect("close the run");
    let trees = inventory(&root).expect("inventory");
    let made = tree(&trees, "agent-x");
    assert_eq!(
        origin_names(made),
        vec!["run:r1", "console:c1"],
        "{made:#?}"
    );
    assert_eq!(
        made.state,
        TreeState::OriginLive,
        "the console is still open"
    );

    close_origin(&root, &console).expect("close the console");
    let trees = inventory(&root).expect("inventory");
    let made = tree(&trees, "agent-x");
    assert_eq!(
        origin_names(made),
        vec!["run:r1", "console:c1"],
        "{made:#?}"
    );
    assert_eq!(made.state, TreeState::Finished);
}

#[test]
fn a_tree_outside_the_primary_root_is_marked_outside() {
    let (_dir, root) = repo();
    let sibling = tempfile::Builder::new()
        .prefix("ralphy-aw-out-")
        .tempdir()
        .expect("a temp dir");
    let outside = sibling.path().join("outside");
    add_tree(&root, "outside", &outside);
    add_tree(&root, "under", &inside(&root, "under"));

    let trees = inventory(&root).expect("inventory");
    assert!(tree(&trees, "outside").outside_root, "{trees:#?}");
    assert!(!tree(&trees, "under").outside_root, "{trees:#?}");
    assert!(
        trees.first().is_some_and(|t| !t.outside_root),
        "the primary is inside"
    );
    let outside_arg = outside.to_str().expect("a temp path is UTF-8");
    git(&root, &["worktree", "remove", outside_arg]).expect("git worktree remove");
}

#[test]
fn a_tree_made_while_a_live_origin_is_open_is_its_agent_worktree() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    add_tree(&root, "agent-x", &inside(&root, "agent-x"));

    let trees = inventory(&root).expect("inventory");
    let made = tree(&trees, "agent-x");
    assert_eq!(made.kind, TreeKind::AgentWorktree, "{made:#?}");
    assert_eq!(origin_names(made), vec!["run:r1"]);
    assert_eq!(made.state, TreeState::OriginLive);
}

#[test]
fn a_tree_made_while_the_owners_pid_names_another_process_stays_the_operators() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    record::update(&root, |record| {
        for origin in record.open.values_mut() {
            origin.owner_created = origin.owner_created.map(|created| created + 1);
        }
        Ok(())
    })
    .expect("the record is writable");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let trees = inventory(&root).expect("inventory");
    assert_eq!(
        tree(&trees, "by-hand").kind,
        TreeKind::Operator,
        "{trees:#?}"
    );
}

#[test]
fn an_owner_gone_at_open_stays_gone_when_its_pid_is_given_again() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", collect::dead_pid()).expect("open");
    record::update(&root, |record| {
        for origin in record.open.values_mut() {
            origin.owner_pid = me();
        }
        Ok(())
    })
    .expect("the record is writable");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let trees = inventory(&root).expect("inventory");
    assert_eq!(
        tree(&trees, "by-hand").kind,
        TreeKind::Operator,
        "{trees:#?}"
    );
}

#[test]
fn a_record_written_before_the_owner_start_was_kept_still_reads() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    record::update(&root, |record| {
        for origin in record.open.values_mut() {
            origin.owner_created = None;
        }
        Ok(())
    })
    .expect("the record is writable");
    let text = std::fs::read_to_string(record::path(&root)).expect("the record");
    assert!(!text.contains("owner_created"), "{text}");
    add_tree(&root, "agent-x", &inside(&root, "agent-x"));

    let trees = inventory(&root).expect("inventory");
    assert_eq!(
        tree(&trees, "agent-x").kind,
        TreeKind::AgentWorktree,
        "{trees:#?}"
    );
}

#[test]
fn an_old_record_ends_when_its_owners_pid_names_a_process_that_started_later() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", me()).expect("open");
    record::update(&root, |record| {
        for origin in record.open.values_mut() {
            origin.owner_created = None;
            origin.started = "2020-01-01T00:00:00Z".to_owned();
        }
        Ok(())
    })
    .expect("the record is writable");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let trees = inventory(&root).expect("inventory");
    assert_eq!(
        tree(&trees, "by-hand").kind,
        TreeKind::Operator,
        "{trees:#?}"
    );
}

#[test]
fn a_tree_made_after_an_open_origin_died_stays_the_operators() {
    let (_dir, root) = repo();
    open_origin(&root, &run("r1"), "agent-a", collect::dead_pid()).expect("open");
    add_tree(&root, "by-hand", &inside(&root, "by-hand"));

    let trees = inventory(&root).expect("inventory");
    assert_eq!(
        tree(&trees, "by-hand").kind,
        TreeKind::Operator,
        "{trees:#?}"
    );
}
