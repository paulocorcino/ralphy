//! End-to-end coverage for `ralphy worktree origin start|end` and for
//! `ralphy worktree gc --path [--discard]`: each test builds a temp repo, makes
//! its trees with git, and records their origins through the verbs.

use std::path::{Path, PathBuf};
use std::process::Output;

use tempfile::TempDir;

use super::support::{commit, git_output, ralphy, run_git};

struct Repo {
    _dir: TempDir,
    root: PathBuf,
    root_arg: String,
}

/// A repo on `main` with one commit, at `<temp>/repo`, so a sibling folder
/// `<temp>/<name>` is outside its root.
fn repo() -> Repo {
    let dir = tempfile::tempdir().expect("creating a temporary directory");
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).expect("creating the repo folder");
    run_git(&root, &["init", "--quiet", "-b", "main"]);
    run_git(&root, &["config", "user.email", "test@example.com"]);
    run_git(&root, &["config", "user.name", "Test"]);
    run_git(&root, &["config", "core.autocrlf", "false"]);
    commit(&root, "README.md", "hello\n", "init");
    Repo {
        root_arg: root.to_string_lossy().into_owned(),
        root,
        _dir: dir,
    }
}

impl Repo {
    /// Add a tree at `path` on the new branch `branch`.
    fn add_tree(&self, branch: &str, path: &Path) -> String {
        let arg = path.to_string_lossy().into_owned();
        run_git(
            &self.root,
            &["worktree", "add", "--quiet", "-b", branch, &arg, "main"],
        );
        git_output(path, &["rev-parse", "--show-toplevel"])
    }

    fn sibling(&self, name: &str) -> PathBuf {
        self.root
            .parent()
            .expect("the repo has a parent folder")
            .join(name)
    }

    fn origin_start(&self, id: &str, owner_pid: u32) {
        let pid = owner_pid.to_string();
        let args = [
            "worktree",
            "origin",
            "start",
            "--repo",
            &self.root_arg,
            "--id",
            id,
            "--vendor",
            "agent-a",
            "--owner-pid",
            &pid,
        ];
        success(&args);
    }

    fn origin_end(&self, id: &str) -> serde_json::Value {
        let args = [
            "worktree",
            "origin",
            "end",
            "--repo",
            &self.root_arg,
            "--id",
            id,
            "--format",
            "json",
        ];
        serde_json::from_str(&success(&args)).expect("origin end prints JSON")
    }

    /// An Agent worktree on the new branch `branch` at `path`, made by the
    /// closed origin `console:c1`.
    fn agent_tree(&self, branch: &str, path: &Path) -> String {
        self.origin_start("console:c1", std::process::id());
        let key = self.add_tree(branch, path);
        self.origin_end("console:c1");
        key
    }

    fn gc_path(&self, path: &Path, extra: &[&str]) -> Output {
        let path = path.to_string_lossy().into_owned();
        let mut args = vec!["worktree", "gc", "--repo", &self.root_arg, "--path", &path];
        args.extend_from_slice(extra);
        ralphy(&args)
    }
}

fn success(args: &[&str]) -> String {
    let out = ralphy(args);
    assert!(
        out.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn branch_exists(root: &Path, branch: &str) -> bool {
    !git_output(root, &["branch", "--list", branch]).is_empty()
}

#[test]
fn origin_end_lists_a_tree_made_since_origin_start() {
    let r = repo();
    r.add_tree("before", &r.root.join("before"));
    r.origin_start("console:c1", std::process::id());
    let key = r.add_tree("after", &r.root.join("after"));

    let v = r.origin_end("console:c1");

    assert_eq!(
        v,
        serde_json::json!({
            "trees": [{"path": key, "outside_root": false, "vendor": "agent-a"}],
        })
    );
}

#[test]
fn origin_end_marks_a_tree_outside_the_primary() {
    let r = repo();
    r.origin_start("console:c1", std::process::id());
    let key = r.add_tree("outside", &r.sibling("outside"));

    let v = r.origin_end("console:c1");

    assert_eq!(v["trees"][0]["path"], key.as_str(), "got: {v}");
    assert_eq!(v["trees"][0]["outside_root"], true, "got: {v}");
}

#[test]
fn gc_path_with_discard_removes_a_tree_of_the_operator_with_changes_and_keeps_its_branch() {
    let r = repo();
    let tree = r.sibling("by-hand");
    r.add_tree("by-hand", &tree);
    std::fs::write(tree.join("new.txt"), "x\n").expect("the tree is writable");

    let out = r.gc_path(&tree, &["--discard"]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!tree.exists(), "the tree of the operator is gone");
    assert!(branch_exists(&r.root, "by-hand"), "its branch stays");
}

#[test]
fn gc_path_removes_a_clean_tree_of_the_operator_and_keeps_its_branch() {
    let r = repo();
    let clean = r.sibling("by-hand");
    let dirty = r.sibling("by-hand-dirty");
    r.add_tree("by-hand", &clean);
    r.add_tree("by-hand-dirty", &dirty);
    std::fs::write(dirty.join("new.txt"), "x\n").expect("the tree is writable");

    success(&[
        "worktree",
        "gc",
        "--repo",
        &r.root_arg,
        "--path",
        &clean.to_string_lossy(),
    ]);
    r.gc_path(&dirty, &[]);

    assert!(!clean.exists(), "the clean tree is gone");
    assert!(branch_exists(&r.root, "by-hand"), "its branch stays");
    assert!(dirty.is_dir(), "a tree with changes stays");
}

#[test]
fn gc_path_refuses_a_checkout() {
    let r = repo();
    success(&["worktree", "add", "--repo", &r.root_arg, "co1"]);
    let checkout = r.root.join(".ralphy").join("worktrees").join("co1");

    let out = r.gc_path(&checkout, &[]);

    assert!(!out.status.success(), "gc --path refused the Checkout");
    assert!(checkout.is_dir(), "the Checkout stays");
}

#[test]
fn gc_path_without_discard_keeps_a_tree_with_changes() {
    let r = repo();
    let tree = r.sibling("agent-x");
    let key = r.agent_tree("agent-x", &tree);
    std::fs::write(tree.join("README.md"), "changed\n").expect("changing a file");

    let out = r.gc_path(&tree, &["--format", "json"]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("gc prints JSON");
    assert_eq!(
        v["kept"],
        serde_json::json!([{"path": key, "reason": "pending-changes"}])
    );
    assert!(tree.is_dir(), "the tree stays");
}

#[test]
fn gc_path_with_discard_removes_it_and_keeps_an_unmerged_branch() {
    let r = repo();
    let tree = r.sibling("agent-x");
    r.agent_tree("agent-x", &tree);
    commit(&tree, "work.txt", "work\n", "work of the agent");
    std::fs::write(tree.join("README.md"), "changed\n").expect("changing a file");

    let out = r.gc_path(&tree, &["--discard"]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!tree.exists(), "the tree is gone");
    assert!(
        branch_exists(&r.root, "agent-x"),
        "the unmerged branch stays"
    );
}

#[test]
fn gc_path_refuses_a_tree_whose_origin_is_live() {
    let r = repo();
    r.origin_start("console:c1", std::process::id());
    r.origin_start("console:c2", std::process::id());
    let tree = r.sibling("agent-x");
    r.add_tree("agent-x", &tree);
    r.origin_end("console:c1");

    let out = r.gc_path(&tree, &["--discard"]);

    assert!(!out.status.success(), "console:c2 is still open");
    assert!(tree.is_dir(), "the tree stays");
}
