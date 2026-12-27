//! The operations on one container (ADR-0105 D10).

use std::time::Duration;

use bollard::query_parameters::{
    RestartContainerOptions, StartContainerOptions, StopContainerOptions,
};

use crate::client::within;
use crate::{Engine, EngineError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerOperation {
    Start,
    Stop,
    Restart,
}

impl Engine {
    /// Does `operation` on the container `id`. To start one that runs, or to stop
    /// one that does not, is no error.
    pub async fn operate(
        &self,
        id: &str,
        operation: ContainerOperation,
    ) -> Result<(), EngineError> {
        let limit = self.limits().operation;
        // The client's own limit is that of a read, so this one replaces it.
        let docker = self.docker().clone();
        let docker = docker.with_timeout(limit + Duration::from_secs(1));
        within(limit, async {
            match operation {
                ContainerOperation::Start => {
                    let options = None::<StartContainerOptions>;
                    docker.start_container(id, options).await.map(drop)
                }
                ContainerOperation::Stop => {
                    let options = None::<StopContainerOptions>;
                    docker.stop_container(id, options).await.map(drop)
                }
                ContainerOperation::Restart => {
                    let options = None::<RestartContainerOptions>;
                    docker.restart_container(id, options).await
                }
            }
        })
        .await
    }
}
