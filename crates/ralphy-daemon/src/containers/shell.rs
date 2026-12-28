//! A shell in a container (ADR-0105 D15): the command of its console, and the end
//! of its processes for the session manager.

use std::sync::Arc;

use anyhow::{anyhow, Context as _};
use ralphy_containers::{Engine, EngineText, ShellRefused, ShellStays, ShellToken, TunnelCommand};

use super::{Containers, EngineKey, NotDone, ObjectId, Search, Why};
use crate::session::{ContainerShell, EndShell, ShellCleanup, ShellLeft};

/// Why a shell was not opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoShell {
    /// The command-line program of the engine is not on this machine.
    NoProgram(&'static str),
    /// The container has none, with what the engine said.
    NoneThere(EngineText),
    NotDone(NotDone),
}

impl From<ShellRefused> for NoShell {
    fn from(refused: ShellRefused) -> Self {
        match refused {
            ShellRefused::NoProgram(program) => Self::NoProgram(program),
            ShellRefused::NoShell(text) => Self::NoneThere(text),
            ShellRefused::Engine(error) => Self::NotDone(error.into()),
        }
    }
}

impl From<ShellStays> for ShellLeft {
    fn from(stays: ShellStays) -> Self {
        Self {
            text: stays.text().cloned(),
            is_final: stays.is_final(),
            error: stays.into(),
        }
    }
}

impl From<NotDone> for ShellLeft {
    fn from(not_done: NotDone) -> Self {
        Self {
            text: not_done.text.clone(),
            ..anyhow::Error::from(not_done).into()
        }
    }
}

impl Containers {
    /// A new shell for the container `id` of `engine`, and the command that opens it.
    pub(crate) async fn shell(
        &self,
        engine: &EngineKey,
        id: &ObjectId,
    ) -> Result<(ContainerShell, TunnelCommand), NoShell> {
        let begins = self.may_begin();
        begins.map_err(|why| NoShell::NotDone(why.into()))?;
        let (row, _) = self.reached(engine).await.map_err(NoShell::NotDone)?;
        let token = new_token().map_err(|error| {
            tracing::error!(error = format!("{error:#}"), "no shell was opened");
            NoShell::NotDone(Why::NotReachable.into())
        })?;
        let command = row.found().shell(id.as_str(), &token).await?;
        let shell = ContainerShell {
            engine: engine.as_str().to_owned(),
            container: id.as_str().to_owned(),
            token: token.as_str().to_owned(),
        };
        Ok((shell, command))
    }

    /// How the session manager ends the processes of a shell.
    pub(crate) fn shell_cleanup(self: &Arc<Self>) -> ShellCleanup {
        let containers = Arc::clone(self);
        let end: EndShell = Arc::new(move |shell| {
            let containers = Arc::clone(&containers);
            Box::pin(async move { containers.end_shell(&shell).await })
        });
        let answers = self.answered.subscribe();
        ShellCleanup { end, answers }
    }

    /// Ends the processes of `shell`, also while the view is off: Ralphy started
    /// them.
    async fn end_shell(&self, shell: &ContainerShell) -> Result<(), ShellLeft> {
        let engine = EngineKey::parse(&shell.engine).context("this is no engine ID")?;
        let id = ObjectId::parse(&shell.container).context("this is no container ID")?;
        let token = ShellToken::parse(&shell.token).context("this is no token of a shell")?;
        let client = self.engine_of_shell(&engine).await?;
        client.end_shell(id.as_str(), &token).await?;
        Ok(())
    }

    /// The engine `id`, which can answer after the search that looks for it.
    async fn engine_of_shell(&self, id: &EngineKey) -> Result<Engine, ShellLeft> {
        match self.reached(id).await {
            Err(not_done) if not_done.why == Why::NoEngine => {}
            reached => return Ok(reached?.1),
        }
        let search = self.found_by(Search::Kept).await?;
        let limit = self.search.limits().tunnel_health;
        let settled = tokio::time::timeout(limit, search.settled()).await;
        settled.context("the engine did not answer in time")?;
        let late = self.reached(id).await;
        if late.is_err() {
            // The next try looks again.
            self.found.forget_kept(&());
        }
        Ok(late?.1)
    }
}

/// 128 random bits.
fn new_token() -> anyhow::Result<ShellToken> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| anyhow!("no random bytes: {error}"))?;
    Ok(ShellToken::of(bytes))
}
