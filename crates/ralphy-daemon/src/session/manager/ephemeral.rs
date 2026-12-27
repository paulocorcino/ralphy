//! The ephemeral console (ADR-0105 D15): a shell in a container. It ends with its
//! page, and then the processes it left in the container are ended too.

use std::collections::BTreeSet;
use std::sync::{Arc, Weak};
use std::time::Duration;

use anyhow::Result;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::kept::publish;
use super::spawn::Labels;
use super::{evict_all, Attachment, ManagedSession, SessionManager};
use crate::session::{EndReason, SessionId, SessionSpec};

/// How long a shell lives with no page.
const ALONE_MOST: Duration = Duration::from_mins(15);
/// How long a stop of the daemon waits for its shells: a cleanup takes 3.4 s
/// (spike D8), and `ralphy daemon stop` waits 10 s in all.
const STOP_WAIT: Duration = Duration::from_secs(5);
const MAY_STILL_RUN: &str = "The shell may still run in the container.";

/// A shell in a container, as the custody record keeps it. The token marks its
/// processes and is not a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ContainerShell {
    pub(crate) engine: String,
    pub(crate) container: String,
    pub(crate) token: String,
}

/// Ends the processes of a shell in its container.
pub(crate) type EndShell =
    Arc<dyn Fn(ContainerShell) -> BoxFuture<'static, Result<()>> + Send + Sync>;

/// How the shells of one manager end.
#[derive(Default)]
pub(super) struct Shells {
    end: Option<EndShell>,
    /// How many are not at their end, their cleanup included.
    open: watch::Sender<usize>,
}

impl Shells {
    async fn end(&self, shell: &ContainerShell) -> Result<()> {
        match &self.end {
            Some(end) => end(shell.clone()).await,
            None => anyhow::bail!("this daemon has no way to end a shell in a container"),
        }
    }
}

/// What a session that is a shell in a container has beside its client.
pub(super) struct Ephemeral {
    shell: ContainerShell,
    /// How many pages are attached.
    pages: watch::Sender<usize>,
    open: watch::Sender<usize>,
}

impl Ephemeral {
    fn new(shell: ContainerShell, open: &watch::Sender<usize>) -> Self {
        open.send_modify(|open| *open += 1);
        Self {
            shell,
            pages: watch::Sender::default(),
            open: open.clone(),
        }
    }
}

impl Drop for Ephemeral {
    fn drop(&mut self) {
        self.open.send_modify(|open| *open -= 1);
    }
}

impl ManagedSession {
    pub(super) fn page_attached(&self) {
        if let Some(ephemeral) = &self.ephemeral {
            ephemeral.pages.send_modify(|pages| *pages += 1);
        }
    }

    pub(super) fn page_detached(&self) {
        if let Some(ephemeral) = &self.ephemeral {
            ephemeral.pages.send_modify(|pages| *pages -= 1);
        }
    }
}

impl SessionManager {
    /// The same manager, which ends the processes of a shell with `end`.
    #[must_use]
    pub(crate) fn with_shell_end(mut self, end: EndShell) -> Self {
        self.shells.end = Some(end);
        self
    }

    /// Start the client `spec` of `shell` as an ephemeral console, and attach.
    pub(crate) fn spawn_shell(
        self: &Arc<Self>,
        shell: ContainerShell,
        spec: SessionSpec,
    ) -> Result<(SessionId, Attachment)> {
        let id = self.issue_id();
        self.custody.note_shell(id, &shell);
        let ephemeral = Ephemeral::new(shell, &self.shells.open);
        let pages = ephemeral.pages.subscribe();
        let labels = Labels {
            repo: "~".to_owned(),
            agent: "shell".to_owned(),
            kind: "console".to_owned(),
            ..Labels::default()
        };
        let spawned = self.start(id, labels, spec, Some(ephemeral));
        if spawned.is_err() {
            self.custody.forget(id);
        } else {
            tokio::spawn(close_when_alone(Arc::downgrade(self), id, pages));
        }
        spawned
    }

    /// End every shell, for a daemon that stops. One that takes too long stays in
    /// the custody record, for the next start.
    pub(crate) async fn end_shells(&self) {
        let shells = self.list().into_iter().filter(|info| info.ephemeral);
        shells.for_each(|info| {
            self.close(info.id);
        });
        let mut open = self.shells.open.subscribe();
        let ended = open.wait_for(|open| *open == 0);
        if tokio::time::timeout(STOP_WAIT, ended).await.is_err() {
            tracing::warn!("a shell in a container was not ended before the stop");
        }
    }

    /// End each shell that an earlier daemon left, once its engine is in
    /// `answered`. No engine is asked for it: the first page that shows the
    /// engines starts the search.
    pub(crate) fn end_left_shells(self: &Arc<Self>, answered: &watch::Sender<BTreeSet<String>>) {
        for shell in self.custody.left_shells() {
            let (manager, mut answered) = (Arc::downgrade(self), answered.subscribe());
            tokio::spawn(async move {
                let engine = answered.wait_for(|engines| engines.contains(&shell.engine));
                if engine.await.is_ok() {
                    clean_up(&manager, &shell).await;
                }
            });
        }
    }
}

/// Close the shell `id` after [`ALONE_MOST`] with no page. `pages` ends with the
/// session.
async fn close_when_alone(
    manager: Weak<SessionManager>,
    id: SessionId,
    mut pages: watch::Receiver<usize>,
) {
    while pages.wait_for(|pages| *pages == 0).await.is_ok() {
        let came = tokio::time::timeout(ALONE_MOST, pages.changed()).await;
        if came.is_err() {
            if let Some(manager) = manager.upgrade() {
                tracing::info!(session = id, "ended a shell that had no page");
                manager.close(id);
            }
            return;
        }
    }
}

/// The end of a shell whose client is gone: its processes in the container, then
/// the pages. A page stays attached until then, to read a failure.
pub(super) async fn finish(sess: &ManagedSession, manager: &Weak<SessionManager>) {
    let Some(ephemeral) = &sess.ephemeral else {
        return;
    };
    if !clean_up(manager, &ephemeral.shell).await {
        let line = format!("\r\n{MAY_STILL_RUN}\r\n");
        publish(&sess.kept, &sess.tx, line.into_bytes());
    }
    evict_all(sess, EndReason::ChildExited);
}

/// Whether the processes of `shell` are gone. When they may not be, the custody
/// record keeps it and the next start tries again.
async fn clean_up(manager: &Weak<SessionManager>, shell: &ContainerShell) -> bool {
    let Some(manager) = manager.upgrade() else {
        return false;
    };
    match manager.shells.end(shell).await {
        Ok(()) => {
            manager.custody.forget_shell(shell);
            true
        }
        Err(error) => {
            let (error, container) = (format!("{error:#}"), &shell.container);
            tracing::warn!(error, container, "{MAY_STILL_RUN}");
            false
        }
    }
}

#[cfg(test)]
mod tests;
