//! The worktrees a console makes (ADR-0100 D5, D10, D13): `ralphy worktree
//! origin start` when a console of a repo starts, then `origin end` and the
//! collector when it ends. Each runs on a task of its own, so a console never
//! waits on them, and a failure is only logged. A console with no repo (`~`)
//! or on a peer has no project root, so it records nothing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use tokio::task::JoinHandle;

use crate::session::{SessionId, SessionInfo};
use crate::worktree_gc::runner;
use crate::worktree_notices::NOTICES;

/// Per console whose origin was started: the task of `origin start`, and the
/// folder the console works in.
type Started = HashMap<SessionId, (JoinHandle<()>, PathBuf)>;

static STARTED: LazyLock<Mutex<Started>> = LazyLock::new(Mutex::default);

/// Whether a console records the trees it makes.
fn records(info: &SessionInfo) -> bool {
    info.repo != "~" && info.environment.is_none()
}

fn origin_id(info: &SessionInfo) -> String {
    format!("console:{}", info.id)
}

/// Start the origin of the console `info`, which works in `cwd`.
pub(super) fn console_started(info: &SessionInfo, cwd: &Path) {
    let Some(runner) = runner().filter(|_| records(info)) else {
        return;
    };
    let repo = cwd.to_string_lossy().into_owned();
    let argv = [
        "worktree",
        "origin",
        "start",
        "--repo",
        &repo,
        "--id",
        &origin_id(info),
    ]
    .into_iter()
    .map(str::to_owned)
    .chain(["--vendor".to_owned(), info.agent.clone()])
    .chain(["--owner-pid".to_owned(), runner.owner_pid.to_string()])
    .collect();
    let dir = cwd.to_path_buf();
    // The reply of `origin start` says nothing; `stdout` logs a failure.
    let task = tokio::spawn(async move {
        runner.stdout(argv, dir).await;
    });
    lock().insert(info.id, (task, cwd.to_path_buf()));
}

/// End the origin of the console `info`, note the trees it made outside the
/// primary, then collect its repo. Nothing for a console whose origin did not
/// start.
pub(super) fn console_ended(info: &SessionInfo) {
    let Some((started, cwd)) = lock().remove(&info.id) else {
        return;
    };
    let Some(runner) = runner() else {
        return;
    };
    let (slug, id) = (info.repo.clone(), origin_id(info));
    tokio::spawn(async move {
        if let Err(e) = started.await {
            tracing::warn!(error = %e, id, "the start of a console's origin did not end");
        }
        let repo = cwd.to_string_lossy().into_owned();
        let argv = ["worktree", "origin", "end", "--repo", &repo, "--id", &id];
        let argv = argv
            .into_iter()
            .chain(["--format", "json"])
            .map(str::to_owned);
        if let Some(stdout) = runner.stdout(argv.collect(), cwd.clone()).await {
            NOTICES.origin_ended(&slug, &stdout);
        }
        runner.collect(&slug, &cwd).await;
    });
}

fn lock() -> std::sync::MutexGuard<'static, Started> {
    STARTED.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::session::{console_spec, SessionManager};
    use crate::worktree_gc::fake::{taken, FakeSpawner, Spawned};
    use crate::worktree_gc::{follow_with, Runner};

    /// Follow consoles with a fake `ralphy`; the commands it is asked to run.
    fn follow() -> Spawned {
        let spawned = Spawned::default();
        follow_with(Runner {
            spawner: Arc::new(FakeSpawner {
                spawned: Arc::clone(&spawned),
                stdout: |command| {
                    if command.starts_with("worktree origin end") {
                        r#"{"trees":[]}"#
                    } else {
                        r#"{"kept":[]}"#
                    }
                },
            }),
            exe: "ralphy".into(),
            owner_pid: 42,
        });
        spawned
    }

    /// Open a console of `repo` in `cwd`, then close it.
    fn console(repo: &str, cwd: &Path) -> SessionId {
        let manager = Arc::new(SessionManager::new());
        let spec = console_spec(cwd.to_path_buf(), 24, 80, None);
        let (id, _att) = manager
            .spawn_attached(
                repo.to_owned(),
                "claude".to_owned(),
                "console".to_owned(),
                None,
                None,
                None,
                spec,
            )
            .expect("the platform shell spawns");
        assert!(manager.close(id), "the console is live until closed");
        id
    }

    /// The commands spawned once `count` are there, or after 10 s.
    async fn wait_for(spawned: &Spawned, count: usize) -> Vec<(String, PathBuf)> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while taken(spawned).len() < count && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        taken(spawned)
    }

    /// ADR-0100 D5, D10: the trees of a console are noted when it starts,
    /// recorded when it ends, and its repo is collected after.
    #[tokio::test]
    async fn a_console_records_its_origin_at_start_and_end() {
        let spawned = follow();
        let dir = tempfile::tempdir().expect("a temp dir");
        let id = console("o/r", dir.path());
        let repo = dir.path().to_string_lossy().into_owned();
        let commands: Vec<String> = wait_for(&spawned, 3)
            .await
            .into_iter()
            .map(|c| c.0)
            .collect();
        assert_eq!(
            commands,
            [
                format!(
                    "worktree origin start --repo {repo} --id console:{id} \
                     --vendor claude --owner-pid 42"
                ),
                format!("worktree origin end --repo {repo} --id console:{id} --format json"),
                "worktree gc --format json".to_owned(),
            ]
        );
        assert!(
            taken(&spawned).iter().all(|(_, cwd)| cwd == dir.path()),
            "each command runs in the console's folder"
        );
    }

    /// ADR-0100 D13: a console with no repo has no project root. A console
    /// of a repo opened after it marks the end of what the first one asked.
    #[tokio::test]
    async fn a_console_in_the_home_folder_records_nothing() {
        let spawned = follow();
        let (home, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        console("~", home.path());
        console("o/r", repo.path());
        let commands = wait_for(&spawned, 3).await;
        assert_eq!(commands.len(), 3, "{commands:?}");
        assert!(
            commands.iter().all(|(_, cwd)| cwd == repo.path()),
            "no worktree command for the console in the home folder: {commands:?}"
        );
    }
}
