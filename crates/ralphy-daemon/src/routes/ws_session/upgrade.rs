//! The open of a console channel: five shapes (reattach, watch, agent
//! launch, free-console launch, console of an engine), each local or relayed to the peer that owns
//! the repo. The open is decided first, as an [`Opened`] value; only the
//! channel turns that value into a bridge, a relay or a refusal.

use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;

use super::join::{claim_for, hold, join};
use super::refuse::{Refusal, Refuser};
use super::traffic::Tab;
use super::{dial_peer, peer_session_open, Opening, PeerDial, PeerRelay};
use super::{SessionHost, SessionLabels, SessionQuery};
use crate::peer::read_peer_store;
use crate::routes::audit_layer::{ConsoleKind, ConsoleRecord, SocketAudit};
use crate::{fleet, peer, registry, session};

/// A console open, decided, and what answering it needs on the channel.
///
/// The open payload of a `console` channel has five shapes:
///
/// - `{id}` with an optional `takeover: 1` — REATTACH to a daemon-owned
///   session. An unknown id is refused as `unknown session` and a busy one
///   (a single writer is attached and `takeover` was not set) as
///   `session busy`.
/// - `{id, watch: 1}` — REATTACH read-only (issue #334): the same replay and
///   live stream, but the writer slot is never claimed, so a busy session is
///   reachable and nobody is evicted. Only an unknown id refuses it. This is
///   what lets a second workbench see a session instead of stealing it.
/// - `{repo, agent}` with an optional `checkout` and `name` — NEW agent
///   launch. Refuses an unknown agent, an unreadable registry, or an
///   unregistered slug before anything is spawned; an unknown or malformed
///   `checkout` is refused as `unknown checkout` before anything is written
///   or spawned (ADR-0063 §3); a spawn failure is refused too.
/// - `{console: 1}` with `engine_shell` or `engine_pull` — a shell in a container, or
///   the pull of an image (ADR-0105 D15).
/// - `{console: 1}` with an optional `repo` and `command` — NEW free-console
///   launch (issue #167): the platform shell in the chosen repo's dir, or the
///   home dir when `repo` is absent. With `command`, the shell runs that
///   command instead of a prompt and the session ends when it exits (the
///   startup-command console: `htop`, `btop`…); the session's `agent` label
///   is then the command, so the workbench can tell it from a bare shell.
///
/// Either NEW launch may carry `record`, a window record id. While a live
/// session already serves that record, nothing is spawned: the channel joins
/// that session, as the writer when the slot is free or is this holder's,
/// else read-only with `watch: true` in its `session-open`.
///
/// Every refused open ends with a `channel.closed` whose reason is
/// `refused`. A NEW launch is told why first, by a `session-end` with
/// `reason: "refused"` and the reason as `message` ([`Refuser`]): a new
/// launch has no id to retry. A reattach is not, except a claim that a newer
/// attempt of the same holder superseded: on any shape it is told
/// `reason: "superseded"`, and nobody is evicted (ADR-0079 D7).
pub(super) struct Decided {
    pub(super) opened: Opened,
    pub(super) refuser: Refuser,
    pub(super) daemon_id: String,
    pub(super) tab: Tab,
    pub(super) shutdown: tokio::sync::watch::Receiver<bool>,
    /// Whether the client gets the words of an engine (ADR-0105 D17).
    pub(super) is_operator: bool,
}

impl Decided {
    /// Decide the open that `query` asks for.
    pub(super) async fn of(query: SessionQuery, host: SessionHost, who: SocketAudit) -> Decided {
        let (shutdown, is_operator) = (host.shutdown.clone(), who.is_operator());
        let open = Open::new(query, host, who);
        let refuser = Refuser::new(
            open.query.id,
            &open.daemon_id,
            &open.environment,
            open.tab.clone(),
        );
        let (daemon_id, tab) = (open.daemon_id.clone(), open.tab.clone());
        Decided {
            opened: open.decide().await,
            refuser,
            daemon_id,
            tab,
            shutdown,
            is_operator,
        }
    }
}

/// How a console open was decided, before any socket exists.
pub(crate) enum Opened {
    /// Bridge the socket to the attachment `att` of session `id`.
    Session {
        att: session::Attachment,
        id: session::SessionId,
        environment: String,
        labels: SessionLabels,
    },
    /// Relay the channel to the channel open on the peer.
    Relay(Box<PeerRelay>),
    /// Refuse the open.
    Refused(Refusal),
}

