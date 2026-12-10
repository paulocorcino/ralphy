//! A queue run records the working trees its agent makes, and collects the
//! finished ones when it ends.

use std::path::PathBuf;

use ralphy_core::agent_worktrees::inventory;
use ralphy_core::{Agent, Execution, Issue, Plan, Workspace};

use super::*;

/// The scripted agent, plus one working tree on the new branch `agent-x` that
/// each execute adds under `.claude/worktrees/`; `dirty` leaves a new file in it.
struct TreeMakingAgent {
    inner: ScriptedAgent,
    dirty: bool,
}

impl TreeMakingAgent {
    fn new(dirty: bool) -> Self {
        Self {
            inner: ScriptedAgent::new(vec![Outcome::Done]),
            dirty,
        }
    }
}

fn tree_path(repo: &std::path::Path) -> PathBuf {
    repo.join(".claude").join("worktrees").join("agent-x")
}

impl Agent for TreeMakingAgent {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn plan(&self, issue: &Issue, ws: &Workspace) -> anyhow::Result<Plan> {
        self.inner.plan(issue, ws)
    }

    fn execute(&self, plan: &Plan, ws: &Workspace) -> anyhow::Result<Execution> {
        let execution = self.inner.execute(plan, ws)?;
        let repo = ws.repo_root();
        let tree = tree_path(repo);
        let tree_arg = tree.to_str().expect("a temp path is UTF-8");
        git(
            repo,
            &["worktree", "add", "-q", "-b", "agent-x", tree_arg, "HEAD"],
        );
        if self.dirty {
            fs::write(tree.join("draft.txt"), "draft\n").expect("write into the tree");
        }
        Ok(execution)
    }
}

/// A repo whose `.claude/` folder git ignores, so the tree the agent makes
/// inside it is no change of the primary.
fn repo_ignoring_claude(name: &str) -> PathBuf {
    let repo = init_repo(name);
    fs::write(repo.join(".git").join("info").join("exclude"), ".claude/\n")
        .expect("write the exclude file");
    repo
}

fn worktree_list(repo: &std::path::Path) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .expect("spawn git");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn a_queue_run_records_the_tree_its_agent_made_with_the_run_as_origin() {
    let repo = repo_ignoring_claude("aw-record");
    let agent = TreeMakingAgent::new(true);

    run_queue(
        &cfg(&repo, "stamp-aw-record", false),
        &[issue(1)],
        &agent,
        &RecordingTracker::default(),
        &ScriptedClock::never(),
    )
    .expect("the run");

    let trees = inventory(&repo).expect("inventory");
    let made = trees
        .iter()
        .find(|t| t.path.ends_with("/agent-x"))
        .unwrap_or_else(|| panic!("the tree is listed: {trees:#?}"));
    let origins: Vec<&str> = made.origins.iter().map(|o| o.origin.as_str()).collect();
    assert_eq!(origins, vec!["run:stamp-aw-record"], "{made:#?}");
    assert_eq!(
        made.origins.first().map(|o| o.vendor.as_str()),
        Some("scripted")
    );

    remove_scratch(&repo);
}

#[test]
fn a_queue_run_collects_a_finished_tree_when_it_ends() {
    let repo = repo_ignoring_claude("aw-collect");
    let agent = TreeMakingAgent::new(false);

    run_queue(
        &cfg(&repo, "stamp-aw-collect", false),
        &[issue(1)],
        &agent,
        &RecordingTracker::default(),
        &ScriptedClock::never(),
    )
    .expect("the run");

    let tree = tree_path(&repo);
    assert!(!tree.exists(), "the tree's folder is gone");
    assert!(
        !worktree_list(&repo).contains("/agent-x"),
        "git no longer lists the tree: {}",
        worktree_list(&repo)
    );
    remove_scratch(&repo);
}
