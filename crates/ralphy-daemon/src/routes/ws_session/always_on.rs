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

/// The ids of the Always on records that start here and that no session in
/// `live` serves: the records of this daemon (`me`), and the free consoles of
/// a WSL peer in `wsl_peers`, which run here through `wsl.exe`. A record with
/// no daemon id is this daemon's.
pub(super) fn starts(
    desk: &DeskStore,
    live: &[session::SessionInfo],
    me: Option<&str>,
    wsl_peers: &[String],
) -> Vec<String> {
    desk.windows
        .iter()
        .filter(|record| record.always_on)
        .filter(|record| is_local(record, me) || is_wsl_console(record, wsl_peers))
        .filter(|record| !live.iter().any(|s| s.record.as_deref() == Some(&record.id)))
        .map(|record| record.id.clone())
        .collect()
}

pub(super) fn is_local(record: &DeskRecord, me: Option<&str>) -> bool {
    record.daemon_id.as_deref().is_none_or(|id| Some(id) == me)
}

fn is_wsl_console(record: &DeskRecord, wsl_peers: &[String]) -> bool {
    record.kind != "agent"
        && record
            .daemon_id
            .as_ref()
            .is_some_and(|id| wsl_peers.contains(id))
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
        let live = self.host.sessions.list();
        let (peers, _) = crate::peer::read_peer_store(self.host.peers_dir.clone()).await;
        let wsl_peers: Vec<String> = peers
            .into_iter()
            .filter(|p| p.nudge.is_some())
            .map(|p| p.daemon_id)
            .collect();
        for id in starts(&desk, &live, me.as_deref(), &wsl_peers) {
            if let Some(record) = desk.windows.iter().find(|r| r.id == id) {
                self.start(record).await;
            }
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
    use std::time::{Duration, Instant};

    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;

    fn window(id: &str, repo: &str, always_on: bool, daemon_id: Option<&str>) -> DeskRecord {
        DeskRecord {
            id: id.to_owned(),
            repo: repo.to_owned(),
            agent: "console".to_owned(),
            kind: "console".to_owned(),
            always_on,
            daemon_id: daemon_id.map(str::to_owned),
            ..DeskRecord::default()
        }
    }

    fn live(record: &str) -> session::SessionInfo {
        session::SessionInfo {
            id: 1,
            repo: "~".to_owned(),
            agent: "console".to_owned(),
            kind: "console".to_owned(),
            started_at: 0,
            environment: None,
            name: None,
            checkout: None,
            record: Some(record.to_owned()),
            agent_state: None,
            processes: None,
            deactivation: None,
        }
    }

    /// A desk of `windows` in `dir`, and a start pass over it.
    fn pass_over(dir: &Path, windows: Vec<DeskRecord>) -> StartPass {
        let desk_path = dir.join("desk.toml");
        let store = DeskStore {
            windows,
            ..DeskStore::default()
        };
        desk::save_to(&store, &desk_path).expect("a desk file");
        let (_stop, shutdown) = tokio::sync::watch::channel(false);
        StartPass {
            desk_path,
            host: SessionHost {
                peers_dir: dir.join("peers"),
                identity: crate::identity::LiveIdentity::new(None, dir.join("daemon.toml")),
                environment: "Test".to_owned(),
                bound_port: 0,
                sessions: Arc::new(session::SessionManager::new()),
                registry_path: dir.join("repos.toml"),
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
    fn the_start_pass_picks_local_always_on_records() {
        let desk = DeskStore {
            windows: vec![
                window("plain", "~", true, None),
                window("mine", "~", true, Some("01ME")),
                window("served", "~", true, None),
                window("off", "~", false, None),
                window("peer", "~", true, Some("01PEER")),
            ],
            ..DeskStore::default()
        };
        assert_eq!(
            starts(&desk, &[live("served")], Some("01ME"), &[]),
            vec!["plain".to_owned(), "mine".to_owned()]
        );
    }

    #[test]
    fn the_start_pass_picks_the_free_consoles_of_a_wsl_peer() {
        let mut agent = window("wsl-agent", "01WSL/o/r", true, Some("01WSL"));
        agent.kind = "agent".to_owned();
        let desk = DeskStore {
            windows: vec![
                window("wsl-shell", "01WSL/o/r", true, Some("01WSL")),
                agent,
                window("remote-shell", "01FAR/o/r", true, Some("01FAR")),
            ],
            ..DeskStore::default()
        };
        assert_eq!(
            starts(&desk, &[], Some("01ME"), &["01WSL".to_owned()]),
            vec!["wsl-shell".to_owned()]
        );
    }

    #[tokio::test]
    async fn the_start_pass_starts_each_record_once() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let pass = pass_over(dir.path(), vec![window("w1", "~", true, None)]);
        pass.run().await;
        pass.run().await;
        assert_eq!(
            records_then_close(&pass.host.sessions),
            vec!["w1".to_owned()]
        );
    }

    #[tokio::test]
    async fn a_record_whose_repo_is_gone_is_skipped() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let pass = pass_over(
            dir.path(),
            vec![
                window("gone", "owner/gone", true, None),
                window("home", "~", true, None),
            ],
        );
        pass.run().await;
        assert_eq!(
            records_then_close(&pass.host.sessions),
            vec!["home".to_owned()]
        );
    }

    async fn local_sessions(app: &axum::Router) -> String {
        let request = Request::builder()
            .uri("/api/sessions?local=1")
            .body(Body::empty())
            .expect("a request");
        let res = app.clone().oneshot(request).await.expect("a reply");
        let bytes = res.into_body().collect().await.expect("a body").to_bytes();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[tokio::test]
    async fn an_always_on_console_runs_with_no_page() {
        let dir = tempfile::tempdir().expect("a temp dir");
        drop(pass_over(
            dir.path(),
            vec![window("w-always", "~", true, None)],
        ));
        let (_stop, shutdown) = tokio::sync::watch::channel(false);
        let app = crate::router(
            None,
            dir.path().join("repos.toml"),
            dir.path().join("usage"),
            crate::StorePaths::default(),
            Instant::now(),
            shutdown,
            crate::auth::AuthState::localhost(),
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        let rows = loop {
            let body = local_sessions(&app).await;
            let rows: Vec<serde_json::Value> = serde_json::from_str(&body).expect("a list");
            if !rows.is_empty() || Instant::now() > deadline {
                break rows;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        for row in &rows {
            let close = Request::post(format!("/api/sessions/close?id={}", row["id"]))
                .body(Body::empty())
                .expect("a request");
            drop(app.clone().oneshot(close).await.expect("a reply"));
        }
        let records: Vec<&serde_json::Value> = rows.iter().map(|r| &r["record"]).collect();
        assert_eq!(
            records,
            vec!["w-always"],
            "one live session, started with no page"
        );
    }
}
