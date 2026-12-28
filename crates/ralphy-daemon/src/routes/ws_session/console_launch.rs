//! The free-console launch of a console open (`console: 1`): relayed to a peer,
//! joined to the live session of its window record, or spawned here. A shell in a
//! container (ADR-0105 D15) is spawned here, or relayed to the peer of its engine.

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;
use ralphy_containers::TunnelCommand;

use super::peer_console::PeerConsole;
use super::refuse::Refusal;
use super::upgrade::{Launched, Open, Opened, Placement};
use super::{EngineShell, SessionLabels};
use crate::containers::{EngineKey, NoShell, NotDone, ObjectId, Why};
use crate::routes::not_done_failure;
use crate::session::{self, Attachment, SessionId, SessionSpec};
use crate::DaemonFailure;

impl Open {
    /// A new console: of an engine, or a free one.
    pub(super) async fn new_console(mut self) -> Opened {
        if let Some(asked) = self.query.engine_shell.take() {
            return self.container_shell(asked).await;
        }
        if let Some(asked) = self.query.engine_pull.take() {
            return self.image_pull(asked).await;
        }
        self.console().await
    }

    async fn console(mut self) -> Opened {
        let command = self
            .query
            .command
            .as_deref()
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .map(str::to_owned);
        // The label the session list and the desk record carry: the command
        // for a startup-command console, `console` for the bare shell.
        let agent_label = command.clone().unwrap_or_else(|| "console".to_owned());
        match self.place().await {
            None | Some(Placement::Local) => self.spawn_console(command, agent_label).await,
            Some(Placement::Peer {
                peer,
                slug,
                repo_ref,
            }) => {
                PeerConsole {
                    sessions: self.sessions,
                    query: &self.query,
                    peer: &peer,
                    slug: &slug,
                    repo_ref: &repo_ref,
                    command,
                    agent_label,
                    daemon_id: self.daemon_id,
                    environment: self.environment,
                    bound_port: self.bound_port,
                    tab: self.tab,
                    who: self.who,
                    record: self.record,
                }
                .launch()
                .await
            }
            Some(Placement::UnknownDaemon(why)) => Opened::refused(StatusCode::BAD_GATEWAY, why),
        }
    }

    async fn spawn_console(self, command: Option<String>, agent_label: String) -> Opened {
        let repo_path = match self.query.repo.as_deref() {
            Some(slug) => match self.registered_repo(slug, "a console session") {
                Ok(path) => Some(PathBuf::from(path)),
                Err(why) => return Opened::refused(StatusCode::BAD_REQUEST, why),
            },
            None => None,
        };
        let cwd = session::console_cwd(repo_path);
        let spec = session::console_spec(cwd, 24, 80, command.as_deref());
        let repo_label = self.query.repo.clone().unwrap_or_else(|| "~".to_owned());
        let (_claim, joined) = self.claim_and_join().await;
        if let Some(joined) = joined {
            return joined;
        }
        let permit = self.sessions.admit(self.query.start_priority()).await;
        let spawned = self.sessions.spawn_attached(
            repo_label,
            agent_label,
            "console".to_owned(),
            None,
            None,
            self.record.clone(),
            spec,
        );
        let launched = Launched {
            agent: "console",
            repo: self.query.repo.clone(),
            labels: SessionLabels::default(),
        };
        self.open_spawned(spawned, permit, launched)
    }

    /// Open a shell in the container that `asked` names. No desk record is read: the
    /// console ends with its page.
    async fn container_shell(mut self, asked: EngineShell) -> Opened {
        // Only an operator session may change a container (ADR-0105 D12).
        if !self.who.is_operator() {
            return failed(DaemonFailure::ContainersOperatorOnly);
        }
        let target = EngineKey::parse(&asked.engine).zip(ObjectId::parse(&asked.container));
        let Some((engine, id)) = target else {
            return failed(DaemonFailure::ContainersBadTarget);
        };
        let other = self.query.daemon.take();
        if let Some(daemon) = other.filter(|daemon| *daemon != self.daemon_id) {
            self.query.engine_shell = Some(asked.clone());
            let target = (asked.engine.as_str(), asked.container.as_str());
            return self.engine_on_peer(&daemon, target).await;
        }
        let (shell, command) = match self.containers.shell(&engine, &id).await {
            Ok(opened) => opened,
            Err(refused) => return no_client(refused),
        };
        let name = self.containers.name_of(&id);
        let name = name.unwrap_or_else(|| asked.container.clone());
        self.query.engine_shell = Some(asked);
        let sessions = Arc::clone(&self.sessions);
        let spawn = move |spec| sessions.spawn_shell(shell, spec);
        self.client(command, name, spawn).await
    }

    /// Opens the console `name` that runs `command`, a program of an engine.
    pub(super) async fn client(
        self,
        command: TunnelCommand,
        name: String,
        spawn: impl FnOnce(SessionSpec) -> anyhow::Result<(SessionId, Attachment)>,
    ) -> Opened {
        let (program, args) = command.into_parts();
        let cwd = session::console_cwd(None);
        let mut spec = session::fixed_spec((program.into(), args), cwd, (24, 80));
        spec.name = Some(name.clone());
        let permit = self.sessions.admit(self.query.start_priority()).await;
        let launched = Launched {
            agent: "console",
            repo: None,
            labels: SessionLabels {
                name: Some(name),
                ..SessionLabels::default()
            },
        };
        self.open_spawned(spawn(spec), permit, launched)
    }
}

pub(super) fn failed(failure: DaemonFailure) -> Opened {
    Opened::Refused(Refusal::Fail(failure.failure(&[]), None))
}

/// Why no program of an engine was started.
pub(super) fn no_client(refused: NoShell) -> Opened {
    match refused {
        NoShell::NoProgram(program) => {
            let failure = DaemonFailure::ContainersNoProgram;
            let failure = failure.failure(&[("program", program)]);
            Opened::Refused(Refusal::Fail(failure, None))
        }
        NoShell::NoneThere(text) => {
            let failure = DaemonFailure::ContainersNoShell.failure(&[]);
            Opened::Refused(Refusal::Fail(failure, Some(text)))
        }
        NoShell::NotDone(not_done) => not_opened(not_done),
    }
}

fn not_opened(NotDone { why, text, .. }: NotDone) -> Opened {
    // Nothing was started, so "it may still do it" is not true here.
    let why = if why == Why::TimedOut {
        Why::NotReachable
    } else {
        why
    };
    Opened::Refused(Refusal::Fail(not_done_failure(why), text))
}
