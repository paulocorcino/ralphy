//! The start pass of Always on consoles (ADR-0083 D10, D13): after a daemon
//! start, the daemon starts each one by itself, through the start queue, with
//! no page open.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::refuse::Refusal;
use super::upgrade::{Open, Opened};
use super::{SessionHost, SessionQuery};
use crate::audit::Audit;
use crate::desk::{self, DeskRecord, DeskStore};
use crate::routes::audit_layer::SocketAudit;
use crate::routes::{blocking_read, RouterShared};
use crate::session;
use crate::wording::failure_message;

/// The Always on agent consoles of this daemon (`me`). A record with no daemon
/// id is this daemon's. A free console is never Always on: a mark that an
/// older build wrote on one starts nothing.
pub(super) fn always_on_agents<'a>(desk: &'a DeskStore, me: Option<&str>) -> Vec<&'a DeskRecord> {
    desk.windows
        .iter()
        .filter(|record| record.always_on && record.kind == "agent" && is_local(record, me))
        .collect()
}

fn is_served(record: &DeskRecord, live: &[session::SessionInfo]) -> bool {
    live.iter().any(|s| s.record.as_deref() == Some(&record.id))
}

pub(super) fn is_local(record: &DeskRecord, me: Option<&str>) -> bool {
    record.daemon_id.as_deref().is_none_or(|id| Some(id) == me)
}

/// The launch a desk record asks for: the same request the page relaunches it
/// with. A repo of `~` is the home folder, so no repo.
pub(super) fn query_for(record: &DeskRecord) -> SessionQuery {
    let repo = Some(record.repo.clone()).filter(|r| !r.is_empty() && r != "~");
    let base = SessionQuery {
        repo,
        record: Some(record.id.clone()),
        background: true,
        ..SessionQuery::default()
    };
    if record.kind == "agent" {
        return SessionQuery {
            agent: Some(record.agent.clone()),
            checkout: record.checkout.clone(),
            name: record.console_name.clone(),
            ..base
        };
    }
    let command = Some(record.agent.clone()).filter(|a| !a.is_empty() && a != "console");
    SessionQuery {
        console: Some(1),
        command,
        ..base
    }
}

/// What one start pass reads: the desk file and the sessions it starts in.
pub(super) struct StartPass {
    desk_path: PathBuf,
    host: SessionHost,
    audit: Arc<Audit>,
}

impl StartPass {
    /// Start each Always on record that no live session serves.
    pub(super) async fn run(&self) {
        let path = self.desk_path.clone();
        let desk = match blocking_read(move || desk::load_from(&path)).await {
            Some(Ok(desk)) => desk,
            Some(Err(error)) => {
                tracing::warn!(error = %format!("{error:#}"), "always on: desk unreadable");
                return;
            }
            None => return,
        };
        let me = self.host.identity.current().map(|i| i.id.to_string());
        self.start_all(&always_on_agents(&desk, me.as_deref()))
            .await;
    }

    /// Start each of `records` that no live session serves.
    async fn start_all(&self, records: &[&DeskRecord]) {
        let live = self.host.sessions.list();
        for record in records.iter().filter(|r| !is_served(r, &live)) {
            self.start(record).await;
        }
    }

    /// Launch one record as a background start. The attachment is dropped:
    /// no page holds the session.
    async fn start(&self, record: &DeskRecord) {
        let who = SocketAudit::of(Arc::clone(&self.audit), None);
        let open = Open::new(query_for(record), self.host.clone(), who);
        let why = match open.decide().await {
            Opened::Session { .. } => return,
            Opened::Refused(Refusal::Refuse { message, .. }) => message,
            Opened::Refused(Refusal::Fail(failure, _)) => failure_message(&failure),
            Opened::Refused(Refusal::Supersede { .. }) => "superseded".to_owned(),
            Opened::Relay(_) => "the console lives on another daemon".to_owned(),
        };
        tracing::warn!(record = %record.id, reason = %why, "an Always on console did not start");
    }
}

/// Run the start pass once, in the background, for the router of `shared`.
/// A router with no store folder has no desk of its own, and starts nothing.
pub(crate) fn spawn_start_always_on(shared: &RouterShared) {
    if !has_store(&shared.desk_path) {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let pass = StartPass {
        desk_path: shared.desk_path.clone(),
        host: SessionHost::of(shared),
        audit: Arc::clone(&shared.audit),
    };
    runtime.spawn(async move { pass.run().await });
}

fn has_store(desk_path: &Path) -> bool {
    desk_path
        .parent()
        .is_some_and(|dir| !dir.as_os_str().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A free console: a start pass runs it with the platform's shell, so no
    /// vendor CLI is needed.
    fn window(id: &str, repo: &str) -> DeskRecord {
        DeskRecord {
            id: id.to_owned(),
            repo: repo.to_owned(),
            agent: "console".to_owned(),
            kind: "console".to_owned(),
            ..DeskRecord::default()
        }
    }

    fn agent(id: &str, always_on: bool, daemon_id: Option<&str>) -> DeskRecord {
        DeskRecord {
            agent: "claude".to_owned(),
            kind: "agent".to_owned(),
            always_on,
            daemon_id: daemon_id.map(str::to_owned),
            ..window(id, "owner/r")
        }
    }

    /// A start pass with its files in `dir`.
    fn pass_in(dir: &Path) -> StartPass {
        let (_stop, shutdown) = tokio::sync::watch::channel(false);
        StartPass {
            desk_path: dir.join("desk.toml"),
            host: SessionHost {
                peers_dir: dir.join("peers"),
                identity: crate::identity::LiveIdentity::new(None, dir.join("daemon.toml")),
                environment: "Test".to_owned(),
                bound_port: 0,
                sessions: Arc::new(session::SessionManager::new()),
                registry_path: dir.join("repos.toml"),
                containers: crate::containers::Containers::new(
                    dir,
                    ralphy_containers::EngineSearch::default(),
                ),
                shutdown,
            },
            audit: Arc::new(Audit::in_dir(None)),
        }
    }

    /// The live records of `sessions`, after the test ends each session.
    fn records_then_close(sessions: &session::SessionManager) -> Vec<String> {
        let list = sessions.list();
        for s in &list {
            sessions.close(s.id);
        }
        list.into_iter().filter_map(|s| s.record).collect()
    }

    #[test]
    fn only_the_always_on_agents_of_this_daemon_start() {
        let mut shell = window("shell", "~");
        shell.always_on = true;
        let desk = DeskStore {
            windows: vec![
                agent("no-daemon", true, None),
                agent("mine", true, Some("01ME")),
                agent("off", false, None),
                agent("peer", true, Some("01PEER")),
                shell,
            ],
            ..DeskStore::default()
        };
        let picked = always_on_agents(&desk, Some("01ME"));
        let ids: Vec<&str> = picked.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["no-daemon", "mine"]);
    }

    #[tokio::test]
    async fn the_start_pass_starts_each_record_once() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let pass = pass_in(dir.path());
        let home = window("w1", "~");
        pass.start_all(&[&home]).await;
        pass.start_all(&[&home]).await;
        assert_eq!(records_then_close(&pass.host.sessions), ["w1"]);
    }

    #[tokio::test]
    async fn a_record_whose_repo_is_gone_is_skipped() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let pass = pass_in(dir.path());
        let (gone, home) = (window("gone", "owner/gone"), window("home", "~"));
        pass.start_all(&[&gone, &home]).await;
        assert_eq!(records_then_close(&pass.host.sessions), ["home"]);
    }
}
