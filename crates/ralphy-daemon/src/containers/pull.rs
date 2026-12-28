//! The pull of an image (ADR-0105 D15): the command that a console runs.

use ralphy_containers::{ImageReference, PullRefused, TunnelCommand};

use super::{Containers, EngineKey, NoShell};

impl From<PullRefused> for NoShell {
    fn from(refused: PullRefused) -> Self {
        match refused {
            PullRefused::NoProgram(program) => Self::NoProgram(program),
            PullRefused::Engine(error) => Self::NotDone(error.into()),
        }
    }
}

impl Containers {
    /// The command that pulls `image` into `engine`.
    pub(crate) async fn pull(
        &self,
        engine: &EngineKey,
        image: &ImageReference,
    ) -> Result<TunnelCommand, NoShell> {
        let begins = self.may_begin();
        begins.map_err(|why| NoShell::NotDone(why.into()))?;
        let (row, _) = self.reached(engine).await.map_err(NoShell::NotDone)?;
        Ok(row.found().pull(image)?)
    }
}
