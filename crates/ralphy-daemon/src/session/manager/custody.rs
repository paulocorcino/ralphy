//! The custody record (ADR-0083 D6, amendment 2026-12-17): each console the
//! daemon hosts, with its root process, in `<store>/consoles/custody.json`.
//! At start the daemon ends an orphaned root that matches PID, creation time
//! and executable.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::session::{Session, SessionId, SessionInfo};

/// The identity of a console's root process. A value that cannot be read is
/// `None`, and an entry with a `None` never matches a live process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Root {
    pid: u32,
    created: Option<u64>,
    exe: Option<PathBuf>,
}

impl Root {
    /// Whether `live`, the process now at this PID, is this root: all three
    /// values are known and equal.
    fn matches(&self, live: &Root) -> bool {
        self.created.is_some() && self.exe.is_some() && self == live
    }
}

/// One console in the record. The entry stays until the operator closes the
/// console (ADR-0083 amendment 2026-11-16); `ended` says its root is gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    record: Option<String>,
    session: SessionId,
    repo: String,
    agent: String,
    kind: String,
    checkout: Option<String>,
    environment: Option<String>,
    root: Option<Root>,
    screen: bool,
    #[serde(default)]
    ended: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct File {
    version: u32,
    consoles: Vec<Entry>,
}

const VERSION: u32 = 1;

/// The custody record of one manager; with no path it keeps nothing on disk.
#[derive(Debug, Default)]
pub(super) struct Custody {
    path: Option<PathBuf>,
    consoles: Mutex<Vec<Entry>>,
}

impl Custody {
    /// The record at `path`. A file that does not parse is renamed to
    /// `custody.json.bad`, and the record starts empty.
    pub(super) fn load(path: PathBuf) -> Self {
        let consoles = read_entries(&path);
        Self {
            path: Some(path),
            consoles: Mutex::new(consoles),
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.consoles.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Add the console `info`, whose root is `root`.
    pub(super) fn record_spawn(&self, info: &SessionInfo, root: Option<Root>) {
        self.entries().push(Entry {
            record: info.record.clone(),
            session: info.id,
            repo: info.repo.clone(),
            agent: info.agent.clone(),
            kind: info.kind.clone(),
            checkout: info.checkout.clone(),
            environment: info.environment.clone(),
            root,
            screen: false,
            ended: false,
        });
        self.write();
    }

    /// Mark the console `session` ended; its entry stays.
    pub(super) fn record_end(&self, session: SessionId) {
        let mut entries = self.entries();
        let Some(entry) = entries.iter_mut().find(|e| e.session == session) else {
            return;
        };
        entry.ended = true;
        drop(entries);
        self.write();
    }

    /// Remove the console `session`: the operator closed it.
    pub(super) fn forget(&self, session: SessionId) {
        let mut entries = self.entries();
        let before = entries.len();
        entries.retain(|e| e.session != session);
        let changed = entries.len() != before;
        drop(entries);
        if changed {
            self.write();
        }
    }

    /// Write the whole record. A failure is logged: the consoles keep running.
    pub(super) fn write(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let file = File {
            version: VERSION,
            consoles: self.entries().clone(),
        };
        if let Err(error) = write_file(path, &file) {
            tracing::warn!(file = %path.display(), "the custody record was not written: {error:#}");
        }
    }

    /// The start-up pass: end each orphaned root that `live` proves is still
    /// the same process, and mark every entry ended.
    pub(super) fn end_orphans_at_start(&self, live: impl Fn(u32) -> Option<Root>) {
        end_orphans(&mut self.entries(), live);
        self.write();
    }
}

/// End the tree of each entry whose root `live` reports with the same PID,
/// creation time and executable, with one log line each; mark every entry
/// ended. Returns the roots it ended.
pub(super) fn end_orphans(entries: &mut [Entry], live: impl Fn(u32) -> Option<Root>) -> Vec<Root> {
    let mut ended = Vec::new();
    for entry in entries.iter_mut().filter(|e| !e.ended) {
        entry.ended = true;
        let Some(root) = &entry.root else { continue };
        if live(root.pid).is_some_and(|now| root.matches(&now)) {
            ralphy_proc_util::kill_tree_by_pid(root.pid);
            tracing::info!(
                pid = root.pid,
                session = entry.session,
                "ended an orphaned console left by an earlier daemon"
            );
            ended.push(root.clone());
        }
    }
    ended
}

/// The process now at `pid`, as a [`Root`]. On Unix the creation time is not
/// read, so nothing matches and the pass ends nothing.
pub(super) fn live_root(pid: u32) -> Option<Root> {
    #[cfg(windows)]
    let created = ralphy_proc_util::pid::process_created(pid);
    #[cfg(not(windows))]
    let created = None;
    Some(Root {
        pid,
        created: Some(created?),
        exe: Some(ralphy_proc_util::pid::exe_of_pid(pid)?),
    })
}

impl Session {
    /// The identity of this session's root process, read now.
    pub(super) fn root(&self) -> Option<Root> {
        let pid = self.pty.as_ref()?.process_id()?;
        Some(live_root(pid).unwrap_or(Root {
            pid,
            created: None,
            exe: ralphy_proc_util::pid::exe_of_pid(pid),
        }))
    }
}

fn read_entries(path: &Path) -> Vec<Entry> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(file = %path.display(), "the custody record is unreadable: {error}");
            return Vec::new();
        }
    };
    match serde_json::from_str::<File>(&text) {
        Ok(file) => file.consoles,
        Err(error) => {
            set_aside(path, &error);
            Vec::new()
        }
    }
}

