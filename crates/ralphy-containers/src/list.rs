//! The list of the containers of an engine.

use bollard::query_parameters::ListContainersOptions;

use crate::{shown, ContainerList, Engine, EngineError, EngineKind};

impl Engine {
    /// Every container of this engine, which is of `kind`, running or not, in the order
    /// of the engine. Those over the limit are counted in `more`.
    pub async fn containers(&self, kind: EngineKind) -> Result<ContainerList, EngineError> {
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
                .map(|container| shown::container(kind, container))
                .collect(),
        })
    }
}
