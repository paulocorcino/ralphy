//! The observe-only survey (ADR-0083 D17): while the operator turns it on,
//! one line a minute per console in `<store>/console-survey/<date>.jsonl`.
//! The keys of a line are a persisted format that a later plan reads.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use jiff::civil::Date;

use super::{Metrics, Observer, ObserverGuard};
use crate::session::{SessionId, SessionInfo, SessionManager};

/// How often a line is written for each console.
const EVERY: Duration = Duration::from_secs(60);
/// A survey file whose date is more than this many days ago is deleted.
const KEPT_DAYS: i64 = 30;
/// The folder of the survey files, in the daemon's store.
pub(crate) const DIR: &str = "console-survey";
/// The setting: `survey` in the `[consoles]` table of `daemon.toml`.
const TABLE: &str = "consoles";
const KEY: &str = "survey";

/// Whether the operator turned the survey on. Absent, or a file that cannot
/// be read, is off; the log line holds no content of the file.
pub(crate) fn enabled(store: &Path) -> bool {
    let Ok(table) = crate::identity::load_table(&store.join("daemon.toml")) else {
        tracing::warn!("daemon.toml could not be read: the console survey stays off");
        return false;
    };
    table
        .as_ref()
        .and_then(|t| t.get(TABLE))
        .and_then(|consoles| consoles.get(KEY))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}

/// Stores the setting, keeping every other key of the file.
pub(crate) fn set_enabled(store: &Path, on: bool) -> Result<()> {
    let path = store.join("daemon.toml");
    let consoles = crate::identity::load_table(&path)?.and_then(|mut t| t.remove(TABLE));
    let mut consoles = match consoles {
        Some(toml::Value::Table(table)) => table,
        _ => toml::Table::new(),
    };
    consoles.insert(KEY.to_owned(), toml::Value::Boolean(on));
    crate::listen::store_key(&path, TABLE, toml::Value::Table(consoles))
}

/// Starts the survey of `sessions` when the setting of `store` is on.
pub(crate) fn resume(sessions: &Arc<SessionManager>, store: &Path) {
    if enabled(store) {
        sessions.survey().start(sessions, store);
    }
}

/// The survey of one daemon: on while it holds a running writer.
#[derive(Default)]
pub(crate) struct Survey {
    running: Mutex<Option<Running>>,
}

/// The observer that keeps the totals sampled, and the task that writes.
struct Running {
    _observer: ObserverGuard,
    writer: Option<tokio::task::AbortHandle>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take() {
            writer.abort();
        }
    }
}

impl Survey {
    pub(crate) fn is_on(&self) -> bool {
        self.lock().is_some()
    }

    /// Starts to write the lines of `sessions` into the store `store`. A
    /// survey that runs goes on as it is.
    pub(crate) fn start(&self, sessions: &Arc<SessionManager>, store: &Path) {
        let mut running = self.lock();
        if running.is_some() {
            return;
        }
        let observer = sessions.registry().observe(Observer {
            every: EVERY,
            metrics: Metrics {
                totals: true,
                per_process: false,
            },
        });
        let writer = spawn_writer(Arc::downgrade(sessions), store.join(DIR));
        *running = Some(Running {
            _observer: observer,
            writer,
        });
    }

    pub(crate) fn stop(&self) {
        let running = self.lock().take();
        drop(running);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn spawn_writer(sessions: Weak<SessionManager>, dir: PathBuf) -> Option<tokio::task::AbortHandle> {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        tracing::warn!("no runtime: the console survey writes nothing");
        return None;
    };
    let task = runtime.spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut pruned_on = None;
        loop {
            tick.tick().await;
            let Some(sessions) = sessions.upgrade() else {
                return;
            };
            let at = now();
            let today = day_of(at).ok();
            let prune = today.is_some() && today != pruned_on;
            pruned_on = today;
            let dir = dir.clone();
            let written = tokio::task::spawn_blocking(move || minute(&sessions, &dir, at, prune));
            log_failure(written.await);
        }
    });
    Some(task.abort_handle())
}

fn log_failure(written: Result<Result<()>, tokio::task::JoinError>) {
    let failure = match written {
        Ok(Ok(())) => return,
        Ok(Err(e)) => format!("{e:#}"),
        Err(e) => e.to_string(),
    };
    tracing::warn!(error = failure, "the console survey wrote no line");
}

/// Writes the lines of one minute, after the old files once a day.
fn minute(sessions: &SessionManager, dir: &Path, at: u64, prune: bool) -> Result<()> {
    crate::owner_only::create_owner_only_dir(dir)?;
    let today = day_of(at)?;
    if prune {
        delete_old(dir, today)?;
    }
    let registry = sessions.registry();
    let mut text = String::new();
    for info in sessions.list() {
        if let Some(line) = Line::of(&info, registry.io_bytes(info.id), at) {
            text.push_str(&serde_json::to_string(&line).context("writing a survey line")?);
            text.push('\n');
        }
    }
    if text.is_empty() {
        return Ok(());
    }
    let file = dir.join(format!("{today}.jsonl"));
    crate::owner_only::append_owner_only(&file, text.as_bytes())
}

