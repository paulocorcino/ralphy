//! The ephemeral console (ADR-0105 D15): a shell in a container, or the pull of an
//! image. It ends with its page, and then the processes that a shell left in the
//! container are ended too. A pull leaves none.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use anyhow::{Context as _, Result};
use futures_util::future::BoxFuture;
use ralphy_containers::EngineText;
use serde::{Deserialize, Serialize};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};

use super::kept::publish;
use super::spawn::Labels;
use super::{evict_all, Attachment, ManagedSession, SessionManager};
use crate::serve::CONTAINERS_WAIT;
use crate::session::{EndReason, SessionId, SessionSpec};

/// How long a shell lives with no page.
const ALONE_MOST: Duration = Duration::from_mins(15);
/// The waits before the next tries of a cleanup that failed.
const TRY_AGAIN: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_mins(2),
];
/// The later tries, one for each answer of the engine.
const MORE_TRIES: u32 = 10;
/// The pulls of one daemon at the same time.
const MOST_PULLS: usize = 4;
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
    Arc<dyn Fn(ContainerShell) -> BoxFuture<'static, Result<(), ShellLeft>> + Send + Sync>;

/// A cleanup that did not end its shell.
#[derive(Debug)]
pub(crate) struct ShellLeft {
    /// For the log, so it holds no words of the engine.
    pub(crate) error: anyhow::Error,
    /// The words of the engine, for the page.
    pub(crate) text: Option<EngineText>,
    /// Another try would have the same end.
    pub(crate) is_final: bool,
}

impl From<anyhow::Error> for ShellLeft {
    fn from(error: anyhow::Error) -> Self {
        Self {
            error,
            text: None,
            is_final: false,
        }
    }
}

/// How many searches each engine answered, by the ID of the engine.
pub(crate) type Answers = BTreeMap<String, u64>;

/// What a manager needs to end the processes of its shells.
pub(crate) struct ShellCleanup {
    pub(crate) end: EndShell,
    pub(crate) answers: watch::Receiver<Answers>,
}

/// How the shells of one manager end.
pub(super) struct Shells {
    cleanup: Option<ShellCleanup>,
    /// How many are not at their end, their cleanup included.
    open: watch::Sender<usize>,
    pulls: Arc<Semaphore>,
}

impl Default for Shells {
    fn default() -> Self {
        Self {
            cleanup: None,
            open: watch::Sender::default(),
            pulls: Arc::new(Semaphore::new(MOST_PULLS)),
        }
    }
}

/// The place of one pull among [`MOST_PULLS`].
pub(crate) struct PullPlace {
    _held: OwnedSemaphorePermit,
}

/// What the client of an ephemeral console does.
enum Client {
    Shell(ContainerShell),
    /// Its program does all of it, so nothing is left after its end.
    Pull {
        _place: PullPlace,
    },
}

impl Shells {
    async fn end(&self, shell: &ContainerShell) -> Result<(), ShellLeft> {
        let cleanup = self.cleanup.as_ref();
        let cleanup = cleanup.context("this daemon has no way to end a shell in a container")?;
        (cleanup.end)(shell.clone()).await
    }
}

/// What an ephemeral console has beside its process.
pub(super) struct Ephemeral {
    client: Client,
    /// How many pages are attached.
    pages: watch::Sender<usize>,
    open: watch::Sender<usize>,
    /// What the engine said when the cleanup failed.
    engine_text: OnceLock<EngineText>,
}

