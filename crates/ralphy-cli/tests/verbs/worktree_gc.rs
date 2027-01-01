//! End-to-end coverage for `ralphy worktree gc` and the `trees` field of
//! `ralphy worktree list --format json`: each test builds a temp repo with one
//! Agent worktree in a sibling temp dir, recorded as made by a closed run.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::support::{git_output, ralphy, run_git};

struct Fixture {
    _repo: TempDir,
    _outside: TempDir,
    root: String,
    tree: PathBuf,
    /// The tree's path in git's spelling, the key of the origin record.
    tree_key: String,
}

/// A repo with one commit and an Agent worktree `agent-x` outside its root,
/// whose branch `agent-x` an agent created and whose origin `run:r1` closed.
fn fixture() -> Fixture {
    let repo = tempfile::tempdir().expect("creating a temporary directory");
    let outside = tempfile::tempdir().expect("creating a temporary directory");
    let root = repo.path();
    run_git(root, &["init", "--quiet", "-b", "main"]);
    run_git(root, &["config", "user.email", "test@example.com"]);
    run_git(root, &["config", "user.name", "Test"]);
    run_git(root, &["commit", "--allow-empty", "--quiet", "-m", "init"]);
    let tree = outside.path().join("agent-x");
    let tree_arg = tree.to_string_lossy().to_string();
    run_git(
        root,
        &["worktree", "add", "--quiet", "-b", "agent-x", &tree_arg],
    );
    let tree_key = git_output(&tree, &["rev-parse", "--show-toplevel"]);
    record_origin(root, &tree_key);
    Fixture {
        root: root.to_string_lossy().to_string(),
        _repo: repo,
        _outside: outside,
        tree,
        tree_key,
    }
}

fn record_origin(root: &Path, tree_key: &str) {
    let record = serde_json::json!({
        "version": 1,
        "open": {},
        "trees": {
            tree_key: [{
                "origin": "run:r1",
                "vendor": "agent-a",
                "created": "2026-12-10T00:00:00Z",
                "branch_created": true,
            }],
        },
    });
    std::fs::create_dir_all(root.join(".ralphy")).expect("creating a directory");
    std::fs::write(
        root.join(".ralphy/agent-worktrees.json"),
        record.to_string(),
    )
    .expect("writing the origin record");
}

fn stdout_of(args: &[&str]) -> String {
    let out = ralphy(args);
    assert!(
        out.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn worktree_gc_removes_a_finished_agent_worktree() {
    let f = fixture();

    let text = stdout_of(&["worktree", "gc", "--repo", &f.root]);

    assert!(
        text.contains(&format!("removed {}", f.tree_key)),
        "got: {text}"
    );
    assert!(!f.tree.exists(), "the folder is gone");
}

#[test]
fn worktree_gc_dry_run_removes_nothing() {
    let f = fixture();

    let text = stdout_of(&["worktree", "gc", "--dry-run", "--repo", &f.root]);

    assert!(
        text.contains(&format!("removed {}", f.tree_key)),
        "the dry run lists the tree: {text}"
    );
    assert!(f.tree.exists(), "the folder is still on disk");
}

#[test]
fn worktree_list_text_names_every_tree_with_its_maker_and_state() {
    let f = fixture();
    let by_hand = f.tree.with_file_name("by-hand");
    let by_hand_arg = by_hand.to_string_lossy();
    run_git(
        Path::new(&f.root),
        &["worktree", "add", "--quiet", "-b", "mine", &by_hand_arg],
    );
    std::fs::write(by_hand.join("draft.txt"), "x").expect("writing a file");
    let by_hand_key = git_output(&by_hand, &["rev-parse", "--show-toplevel"]);

    let text = stdout_of(&["worktree", "list", "--repo", &f.root]);

    let agent = format!(
        "  {}  agent-x  (made by an agent, finished, outside the project)",
        f.tree_key
    );
    let hand = format!(
        "  {by_hand_key}  mine  (not made by an agent, uncommitted changes, outside the project)"
    );
    for line in [agent, hand] {
        assert!(
            text.lines().any(|l| l == line),
            "no line {line:?} in: {text}"
        );
    }
}

#[test]
fn worktree_list_json_gives_kind_origin_and_state_for_every_tree() {
    let f = fixture();

    let text = stdout_of(&["worktree", "list", "--format", "json", "--repo", &f.root]);

    let v: serde_json::Value = serde_json::from_str(&text).expect("list prints JSON");
    let trees = v["trees"].as_array().expect("trees is an array");
    assert_eq!(trees.len(), 2, "the primary and the agent tree: {v}");
    assert_eq!(trees[0]["kind"], "primary");
    assert_eq!(trees[1]["kind"], "agent-worktree");
    assert_eq!(trees[1]["state"], "finished");
    assert_eq!(trees[1]["origins"][0]["origin"], "run:r1");
    assert_eq!(trees[1]["outside_root"], true);
    assert_eq!(trees[1]["path"], f.tree_key.as_str());
}

#[test]
fn worktree_list_json_keeps_the_old_fields_when_the_inventory_fails() {
    let f = fixture();
    std::fs::remove_dir_all(&f.tree).expect("removing the tree folder");
    run_git(
        Path::new(&f.root),
        &["update-ref", "-d", "refs/heads/agent-x"],
    );

    let text = stdout_of(&["worktree", "list", "--format", "json", "--repo", &f.root]);

    let v: serde_json::Value = serde_json::from_str(&text).expect("list prints JSON");
    assert!(v["primary"].is_string(), "got: {v}");
    assert!(v["worktrees"].is_array(), "got: {v}");
    assert!(
        v.get("trees").is_none(),
        "no trees when the inventory fails: {v}"
    );
}

#[test]
fn worktree_gc_json_reports_the_removed_tree() {
    let f = fixture();

    let text = stdout_of(&["worktree", "gc", "--format", "json", "--repo", &f.root]);

    let v: serde_json::Value = serde_json::from_str(&text).expect("gc prints JSON");
    assert_eq!(v["removed"][0], f.tree_key.as_str(), "got: {v}");
    assert_eq!(v["refused"], serde_json::json!([]));
    assert_eq!(v["branches_kept"], serde_json::json!([]));
}

#[test]
fn allow_outside_round_trips_through_config_set_and_view() {
    let f = fixture();

    stdout_of(&[
        "config",
        "--repo",
        &f.root,
        "set",
        "worktree.allow_outside",
        "true",
    ]);
    let text = stdout_of(&["config", "--repo", &f.root, "get", "--json"]);

    let v: serde_json::Value = serde_json::from_str(&text).expect("config get prints JSON");
    assert_eq!(v["worktree.allow_outside"], true, "got: {v}");
}