/// Deletes each survey file of `dir` whose date is more than [`KEPT_DAYS`]
/// days before `today`. A file with another name stays.
fn delete_old(dir: &Path, today: Date) -> Result<()> {
    let oldest = today
        .checked_sub(jiff::Span::new().days(KEPT_DAYS))
        .context("the oldest day of the survey")?;
    let entries = std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
    for entry in entries {
        let path = entry.context("reading the survey folder")?.path();
        let date = path
            .file_name()
            .and_then(|name| name.to_str()?.strip_suffix(".jsonl"))
            .and_then(|stem| stem.parse::<Date>().ok());
        if date.is_some_and(|date| date < oldest) {
            std::fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))?;
        }
    }
    Ok(())
}

/// The day of `at`, Unix seconds, in UTC.
fn day_of(at: u64) -> Result<Date> {
    let seconds = i64::try_from(at).context("the time of a survey line")?;
    let stamp = jiff::Timestamp::from_second(seconds).context("the time of a survey line")?;
    Ok(jiff::tz::Offset::UTC.to_datetime(stamp).date())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// One line of the survey: one console at one minute. A number is bytes,
/// milliseconds or seconds; `null` is unknown.
#[derive(Debug, serde::Serialize)]
struct Line {
    at: u64,
    console: SessionId,
    agent: String,
    kind: String,
    mode: &'static str,
    count: u32,
    work: Option<u32>,
    memory: Option<u64>,
    commit: Option<u64>,
    cpu_ms: Option<u64>,
    io_bytes: Option<u64>,
    state: Option<String>,
    idle_s: Option<u64>,
}

impl Line {
    /// The line of console `info` at `at`; `None` for a console with no container.
    fn of(info: &SessionInfo, io_bytes: Option<u64>, at: u64) -> Option<Line> {
        let processes = info.processes.as_ref()?;
        Some(Line {
            at,
            console: info.id,
            agent: info.agent.clone(),
            kind: info.kind.clone(),
            mode: processes.mode.as_wire(),
            count: processes.count,
            work: processes.work,
            memory: processes.memory,
            commit: processes.commit,
            cpu_ms: processes.cpu_ms,
            io_bytes,
            state: info.agent_state.as_ref().and_then(|s| s.state.clone()),
            idle_s: processes.last_activity.map(|last| at.saturating_sub(last)),
        })
    }
}

#[cfg(test)]
mod tests {
    use ralphy_proc_util::container::ContainerMode;

    use super::*;
    use crate::process_registry::ProcessSummary;

    #[tokio::test]
    async fn the_survey_holds_an_observer_while_on() {
        let store = tempfile::tempdir().expect("a temporary store");
        let sessions = Arc::new(SessionManager::new());
        let sampled = || {
            let observers = sessions.registry().observers.get();
            observers.and_then(|o| o.running())
        };
        sessions.survey().start(&sessions, store.path());
        assert!(sessions.survey().is_on());
        assert_eq!(sampled().map(|plan| plan.metrics.totals), Some(true));
        sessions.survey().stop();
        assert!(!sessions.survey().is_on());
        assert_eq!(sampled(), None);
    }

    #[test]
    fn a_survey_line_has_its_keys() {
        let info = SessionInfo {
            id: 7,
            repo: "owner/repo".to_owned(),
            agent: "claude".to_owned(),
            kind: "agent".to_owned(),
            started_at: 1,
            environment: None,
            name: None,
            checkout: None,
            record: None,
            agent_state: None,
            processes: Some(ProcessSummary::unsampled(ContainerMode::Job, 2, 1)),
            deactivation: None,
        };
        let line = Line::of(&info, None, 100).expect("a console with a container has a line");
        let value = serde_json::to_value(&line).expect("a line is JSON");
        let keys: Vec<&str> = value
            .as_object()
            .expect("a line is an object")
            .keys()
            .map(String::as_str)
            .collect();
        let mut want = [
            "at", "console", "agent", "kind", "mode", "count", "work", "memory", "commit",
            "cpu_ms", "io_bytes", "state", "idle_s",
        ];
        want.sort_unstable();
        let mut keys = keys;
        keys.sort_unstable();
        assert_eq!(keys, want);
    }

    #[test]
    fn old_survey_files_are_deleted() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let today: Date = "2026-12-18".parse().expect("a date");
        // 2026-11-17 is 31 days before today, 2026-11-18 is 30.
        let names = [
            "2026-11-17.jsonl",
            "2026-11-18.jsonl",
            "2026-12-17.jsonl",
            "notes.txt",
        ];
        for name in names {
            std::fs::write(dir.path().join(name), "{}\n").expect("a file");
        }
        delete_old(dir.path(), today).expect("the old files are deleted");
        let mut left: Vec<String> = std::fs::read_dir(dir.path())
            .expect("the folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        left.sort();
        assert_eq!(left, ["2026-11-18.jsonl", "2026-12-17.jsonl", "notes.txt"]);
    }
}