impl Ephemeral {
    fn new(client: Client, open: &watch::Sender<usize>) -> Self {
        open.send_modify(|open| *open += 1);
        Self {
            client,
            pages: watch::Sender::default(),
            open: open.clone(),
            engine_text: OnceLock::new(),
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

    /// What the engine said when the shell could not be ended.
    pub(super) fn engine_text(&self) -> Option<&EngineText> {
        self.ephemeral.as_ref()?.engine_text.get()
    }

    pub(super) fn page_detached(&self) {
        if let Some(ephemeral) = &self.ephemeral {
            ephemeral.pages.send_modify(|pages| *pages -= 1);
        }
    }
}

impl SessionManager {
    /// The same manager, which ends the processes of a shell with `cleanup`.
    #[must_use]
    pub(crate) fn with_shell_cleanup(mut self, cleanup: ShellCleanup) -> Self {
        self.shells.cleanup = Some(cleanup);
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
        self.spawn_ephemeral(id, ("shell", Client::Shell(shell)), spec)
    }

    /// A place for one more pull, or `None` when the most run.
    pub(crate) fn pull_place(&self) -> Option<PullPlace> {
        let place = Arc::clone(&self.shells.pulls).try_acquire_owned();
        place.ok().map(|held| PullPlace { _held: held })
    }

    /// Start `spec`, which pulls an image, as an ephemeral console, and attach.
    pub(crate) fn spawn_pull(
        self: &Arc<Self>,
        place: PullPlace,
        spec: SessionSpec,
    ) -> Result<(SessionId, Attachment)> {
        let client = Client::Pull { _place: place };
        self.spawn_ephemeral(self.issue_id(), ("pull", client), spec)
    }

    fn spawn_ephemeral(
        self: &Arc<Self>,
        id: SessionId,
        (agent, client): (&str, Client),
        spec: SessionSpec,
    ) -> Result<(SessionId, Attachment)> {
        let ephemeral = Ephemeral::new(client, &self.shells.open);
        let pages = ephemeral.pages.subscribe();
        let labels = Labels {
            repo: "~".to_owned(),
            agent: agent.to_owned(),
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
        if tokio::time::timeout(CONTAINERS_WAIT, ended).await.is_err() {
            tracing::warn!("a shell in a container was not ended before the stop");
        }
    }

    /// End each shell that an earlier daemon left, once its engine answered. No
    /// engine is asked for it: the first page that shows the engines starts the
    /// search.
    pub(crate) fn end_left_shells(self: &Arc<Self>) {
        let Some(cleanup) = &self.shells.cleanup else {
            return;
        };
        for shell in self.custody.left_shells() {
            let (manager, mut answers) = (Arc::downgrade(self), cleanup.answers.clone());
            tokio::spawn(async move {
                if answered(&mut answers, &shell, 0).await {
                    if let Err(left) = clean_up(&manager, &shell).await {
                        try_again(manager, shell, left).await;
                    }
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
        match tokio::time::timeout(ALONE_MOST, pages.changed()).await {
            Ok(Ok(())) => {}
            // `wait_for` gives the last value also when the session is gone.
            Ok(Err(_gone)) => return,
            Err(_alone) => {
                if let Some(manager) = manager.upgrade() {
                    tracing::info!(session = id, "ended a shell that had no page");
                    manager.close(id);
                }
                return;
            }
        }
    }
}

/// The end of a shell whose client is gone: its processes in the container, then
/// the pages. A page stays attached until then, to read a failure.
pub(super) async fn finish(sess: &ManagedSession, manager: &Weak<SessionManager>) {
    let Some(ephemeral) = &sess.ephemeral else {
        return;
    };
    let shell = match &ephemeral.client {
        Client::Shell(shell) => shell,
        Client::Pull { .. } => {
            if let Some(manager) = manager.upgrade() {
                manager.custody.forget(sess.info.id);
            }
            return evict_all(sess, EndReason::ChildExited);
        }
    };
    if let Err(left) = clean_up(manager, shell).await {
        let line = format!("\r\n{MAY_STILL_RUN}\r\n");
        publish(&sess.kept, &sess.tx, line.into_bytes());
        if let Some(text) = &left.text {
            ephemeral.engine_text.get_or_init(|| text.clone());
        }
        tokio::spawn(try_again(Weak::clone(manager), shell.clone(), left));
    }
    evict_all(sess, EndReason::ChildExited);
}

/// Tries again to end the processes of `shell` after `left`: at fixed times, then
/// some more when its engine answers a search. The custody record keeps the shell
/// until its last try.
async fn try_again(manager: Weak<SessionManager>, shell: ContainerShell, left: ShellLeft) {
    if !left.is_final && !is_ended_later(&manager, &shell).await {
        return;
    }
    if let Some(manager) = manager.upgrade() {
        manager.custody.forget_shell(&shell);
    }
}

/// Whether nothing is left to try: the shell ended, or its tries did. `false` when
/// the daemon stops first.
async fn is_ended_later(manager: &Weak<SessionManager>, shell: &ContainerShell) -> bool {
    for wait in TRY_AGAIN {
        tokio::time::sleep(wait).await;
        if is_done(&clean_up(manager, shell).await) {
            return true;
        }
    }
    let answers =
        |manager: Arc<SessionManager>| Some(manager.shells.cleanup.as_ref()?.answers.clone());
    let Some(mut answers) = manager.upgrade().and_then(answers) else {
        return false;
    };
    for _ in 0..MORE_TRIES {
        let before = times(&answers.borrow(), shell);
        if !answered(&mut answers, shell, before).await {
            return false;
        }
        if is_done(&clean_up(manager, shell).await) {
            return true;
        }
    }
    tracing::warn!(container = shell.container, "no more tries to end a shell");
    true
}

fn is_done(ended: &Result<(), ShellLeft>) -> bool {
    ended.as_ref().err().is_none_or(|left| left.is_final)
}

/// Waits until the engine of `shell` answered more than `before` searches.
/// `false` when no search can come any more.
async fn answered(
    answers: &mut watch::Receiver<Answers>,
    shell: &ContainerShell,
    before: u64,
) -> bool {
    let more = answers.wait_for(|answers| times(answers, shell) > before);
    more.await.is_ok()
}

fn times(answers: &Answers, shell: &ContainerShell) -> u64 {
    answers.get(&shell.engine).copied().unwrap_or_default()
}

/// Ends the processes of `shell`. When they may still run, the custody record
/// keeps it.
async fn clean_up(manager: &Weak<SessionManager>, shell: &ContainerShell) -> Result<(), ShellLeft> {
    let ended = end_processes(manager, shell).await;
    if let Err(left) = &ended {
        let (error, container) = (format!("{:#}", left.error), &shell.container);
        tracing::warn!(error, container, "{MAY_STILL_RUN}");
    }
    ended
}

async fn end_processes(
    manager: &Weak<SessionManager>,
    shell: &ContainerShell,
) -> Result<(), ShellLeft> {
    let manager = manager.upgrade().context("the daemon stops")?;
    manager.shells.end(shell).await?;
    manager.custody.forget_shell(shell);
    Ok(())
}

#[cfg(test)]
mod tests;
