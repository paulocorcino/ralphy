//! A queue run records the working trees its agent makes, and collects the
//! finished ones when it ends. An item whose agent left a tree outside the
//! project ends non-green, unless the repo allows it (ADR-0100 D3, D6).

use std::path::PathBuf;

use ralphy_core::agent_worktrees::inventory;
use ralphy_core::{
    Agent, Execution, Issue, Plan, QueueReport, ResultStatus, Settings, SkipReason, Workspace,
};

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

/// The scripted agent, plus, on its first execute only, one working tree at
/// `outside`, a folder beside the repo; `dirty` leaves a new file in it.
/// `allow_after` writes `worktree.allow_outside` with that value once the tree
/// is made.
struct OutsideTreeAgent {
    inner: ScriptedAgent,
    outside: PathBuf,
    dirty: bool,
    allow_after: Option<bool>,
}

impl OutsideTreeAgent {
    fn new(repo: &std::path::Path, executes: usize) -> Self {
        let mut name = repo.file_name().expect("the repo has a name").to_owned();
        name.push("-out");
        Self {
            inner: ScriptedAgent::new(vec![Outcome::Done; executes]),
            outside: repo.with_file_name(name),
            dirty: true,
            allow_after: None,
        }
    }
}

impl Agent for OutsideTreeAgent {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn plan(&self, issue: &Issue, ws: &Workspace) -> anyhow::Result<Plan> {
        self.inner.plan(issue, ws)
    }

    fn execute(&self, plan: &Plan, ws: &Workspace) -> anyhow::Result<Execution> {
        let first = self.inner.executed.borrow().is_empty();
        let execution = self.inner.execute(plan, ws)?;
        if first {
            let repo = ws.repo_root();
            let tree_arg = self.outside.to_str().expect("a temp path is UTF-8");
            git(
                repo,
                &["worktree", "add", "-q", "-b", "agent-out", tree_arg, "HEAD"],
            );
            if self.dirty {
                fs::write(self.outside.join("draft.txt"), "draft\n").expect("write into the tree");
            }
            if let Some(allow) = self.allow_after {
                set_allow_outside(repo, allow);
            }
        }
        Ok(execution)
    }
}

fn set_allow_outside(repo: &std::path::Path, allow: bool) {
    let ws = Workspace::new(repo);
    let mut settings = Settings::load(&ws).expect("load the settings");
    settings.worktree.allow_outside = Some(allow);
    settings.save(&ws).expect("save the settings");
}

