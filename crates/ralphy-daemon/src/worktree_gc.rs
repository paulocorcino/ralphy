//! The daemon's part of the Agent worktree collector (ADR-0100 D5, D10): it
//! runs `ralphy worktree gc` once for each reachable registered repo when the
//! daemon starts, and lets the consoles record their trees
//! (`session::manager::worktree_origin`). The daemon runs no git itself
//! (ADR-0069): each step is a `ralphy` child, and its JSON fills the notices
//! of the attention list (`crate::worktree_notices`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use tokio::sync::Semaphore;

use crate::dispatch::{self, Collected, Spawner};
use crate::registry;
use crate::worktree_notices::NOTICES;

/// The worktree children that may run at once. They are background work, so
/// they take slots of their own and never wait in front of a browser's read.
const UPKEEP_CHILDREN: usize = 2;

static UPKEEP_SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(UPKEEP_CHILDREN)));

/// How long one worktree child may wait for a slot and run before its output
/// is given up. The child is not stopped.
const UPKEEP_DEADLINE: Duration = Duration::from_secs(300);

/// The runner of this daemon, set once by [`start`]. Without it no console
/// records its trees: a daemon built by a test spawns nothing it did not ask for.
static RUNNER: OnceLock<Runner> = OnceLock::new();

/// What runs a worktree child: the spawner, the `ralphy` program, and the
/// process that holds a console's origin open.
pub(crate) struct Runner {
    pub(crate) spawner: Arc<dyn Spawner>,
    pub(crate) exe: OsString,
    /// The daemon's pid: an origin ends when the daemon ends.
    pub(crate) owner_pid: u32,
}

impl Runner {
    /// `ralphy <argv>` in `cwd`: its standard output when it exits 0. Any
    /// other end is logged and gives `None`.
    pub(crate) async fn stdout(&self, argv: Vec<String>, cwd: PathBuf) -> Option<Vec<u8>> {
        let command = argv.join(" ");
        let slots = Arc::clone(&UPKEEP_SLOTS);
        let spawner = Arc::clone(&self.spawner);
        let exe = self.exe.clone();
        let collected =
            dispatch::collect_within(spawner, exe, argv, cwd, None, slots, UPKEEP_DEADLINE).await;
        let why = match collected {
            Collected::Done(Some(0), output) => return Some(output.stdout),
            Collected::Done(code, output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                format!("exit code {code:?}: {stderr}")
            }
            Collected::Failed(e) => format!("{e:#}"),
            Collected::StillRunning => "it still runs past its deadline".to_owned(),
            Collected::NoSlot => "no slot was free before its deadline".to_owned(),
        };
        tracing::warn!(command, why, "a worktree command of the daemon failed");
        None
    }

    /// Collect the finished Agent worktrees of the repo at `path`, registered
    /// as `repo`, and note the trees the collector kept.
    pub(crate) async fn collect(&self, repo: &str, path: &Path) {
        let argv = ["worktree", "gc", "--format", "json"].map(str::to_owned);
        if let Some(stdout) = self.stdout(argv.to_vec(), path.to_path_buf()).await {
            NOTICES.collected(repo, &stdout);
        }
    }
}

/// The runner [`start`] set, if any.
pub(crate) fn runner() -> Option<&'static Runner> {
    RUNNER.get()
}

/// Follow the consoles with `runner`, as [`start`] does with the real one.
#[cfg(test)]
pub(crate) fn follow_with(runner: Runner) {
    assert!(RUNNER.set(runner).is_ok(), "one runner per test process");
}

/// Start the daemon's worktree upkeep: from now on each console of a repo
/// records the trees it makes, and each reachable repo of the registry at
/// `registry_path` is collected once, on a task of its own.
pub fn start(registry_path: PathBuf) {
    let runner = RUNNER.get_or_init(|| Runner {
        spawner: Arc::new(dispatch::ProcessSpawner),
        exe: dispatch::ralphy_exe(),
        owner_pid: std::process::id(),
    });
    tokio::spawn(collect_registered(runner, registry_path));
}

