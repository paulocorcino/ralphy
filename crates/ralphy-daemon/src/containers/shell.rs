//! A shell in a container (ADR-0105 D15): the command of its console, and the end
//! of its processes for the session manager.

use std::collections::BTreeSet;
use std::sync::Arc;

use anyhow::{anyhow, Context as _};
use ralphy_containers::{Engine, ShellRefused, ShellToken, TunnelCommand};
use tokio::sync::watch;

use super::{Containers, EngineKey, NotDone, ObjectId};
use crate::session::{ContainerShell, EndShell};

/// Why a shell was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoShell {
    /// The command-line program of the engine is not on this machine.
    NoProgram(&'static str),
    NotDone(NotDone),
}

impl From<ShellRefused> for NoShell {
    fn from(refused: ShellRefused) -> Self {
        match refused {
            ShellRefused::NoProgram(program) => Self::NoProgram(program),
            ShellRefused::Engine(error) => Self::NotDone(error.into()),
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
        if !self.enabled() {
            return Err(NoShell::NotDone(NotDone::Off));
        }
        let (row, _) = self.reached(engine).await.map_err(NoShell::NotDone)?;
        let token = new_token().map_err(|error| {
            tracing::error!(error = format!("{error:#}"), "no shell was opened");
            NoShell::NotDone(NotDone::NotReachable)
        })?;
        let command = row.found().shell(id.as_str(), &token).await?;
        let shell = ContainerShell {
            engine: engine.as_str().to_owned(),
            container: id.as_str().to_owned(),
            token: token.as_str().to_owned(),
        };
        Ok((shell, command))
    }

    /// The engines that answered since the start, as the searches find them.
    pub(crate) fn answered(&self) -> &watch::Sender<BTreeSet<String>> {
        &self.answered
    }

    /// How the session manager ends the processes of a shell.
    pub(crate) fn shell_end(self: &Arc<Self>) -> EndShell {
        let containers = Arc::clone(self);
        Arc::new(move |shell| {
            let containers = Arc::clone(&containers);
            Box::pin(async move { containers.end_shell(&shell).await })
        })
    }

    /// Ends the processes of `shell`, also while the view is off: Ralphy started
    /// them.
    async fn end_shell(&self, shell: &ContainerShell) -> anyhow::Result<()> {
        let engine = EngineKey::parse(&shell.engine).context("this is no engine ID")?;
        let id = ObjectId::parse(&shell.container).context("this is no container ID")?;
        let token = ShellToken::parse(&shell.token).context("this is no token of a shell")?;
        let client = self.engine_of_shell(&engine).await?;
        client.end_shell(id.as_str(), &token).await?;
        Ok(())
    }

    /// The engine `id`, which can answer after the search that looks for it.
    async fn engine_of_shell(&self, id: &EngineKey) -> anyhow::Result<Engine> {
        let mut answered = self.answered.subscribe();
        match self.reached(id).await {
            Ok((_, client)) => return Ok(client),
            Err(NotDone::NoEngine) => {}
            Err(error) => return Err(error.into()),
        }
        let late = answered.wait_for(|engines| engines.contains(id.as_str()));
        let limit = self.search.limits().tunnel_health;
        let late = tokio::time::timeout(limit, late).await;
        late.map_err(|_elapsed| anyhow!("the engine is not here"))??;
        Ok(self.reached(id).await?.1)
    }
}

/// 128 random bits.
fn new_token() -> anyhow::Result<ShellToken> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| anyhow!("no random bytes: {error}"))?;
    Ok(ShellToken::of(bytes))
}
