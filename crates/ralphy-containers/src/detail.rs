//! The detail of one container, and its values.

use bollard::models::ContainerInspectResponse;
use bollard::query_parameters::InspectContainerOptions;

use crate::{shown, ContainerDetail, ContainerValues, Engine, EngineError, EngineKind};

impl Engine {
    /// The container `id` of this engine, which is of `kind`, now, with a mark in the place
    /// of each value that may not be shown.
    pub async fn detail(&self, kind: EngineKind, id: &str) -> Result<ContainerDetail, EngineError> {
        let inspected = self.inspect(id).await?;
        Ok(shown::container_detail(
            kind,
            inspected,
            self.limits().detail,
        ))
    }

    /// The values that the detail of the container `id` has a mark for. Only the audited
    /// verb of the operator asks for them (ADR-0105 D17).
    pub async fn reveal(&self, id: &str) -> Result<ContainerValues, EngineError> {
        let inspected = self.inspect(id).await?;
        Ok(shown::container_values(inspected, self.limits().detail))
    }

    pub(crate) async fn inspect(&self, id: &str) -> Result<ContainerInspectResponse, EngineError> {
        let docker = self.docker();
        self.call(docker.inspect_container(id, None::<InspectContainerOptions>))
            .await
    }
}
