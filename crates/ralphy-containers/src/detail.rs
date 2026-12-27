//! The detail of one container.

use bollard::query_parameters::InspectContainerOptions;

use crate::{shown, ContainerDetail, Engine, EngineError};

impl Engine {
    /// The container `id` now, with a mark in the place of each value that may
    /// not be shown.
    pub async fn detail(&self, id: &str) -> Result<ContainerDetail, EngineError> {
        let inspect = self
            .docker()
            .inspect_container(id, None::<InspectContainerOptions>);
        let inspected = self.call(inspect).await?;
        Ok(shown::container_detail(inspected, self.limits().detail))
    }
}