/// Collect each reachable repo of the registry at `registry_path`, one after
/// the other. A repo whose folder is not there is skipped (ADR-0100 D10).
pub(crate) async fn collect_registered(runner: &Runner, registry_path: PathBuf) {
    let read = tokio::task::spawn_blocking(move || reachable_repos(&registry_path)).await;
    let repos = match read {
        Ok(Ok(repos)) => repos,
        Ok(Err(e)) => {
            tracing::warn!(error = %format!("{e:#}"), "the worktree collector read no registry");
            return;
        }
        Err(e) => {
            tracing::warn!(error = %e, "the worktree collector's registry read did not end");
            return;
        }
    };
    for (slug, path) in repos {
        runner.collect(&slug, &path).await;
    }
}

/// The registered repos whose folder is there: slug and path.
fn reachable_repos(registry_path: &Path) -> anyhow::Result<Vec<(String, PathBuf)>> {
    let store = registry::load_from(registry_path)?;
    Ok(store
        .repos
        .into_iter()
        .filter(|(_, entry)| entry.reachable())
        .map(|(slug, entry)| (slug, PathBuf::from(entry.path)))
        .collect())
}

/// A spawner that records each command and answers with fixed output, for
/// the tests of the worktree upkeep.
#[cfg(test)]
pub(crate) mod fake {
    use std::ffi::OsStr;
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, PoisonError};

    use crate::dispatch::{Child, Spawner};

    /// The commands spawned so far: argv joined by spaces, and the cwd.
    pub(crate) type Spawned = Arc<Mutex<Vec<(String, PathBuf)>>>;

    pub(crate) struct FakeSpawner {
        pub(crate) spawned: Spawned,
        /// The stdout of a command, chosen by its argv.
        pub(crate) stdout: fn(&str) -> &'static str,
    }

    struct FakeChild(Option<Vec<u8>>);

    impl Child for FakeChild {
        fn pid(&self) -> Option<u32> {
            None
        }
        fn wait(&mut self) -> anyhow::Result<Option<i32>> {
            Ok(Some(0))
        }
        fn take_output(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
            let bytes = self.0.take()?;
            Some(Box::new(Cursor::new(bytes)))
        }
    }

    impl Spawner for FakeSpawner {
        fn spawn(
            &self,
            _program: &OsStr,
            args: &[&str],
            cwd: &Path,
            _daemon_id: Option<&str>,
        ) -> anyhow::Result<Box<dyn Child>> {
            let command = args.join(" ");
            let out = (self.stdout)(&command).as_bytes().to_vec();
            self.spawned
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((command, cwd.to_path_buf()));
            Ok(Box::new(FakeChild(Some(out))))
        }
    }

    /// The commands spawned so far.
    pub(crate) fn taken(spawned: &Spawned) -> Vec<(String, PathBuf)> {
        spawned
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{taken, FakeSpawner, Spawned};
    use super::*;

    /// ADR-0100 D10: the collector runs once per registered repo when the
    /// daemon starts; a repo whose folder is not there is skipped.
    #[tokio::test]
    async fn daemon_start_collects_each_reachable_registered_repo() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (one, two) = (dir.path().join("one"), dir.path().join("two"));
        std::fs::create_dir_all(&one).expect("the first repo");
        std::fs::create_dir_all(&two).expect("the second repo");
        let mut store = registry::RegistryStore::default();
        store.upsert("o/one", &one.to_string_lossy());
        store.upsert("o/two", &two.to_string_lossy());
        store.upsert("o/gone", &dir.path().join("gone").to_string_lossy());
        let registry_path = dir.path().join("repos.toml");
        registry::save_to(&store, &registry_path).expect("the registry is written");
        let spawned = Spawned::default();
        let runner = Runner {
            spawner: Arc::new(FakeSpawner {
                spawned: Arc::clone(&spawned),
                stdout: |_| r#"{"kept":[]}"#,
            }),
            exe: OsString::from("ralphy"),
            owner_pid: 1,
        };

        collect_registered(&runner, registry_path).await;

        let gc = "worktree gc --format json".to_owned();
        assert_eq!(taken(&spawned), vec![(gc.clone(), one), (gc, two)]);
    }
}
