use super::*;
use crate::checkouts::remove::remove_tree;

fn branch_exists(root: &Path, name: &str) -> bool {
    raw(
        root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
    )
    .expect("git runs")
    .status
    .success()
}

/// A repo with one tree on the new branch `agent-x`, made in a sibling temp
/// dir outside the repo: the removal finds it by its path, never by a name.
fn repo_with_a_tree_outside(tag: &str) -> (PathBuf, PathBuf) {
    let root = tmp(&format!("{tag}-root"));
    let tree = tmp(&format!("{tag}-tree"));
    remove_scratch(&tree);
    git(&root, &["init", "-q", "-b", "main"]).expect("the scratch repo is writable");
    configure(&root);
    commit_file(&root, "README.md", "hello\n", "init");
    add_worktree(&root, "agent-x", &tree.to_string_lossy());
    (root, tree)
}

#[test]
fn remove_tree_refuses_a_dirty_tree_by_path() {
    let (root, tree) = repo_with_a_tree_outside("rt-dirty");
    std::fs::write(tree.join("untracked.txt"), "x\n").expect("the tree is writable");

    let err = remove_tree(&root, &tree, Some("agent-x")).expect_err("a dirty tree is refused");
    let name = tree
        .file_name()
        .expect("a temp dir has a name")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        err.downcast_ref::<RemoveError>(),
        Some(&RemoveError::Dirty { name }),
        "{err:?}"
    );
    assert!(
        tree.join("untracked.txt").is_file(),
        "the folder is still there"
    );
    assert!(branch_exists(&root, "agent-x"), "the branch is kept");

    remove_scratch(&root);
    remove_scratch(&tree);
}

#[test]
fn remove_tree_removes_a_clean_tree_by_path_and_keeps_an_unnamed_branch() {
    let (root, tree) = repo_with_a_tree_outside("rt-clean");

    remove_tree(&root, &tree, None).expect("a clean tree is removed");
    assert!(!tree.exists(), "the folder is gone");
    assert!(
        branch_exists(&root, "agent-x"),
        "no branch was named, none is deleted"
    );
    let listed = git(&root, &["worktree", "list", "--porcelain"]).expect("git lists");
    assert!(
        !listed.contains("agent-x"),
        "git no longer lists the tree: {listed}"
    );

    remove_scratch(&root);
    remove_scratch(&tree);
}
