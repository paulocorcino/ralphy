//! The list of the containers of an engine.

use bollard::query_parameters::ListContainersOptions;

use crate::{shown, ContainerList, Engine, EngineError};

impl Engine {
    /// Every container, running or not, in the order of the engine. Those over
    /// the limit are counted in `more`.
    pub async fn containers(&self) -> Result<ContainerList, EngineError> {
        let every = ListContainersOptions {
            all: true,
            ..ListContainersOptions::default()
        };
        let listed = self
            .call(self.docker().list_containers(Some(every)))
            .await?;
        let most = self.limits().containers;
        Ok(ContainerList {
            more: listed.len().saturating_sub(most),
            containers: listed
                .into_iter()
                .take(most)
                .map(shown::container)
                .collect(),
        })
    }
}
