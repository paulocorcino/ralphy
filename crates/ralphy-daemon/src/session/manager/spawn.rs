//! The start of a session: its place in the start queue, its child and its pump.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use tokio::sync::broadcast;

use super::ephemeral::Ephemeral;
use super::kept::KeptOutput;
use super::pump::start_pump;
use super::{notify, start_queue, worktree_origin, AgentStatus, Attachment, ManagedSession};
use super::{SessionManager, StartPermit, StartPriority, StatusTail, BROADCAST_CAP};
use crate::agent_state::conversation::Conversation;
use crate::session::{screen, Session, SessionId, SessionInfo, SessionSpec};

/// What a new session is listed as.
#[derive(Default)]
pub(super) struct Labels {
    pub(super) repo: String,
    pub(super) agent: String,
    pub(super) kind: String,
    pub(super) environment: Option<String>,
    pub(super) checkout: Option<String>,
    pub(super) record: Option<String>,
}

impl SessionManager {
    /// Spawn a fresh session, start its output pump, and attach to it. The caller
    /// gets the id and an [`Attachment`] to bridge onto the socket. A fresh
    /// session is never busy. `record` is the window record the launch named;
    /// its `RecordClaim` is the caller's.
    #[expect(
        clippy::too_many_arguments,
        reason = "the session's labels, its record and its spec; a public method"
    )]
    pub fn spawn_attached(
        self: &Arc<Self>,
        repo: String,
        agent: String,
        kind: String,
        environment: Option<String>,
        checkout: Option<String>,
        record: Option<String>,
        spec: SessionSpec,
    ) -> Result<(SessionId, Attachment)> {
        let id = self.issue_id();
        self.spawn_attached_as(id, repo, agent, kind, environment, checkout, record, spec)
    }

    /// Reserve the id the NEXT [`spawn_attached_as`](Self::spawn_attached_as)
    /// will use — the agent-state files are named by it and must exist before
    /// the child that reads them is launched (ADR-0059 §5).
    pub fn reserve_id(&self) -> SessionId {
        self.issue_id()
    }

    /// [`spawn_attached`](Self::spawn_attached) with an id from
    /// [`reserve_id`](Self::reserve_id).
    #[expect(
        clippy::too_many_arguments,
        reason = "the session's id, labels, record and spec; a public method"
    )]
    pub fn spawn_attached_as(
        self: &Arc<Self>,
        id: SessionId,
        repo: String,
        agent: String,
        kind: String,
        environment: Option<String>,
        checkout: Option<String>,
        record: Option<String>,
        spec: SessionSpec,
    ) -> Result<(SessionId, Attachment)> {
        let labels = Labels {
            repo,
            agent,
            kind,
            environment,
            checkout,
            record,
        };
        self.start(id, labels, spec, None)
    }

    /// Start the session `id`; with `ephemeral`, as a shell in a container.
    pub(super) fn start(
        self: &Arc<Self>,
        id: SessionId,
        labels: Labels,
        mut spec: SessionSpec,
        ephemeral: Option<Ephemeral>,
    ) -> Result<(SessionId, Attachment)> {
        // The PTY and the screen start at the same clamped size (ADR-0079 D3).
        (spec.rows, spec.cols) = screen::clamp_size(spec.rows, spec.cols);
        let mut kept = KeptOutput::new(id, spec.rows, spec.cols);
        if let Some(notice) = spec.start_notice.take() {
            kept.push(notice.as_bytes());
        }
        // Lifted before the spec is consumed by the spawn.
        let (name, cwd) = (spec.name.clone(), spec.cwd.clone());
        let unreported = spec
            .unreported_reason
            .take()
            .map(|reason| (reason, SystemTime::now()));
        let launched = spec.conversation.take().map(Conversation::of_launch);
        let conversation = launched.map(|c| self.custody.known(labels.record.as_deref(), c));
        let agent_status = AgentStatus::new(id, spec.status.as_ref().map(|f| f.vendor), unreported)
            .with_conversation(conversation.clone());
        let mut status = spec.status.clone().map(|files| StatusTail {
            tail: Mutex::new(crate::agent_state::Tail::new(files.status.clone())),
            files,
            open: None,
        });
        // The hook files were written before the spawn (the child reads them
        // on start); a spawn that fails leaves nothing to tail and nothing
        // that would remove them at session end, so they go here.
        let mut session = match Session::spawn_in(spec, id, self.containers.as_ref()) {
            Ok(session) => session,
            Err(e) => {
                if let Some(status) = &status {
                    status.files.remove();
                }
                return Err(e);
            }
        };
        if let Some(status) = &mut status {
            status.open = status.files.open_sessions(session.pid()).map(Mutex::new);
        }
        let output = session.take_output();
        let root = session.root();
        let (tx, _rx) = broadcast::channel(BROADCAST_CAP);
        let info = SessionInfo {
            id,
            repo: labels.repo,
            agent: labels.agent,
            kind: labels.kind,
            environment: labels.environment,
            name,
            checkout: labels.checkout,
            record: labels.record,
            ephemeral: ephemeral.is_some(),
            agent_state: None,
            started_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            processes: None,
            deactivation: None,
            automatic_sleep: None,
        };
        let managed = Arc::new(ManagedSession {
            info,
            session: Mutex::new(session),
            kept: Mutex::new(kept),
            tx,
            attached: Mutex::new(None),
            watchers: Mutex::new(Vec::new()),
            status,
            agent_status: Mutex::new(agent_status),
            unanswered: Mutex::default(),
            started: tokio::sync::watch::channel(false).0,
            registry: self.containers.as_ref().map(|_| Arc::clone(&self.registry)),
            ephemeral,
        });
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, Arc::clone(&managed));
        self.custody.record_spawn(&managed.info, root, conversation);
        self.register(&managed);
        notify(&self.changes);
        worktree_origin::console_started(&managed.info, &cwd);
        start_pump(
            Arc::clone(&managed),
            Arc::downgrade(self),
            output,
            self.changes.clone(),
        );
        let attachment = self
            .attach(id, true)
            .map_err(|error| anyhow::anyhow!("fresh session unexpectedly busy: {error:?}"))?;
        Ok((id, attachment))
    }

    /// Wait for a slot in the start queue; call before a `spawn_attached*`.
    pub async fn admit(&self, priority: StartPriority) -> StartPermit {
        self.starts.admit(priority).await
    }

    /// Give the session `id` its start permit: the session returns it at its
    /// first output, at its end, or after 15 s. An unknown id returns it now.
    pub fn hand_start_permit(&self, id: SessionId, permit: StartPermit) {
        let session = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .map(Arc::clone);
        if let Some(session) = session {
            let started = session.started.subscribe();
            tokio::spawn(start_queue::hold_until_started(permit, started));
        }
    }
}