fn same_folder(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn run_outside(
    repo: &std::path::Path,
    stamp: &str,
    agent: &OutsideTreeAgent,
    n: u64,
) -> QueueReport {
    let issues: Vec<Issue> = (1..=n).map(issue).collect();
    run_queue(
        &cfg(repo, stamp, false),
        &issues,
        agent,
        &RecordingTracker::default(),
        &ScriptedClock::never(),
    )
    .expect("the run")
}

#[test]
fn an_item_that_left_a_tree_outside_ends_non_green_with_its_path() {
    let repo = init_repo("aw-out-fail");
    let agent = OutsideTreeAgent::new(&repo, 1);

    let report = run_outside(&repo, "stamp-aw-out-fail", &agent, 1);

    let item = report.worked.first().expect("the item is recorded");
    assert_eq!(item.status, ResultStatus::Skipped, "{item:?}");
    assert!(!item.closed, "{item:?}");
    let Some(SkipReason::AgentWorktreeOutside { path }) = &item.skip else {
        panic!("the reason is the tree left outside: {item:?}");
    };
    let name = agent.outside.file_name().expect("the tree has a name");
    assert!(
        path.ends_with(&format!("/{}", name.to_string_lossy())),
        "the reason names {} in git's spelling: {path}",
        agent.outside.display()
    );
    remove_scratch(&repo);
    remove_scratch(&agent.outside);
}

/// A clean tree outside fails its item too, and the run's collector then
/// removes it, because nothing in it would be lost.
#[test]
fn a_clean_tree_left_outside_fails_the_item_and_is_collected_at_the_end() {
    let repo = init_repo("aw-out-clean");
    let mut agent = OutsideTreeAgent::new(&repo, 1);
    agent.dirty = false;

    let report = run_outside(&repo, "stamp-aw-out-clean", &agent, 1);

    let item = report.worked.first().expect("the item is recorded");
    assert_eq!(item.status, ResultStatus::Skipped, "{item:?}");
    assert!(!item.closed, "{item:?}");
    let Some(SkipReason::AgentWorktreeOutside { path }) = &item.skip else {
        panic!("the reason is the tree left outside: {item:?}");
    };
    let name = agent.outside.file_name().expect("the tree has a name");
    assert!(
        path.ends_with(&format!("/{}", name.to_string_lossy())),
        "{path}"
    );
    assert!(
        !agent.outside.exists(),
        "the collector removed the tree's folder"
    );
    let listed = inventory(&repo).expect("inventory");
    assert!(
        !listed
            .iter()
            .any(|t| t.path.ends_with(&format!("/{}", name.to_string_lossy()))),
        "git no longer lists the tree: {}",
        worktree_list(&repo)
    );
    remove_scratch(&repo);
    remove_scratch(&agent.outside);
}

#[test]
fn the_tree_left_outside_is_still_there_after_the_item() {
    let repo = init_repo("aw-out-kept");
    let agent = OutsideTreeAgent::new(&repo, 1);

    run_outside(&repo, "stamp-aw-out-kept", &agent, 1);

    assert!(
        agent.outside.join("draft.txt").is_file(),
        "the tree's folder and work stay"
    );
    let listed = inventory(&repo).expect("inventory");
    assert!(
        listed
            .iter()
            .any(|t| same_folder(std::path::Path::new(&t.path), &agent.outside)),
        "git still lists the tree: {}",
        worktree_list(&repo)
    );
    remove_scratch(&repo);
    remove_scratch(&agent.outside);
}

#[test]
fn with_allow_outside_on_the_same_item_ends_green_and_is_recorded() {
    let repo = init_repo("aw-out-allow");
    set_allow_outside(&repo, true);
    let agent = OutsideTreeAgent::new(&repo, 1);

    let report = run_outside(&repo, "stamp-aw-out-allow", &agent, 1);

    let item = report.worked.first().expect("the item is recorded");
    assert_eq!(item.status, ResultStatus::Done, "{item:?}");
    assert!(item.closed && item.skip.is_none(), "{item:?}");
    let trees = inventory(&repo).expect("inventory");
    let made = trees
        .iter()
        .find(|t| same_folder(std::path::Path::new(&t.path), &agent.outside))
        .unwrap_or_else(|| panic!("the tree is listed: {trees:#?}"));
    let origins: Vec<&str> = made.origins.iter().map(|o| o.origin.as_str()).collect();
    assert_eq!(origins, vec!["run:stamp-aw-out-allow"], "{made:#?}");
    assert!(made.outside_root, "{made:#?}");
    remove_scratch(&repo);
    remove_scratch(&agent.outside);
}

/// The setting is on for item 1, whose agent turns it off after leaving its
/// tree: item 2 then runs with the check on, over a tree it found there.
#[test]
fn a_tree_left_by_an_earlier_item_does_not_fail_the_next() {
    let repo = init_repo("aw-out-next");
    set_allow_outside(&repo, true);
    let mut agent = OutsideTreeAgent::new(&repo, 2);
    agent.allow_after = Some(false);

    let report = run_outside(&repo, "stamp-aw-out-next", &agent, 2);

    let statuses: Vec<(u64, ResultStatus, bool)> = report
        .worked
        .iter()
        .map(|r| (r.number, r.status, r.closed))
        .collect();
    assert_eq!(
        statuses,
        vec![(1, ResultStatus::Done, true), (2, ResultStatus::Done, true)],
        "{:?}",
        report.worked
    );
    remove_scratch(&repo);
    remove_scratch(&agent.outside);
}