impl Opened {
    pub(super) fn from_refusal(
        (status, message): crate::routes::session_target::Refused,
    ) -> Opened {
        Self::refused(status, message)
    }

    pub(crate) fn refused(status: StatusCode, message: impl Into<String>) -> Opened {
        Opened::Refused(Refusal::refuse(status, message))
    }
}

/// One console open, read: the open payload and the values every shape
/// needs to decide the open.
pub(super) struct Open {
    pub(super) query: SessionQuery,
    pub(super) sessions: Arc<session::SessionManager>,
    pub(super) registry_path: PathBuf,
    pub(super) peers_dir: PathBuf,
    pub(super) containers: Arc<crate::containers::Containers>,
    pub(super) daemon_id: String,
    pub(super) environment: String,
    pub(super) bound_port: u16,
    pub(super) tab: Tab,
    pub(super) who: SocketAudit,
    pub(super) record: Option<String>,
    /// The session `query.id` names, when this daemon hosts it.
    pub(super) locally_owned: Option<session::SessionInfo>,
}

/// Where the repo ref of a request lives.
pub(super) enum Placement {
    Local,
    Peer {
        peer: Box<peer::PeerDescriptor>,
        slug: String,
        repo_ref: String,
    },
    UnknownDaemon(String),
}

impl Open {
    pub(super) fn new(query: SessionQuery, host: SessionHost, who: SocketAudit) -> Open {
        let SessionHost {
            peers_dir,
            identity,
            environment,
            bound_port,
            sessions,
            registry_path,
            containers,
            shutdown: _,
        } = host;
        let tab = query.tab(who.device);
        let record = query.record().map(str::to_owned);
        let daemon_id = identity
            .current()
            .map_or_default(|identity| identity.id.to_string());
        Open {
            query,
            sessions,
            registry_path,
            peers_dir,
            containers,
            daemon_id,
            environment,
            bound_port,
            tab,
            who,
            record,
            locally_owned: None,
        }
    }

    /// Decide the open: relayed, reattached, watched, joined, spawned or
    /// refused. Nothing here upgrades the socket.
    pub(super) async fn decide(mut self) -> Opened {
        if let Some(id) = self.query.id {
            return match crate::routes::session_target::resolve(
                (id, self.query.daemon.as_deref(), self.query.repo.as_deref()),
                &self.sessions,
                &self.daemon_id,
                self.peers_dir.clone(),
            )
            .await
            {
                Ok(crate::routes::session_target::Target::Local(info)) => {
                    self.locally_owned = Some(*info);
                    self.reattach(id)
                }
                Ok(crate::routes::session_target::Target::Peer(peer, repo)) => {
                    self.query.daemon = Some(peer.daemon_id.clone());
                    let slug = repo.unwrap_or_default();
                    self.relay(&peer, &slug).await
                }
                Err(refused) => Opened::from_refusal(refused),
            };
        }
        let open = match self.relay_unowned().await {
            ControlFlow::Break(opened) => return opened,
            ControlFlow::Continue(open) => open,
        };
        if open.query.console == Some(1) {
            return Box::pin(open.new_console()).await;
        }
        open.agent().await
    }

    /// Where the repo of the query lives, or `None` when it names no repo. A
    /// repo of this daemon is rewritten to its slug.
    pub(super) async fn place(&mut self) -> Option<Placement> {
        let repo_ref = self.query.repo.clone()?;
        let (descriptors, rejects) = read_peer_store(self.peers_dir.clone()).await;
        Some(
            match fleet::route(&repo_ref, &self.daemon_id, &descriptors) {
                fleet::route::Route::Local { slug } => {
                    self.query.repo = Some(slug.to_owned());
                    Placement::Local
                }
                fleet::route::Route::Peer { peer, slug } => Placement::Peer {
                    peer: Box::new(peer.clone()),
                    slug: slug.to_owned(),
                    repo_ref,
                },
                fleet::route::Route::UnknownDaemon { daemon_id } => {
                    Placement::UnknownDaemon(fleet::unknown_daemon(daemon_id, &rejects))
                }
            },
        )
    }