fn set_aside(path: &Path, error: &serde_json::Error) {
    let bad = path.with_extension("json.bad");
    match std::fs::rename(path, &bad) {
        Ok(()) => tracing::warn!(
            file = %bad.display(),
            "the custody record does not parse and was set aside: {error}"
        ),
        Err(rename) => tracing::warn!(
            file = %path.display(),
            "the custody record does not parse ({error}) and was not set aside: {rename}"
        ),
    }
}

fn write_file(path: &Path, file: &File) -> anyhow::Result<()> {
    use anyhow::Context;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("creating the consoles folder")?;
    }
    let bytes = serde_json::to_vec_pretty(file).context("encoding the custody record")?;
    crate::owner_only::write_owner_only(path, &bytes)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::session::{console_spec, SessionManager};

    fn store() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let ids = dir.path().join("daemon-session-id");
        (dir, ids)
    }

    fn custody_file(ids: &Path) -> PathBuf {
        ids.with_file_name("consoles").join("custody.json")
    }

    fn read_record(ids: &Path) -> File {
        let text = std::fs::read_to_string(custody_file(ids)).expect("the record exists");
        serde_json::from_str(&text).expect("the record parses")
    }

    fn spawn(manager: &Arc<SessionManager>) -> SessionId {
        let spec = console_spec(std::env::temp_dir(), 24, 80, None);
        let (id, _att) = manager
            .spawn_attached(
                "owner/r".to_owned(),
                "claude".to_owned(),
                "console".to_owned(),
                None,
                None,
                Some("rec-1".to_owned()),
                spec,
            )
            .expect("the platform shell must spawn");
        id
    }

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_custody_record_follows_spawn_and_end() {
        let (_dir, ids) = store();
        let manager = Arc::new(SessionManager::continuing(ids.clone()));
        let id = spawn(&manager);
        let sess = Arc::clone(&manager.sessions.lock().expect("sessions")[&id]);
        let pid = sess
            .session
            .lock()
            .expect("session")
            .root()
            .expect("a root")
            .pid;
        let entry = read_record(&ids).consoles.remove(0);
        assert_eq!(
            (entry.session, entry.record.as_deref()),
            (id, Some("rec-1"))
        );
        let root = entry.root.expect("the root is kept");
        assert_eq!(root.pid, pid);
        assert!(root.exe.is_some(), "the executable is kept");
        #[cfg(windows)]
        assert_eq!(root.created, ralphy_proc_util::pid::process_created(pid));
        assert!(!entry.ended);
        // The child ends by itself: the session is not closed by the operator.
        sess.session.lock().expect("session").close();
        drop(sess);
        wait_for("the end", || manager.list().is_empty());
        let entry = read_record(&ids).consoles.remove(0);
        assert!(entry.ended, "an end marks the entry ended");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn closing_a_console_forgets_its_custody_entry() {
        let (_dir, ids) = store();
        let manager = Arc::new(SessionManager::continuing(ids.clone()));
        let id = spawn(&manager);
        assert_eq!(read_record(&ids).consoles.len(), 1);
        assert!(manager.close(id));
        wait_for("the end", || manager.list().is_empty());
        assert!(
            read_record(&ids).consoles.is_empty(),
            "close removes the entry"
        );
    }

    #[test]
    fn a_bad_custody_file_is_set_aside() {
        let (_dir, ids) = store();
        let file = custody_file(&ids);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("mkdir");
        std::fs::write(&file, b"{ not json").expect("write");
        let manager = SessionManager::continuing(ids.clone());
        assert!(manager.list().is_empty());
        let bad = std::fs::read(file.with_extension("json.bad")).expect("the bad file is kept");
        assert_eq!(bad, b"{ not json");
        assert!(
            read_record(&ids).consoles.is_empty(),
            "the record starts empty"
        );
    }

    /// A helper child this test starts: the test binary running [`a_child_that_waits`].
    fn helper_child() -> std::process::Child {
        let mut cmd = std::process::Command::new(std::env::current_exe().expect("current_exe"));
        cmd.args([
            "--exact",
            "session::manager::custody::tests::a_child_that_waits",
            "--ignored",
        ]);
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        ralphy_proc_util::own_process_group(&mut cmd);
        cmd.spawn().expect("spawn the test binary")
    }

    #[test]
    #[ignore = "run only as the helper child of the orphan tests"]
    fn a_child_that_waits() {
        std::thread::sleep(Duration::from_secs(60));
    }

    fn orphan(pid: u32, created: u64) -> Entry {
        Entry {
            record: Some("rec-1".to_owned()),
            session: 7,
            repo: "owner/r".to_owned(),
            agent: "claude".to_owned(),
            kind: "agent".to_owned(),
            checkout: None,
            environment: None,
            root: Some(Root {
                pid,
                created: Some(created),
                exe: Some(PathBuf::from("helper.exe")),
            }),
            screen: false,
            ended: false,
        }
    }

    fn live_as(created: u64) -> impl Fn(u32) -> Option<Root> {
        move |pid| Some(orphan(pid, created).root.expect("a root"))
    }

    fn exited(child: &mut std::process::Child) -> bool {
        child.try_wait().expect("poll the child").is_some()
    }

    #[test]
    fn a_matching_orphan_is_ended_at_start() {
        let mut child = helper_child();
        let mut entries = vec![orphan(child.id(), 42)];
        let ended = end_orphans(&mut entries, live_as(42));
        assert_eq!(
            ended.iter().map(|r| r.pid).collect::<Vec<_>>(),
            [child.id()]
        );
        wait_for("the orphan to end", || exited(&mut child));
        assert!(entries[0].ended);
    }

    #[test]
    fn a_reused_pid_is_not_touched() {
        let mut child = helper_child();
        let mut entries = vec![orphan(child.id(), 42)];
        let ended = end_orphans(&mut entries, live_as(43));
        std::thread::sleep(Duration::from_millis(300));
        let alive = !exited(&mut child);
        child.kill().expect("end the helper child");
        child.wait().expect("reap the helper child");
        assert!(
            ended.is_empty() && alive,
            "a process with another creation time was ended"
        );
    }
}