    /// Relay a request for a repo that lives on another daemon. Any other
    /// request goes on, with a repo of this daemon rewritten to its slug.
    async fn relay_unowned(mut self) -> ControlFlow<Opened, Open> {
        if self.query.console == Some(1) || self.locally_owned.is_some() {
            return ControlFlow::Continue(self);
        }
        match self.place().await {
            None | Some(Placement::Local) => ControlFlow::Continue(self),
            Some(Placement::Peer { peer, slug, .. }) => {
                ControlFlow::Break(self.relay(&peer, &slug).await)
            }
            Some(Placement::UnknownDaemon(why)) => {
                ControlFlow::Break(Opened::refused(StatusCode::BAD_GATEWAY, why))
            }
        }
    }

    async fn relay(self, peer: &peer::PeerDescriptor, slug: &str) -> Opened {
        let me = peer::client::SelfRef {
            port: self.bound_port,
            daemon_id: &self.daemon_id,
        };
        let forwarded = format!("{}/{slug}", peer.daemon_id);
        let wire_slug = if self.query.id.is_some() {
            &forwarded
        } else {
            slug
        };
        let fields = peer_session_open(&self.query, wire_slug);
        let opening = Opening {
            record: relayed_record(&self.query, slug, &peer.daemon_id, &self.tab),
            tab: self.tab,
            who: self.who,
        };
        let dial = PeerDial { peer, fields, me };
        dial_peer(dial, opening).await
    }

    /// Take the claim on the window record and join the live session that
    /// serves it. The claim is held until the caller drops it, which is after
    /// the spawn that does not join.
    pub(super) async fn claim_and_join(&self) -> (Option<session::RecordClaim>, Option<Opened>) {
        let claim = claim_for(&self.sessions, self.record.as_deref()).await;
        let joined = join(
            &self.sessions,
            claim.as_ref(),
            self.tab.holder.as_deref(),
            self.query.attempt,
            &self.environment,
        );
        (claim, joined)
    }

    /// The path of the registered repo `slug`. `purpose` names the launch in
    /// the log line of an unreadable registry.
    pub(super) fn registered_repo(
        &self,
        slug: &str,
        purpose: &str,
    ) -> Result<String, &'static str> {
        self.registered_project(slug, purpose).map(|(_, path)| path)
    }

    /// The project identity and the path of the registered repo `slug`.
    pub(super) fn registered_project(
        &self,
        slug: &str,
        purpose: &str,
    ) -> Result<(String, String), &'static str> {
        let store = registry::load_from(&self.registry_path).map_err(|e| {
            tracing::warn!(error = %e, "failed to load repo registry for {purpose}");
            "repo registry unreadable"
        })?;
        store
            .entry(slug)
            .map(|entry| (entry.project_identity(slug).to_owned(), entry.path.clone()))
            .ok_or("unknown repo")
    }
}

/// The audit record of a session this daemon just spawned.
pub(super) fn launch_record(
    session: session::SessionId,
    agent: &str,
    repo: Option<String>,
    peer: Option<String>,
    tab: &Tab,
) -> ConsoleRecord {
    ConsoleRecord {
        kind: ConsoleKind::Launch,
        session: Some(session),
        agent: Some(agent.to_owned()),
        repo,
        peer,
        holder: tab.holder.clone(),
    }
}

/// What a spawned session was launched for: its agent, repo and labels.
pub(super) struct Launched<'a> {
    pub(super) agent: &'a str,
    pub(super) repo: Option<String>,
    pub(super) labels: SessionLabels,
}

impl Open {
    /// Open a session this daemon just spawned for `agent`: the tab holds it,
    /// it takes the start permit, and its launch is audited.
    pub(super) fn open_spawned(
        self,
        spawned: anyhow::Result<(session::SessionId, session::Attachment)>,
        permit: session::StartPermit,
        launched: Launched<'_>,
    ) -> Opened {
        let Launched {
            agent,
            repo,
            labels,
        } = launched;
        match spawned {
            Ok((id, att)) => {
                hold(&att, self.tab.holder.as_deref(), self.query.attempt);
                if let Some(desk) = self.query.desk() {
                    self.sessions.record_desk(id, desk, self.query.name());
                }
                self.sessions.hand_start_permit(id, permit);
                let record = launch_record(id, agent, repo, None, &self.tab);
                if let Some(pull) = &self.query.engine_pull {
                    let target = (pull.engine.as_str(), pull.reference.as_str());
                    self.who.image_pull(&record, target);
                } else if self.query.engine_shell.is_some() {
                    self.who.container_shell(&record);
                } else {
                    self.who.console(&record);
                }
                Opened::Session {
                    att,
                    id,
                    environment: self.environment,
                    labels,
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, agent, "failed to spawn a session");
                Opened::refused(StatusCode::INTERNAL_SERVER_ERROR, "failed to spawn session")
            }
        }
    }
}

/// The audit record of a request relayed to the peer `peer_id`: a launch, a
/// take-over, or nothing for a plain reattach or a watch. The peer owns the id
/// of a session it launches, so a relayed launch names none.
pub(super) fn relayed_record(
    query: &SessionQuery,
    slug: &str,
    peer_id: &str,
    tab: &Tab,
) -> Option<ConsoleRecord> {
    let (kind, session, agent) = match query.id {
        Some(id) if query.takeover == Some(1) && query.watch != Some(1) => {
            (ConsoleKind::Takeover, Some(id), None)
        }
        Some(_) => return None,
        None if query.console == Some(1) => (ConsoleKind::Launch, None, Some("console".to_owned())),
        None => (ConsoleKind::Launch, None, query.agent.clone()),
    };
    Some(ConsoleRecord {
        kind,
        session,
        agent,
        repo: Some(slug.to_owned()),
        peer: Some(peer_id.to_owned()),
        holder: tab.holder.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(json: serde_json::Value) -> SessionQuery {
        serde_json::from_value(json).expect("a session query")
    }

    /// The open is decided before any socket exists: the decision is a value
    /// the handler maps, so a reattach to an id nobody hosts is the not-found
    /// refusal, with no upgrade to make it.
    #[tokio::test]
    async fn an_unknown_session_decides_not_found_without_a_socket() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_stop, shutdown) = tokio::sync::watch::channel(false);
        let host = SessionHost {
            peers_dir: dir.path().join("peers"),
            identity: crate::identity::LiveIdentity::new(None, dir.path().join("daemon.toml")),
            environment: "Linux".to_owned(),
            bound_port: 0,
            sessions: Arc::new(session::SessionManager::new()),
            registry_path: dir.path().join("repos.json"),
            containers: crate::containers::Containers::new(
                dir.path(),
                ralphy_containers::EngineSearch::default(),
            ),
            shutdown,
        };
        let who = SocketAudit::of(Arc::new(crate::audit::Audit::in_dir(None)), None);
        let opened = Open::new(query(serde_json::json!({"id": 999})), host, who)
            .decide()
            .await;
        match opened {
            Opened::Refused(Refusal::Refuse { status, message }) => {
                assert_eq!(status, StatusCode::NOT_FOUND);
                assert_eq!(message, "unknown session");
            }
            Opened::Refused(Refusal::Fail(..)) => panic!("decided a failed launch"),
            Opened::Refused(Refusal::Supersede { .. }) => panic!("decided superseded"),
            Opened::Session { .. } => panic!("decided an attached session"),
            Opened::Relay(_) => panic!("decided a peer relay"),
        }
    }

    #[test]
    fn a_relayed_request_records_a_launch_or_a_takeover_and_nothing_else() {
        let tab = Tab {
            holder: Some("tab-a".to_owned()),
            ..Tab::default()
        };
        let record = |q| relayed_record(&query(q), "owner/repo", "01PEER", &tab);

        let agent = record(serde_json::json!({"agent": "claude"})).expect("a launch");
        assert_eq!(agent.kind, ConsoleKind::Launch);
        assert_eq!(agent.agent.as_deref(), Some("claude"));
        assert_eq!(
            agent.session, None,
            "the peer owns the id of what it launches"
        );
        assert_eq!(agent.peer.as_deref(), Some("01PEER"));
        assert_eq!(agent.holder.as_deref(), Some("tab-a"));

        let console =
            record(serde_json::json!({"console": 1, "command": "htop"})).expect("a launch");
        assert_eq!(
            console.agent.as_deref(),
            Some("console"),
            "never the startup command"
        );

        let takeover = record(serde_json::json!({"id": 7, "takeover": 1})).expect("a take-over");
        assert_eq!(takeover.kind, ConsoleKind::Takeover);
        assert_eq!(takeover.session, Some(7));

        assert!(record(serde_json::json!({"id": 7})).is_none(), "a reattach");
        assert!(
            record(serde_json::json!({"id": 7, "takeover": 1, "watch": 1})).is_none(),
            "a watch"
        );
    }
}
