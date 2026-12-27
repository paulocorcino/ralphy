//! The operations on one container (ADR-0105 D10).

use std::time::Duration;

use bollard::query_parameters::{
    InspectContainerOptions, RestartContainerOptions, StartContainerOptions, StopContainerOptions,
};
use tokio::time::Instant;

use crate::client::within;
use crate::{Engine, EngineError, EngineKind};

/// The seconds that an engine of this `kind` gives a program to stop, when the
/// container names none.
fn usual_stop(kind: EngineKind) -> i64 {
    match kind {
        EngineKind::DockerWindows => 30,
        EngineKind::DockerLinux | EngineKind::Podman | EngineKind::WslContainers => 10,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerOperation {
    Start,
    Stop,
    Restart,
}

impl Engine {
    /// Does `operation` on the container `id` of an engine of this `kind`. To
    /// start one that runs, or to stop one that does not, is no error.
    pub async fn operate(
        &self,
        kind: EngineKind,
        id: &str,
        operation: ContainerOperation,
    ) -> Result<(), EngineError> {
        let until = Instant::now() + self.limits().longest_operation;
        let done = match operation {
            ContainerOperation::Start => self.start(id).await,
            ContainerOperation::Stop => self.stop(kind, id, until).await,
            ContainerOperation::Restart => self.restart(kind, id, until).await,
        };
        done.map_err(EngineError::of_operation)
    }

    async fn start(&self, id: &str) -> Result<(), EngineError> {
        let limit = self.limits().operation;
        let options = None::<StartContainerOptions>;
        let docker = self.docker_within(limit);
        within(limit, docker.start_container(id, options))
            .await
            .map(drop)
    }

    async fn stop(&self, kind: EngineKind, id: &str, until: Instant) -> Result<(), EngineError> {
        let limit = self.limit_of(self.stop_time(kind, id).await, until);
        let options = None::<StopContainerOptions>;
        let docker = self.docker_within(limit);
        within(limit, docker.stop_container(id, options))
            .await
            .map(drop)
    }

    async fn restart(&self, kind: EngineKind, id: &str, until: Instant) -> Result<(), EngineError> {
        let stop = self.stop_time(kind, id).await;
        // Without `t`, Podman 3.4.4 restarts with a time of 0 and kills at once
        // (measured). Docker reads the time of the container itself.
        let options = (kind == EngineKind::Podman).then(|| RestartContainerOptions {
            t: Some(i32::try_from(stop.max(0)).unwrap_or(i32::MAX)),
            ..RestartContainerOptions::default()
        });
        let limit = self.limit_of(stop, until);
        let docker = self.docker_within(limit);
        within(limit, docker.restart_container(id, options)).await
    }

    /// The seconds that the container has to stop, below 0 for no end. The
    /// operation itself says why a container cannot be read.
    async fn stop_time(&self, kind: EngineKind, id: &str) -> i64 {
        let options = None::<InspectContainerOptions>;
        let read = self.call(self.docker().inspect_container(id, options));
        let config = read.await.ok().and_then(|container| container.config);
        config
            .and_then(|config| config.stop_timeout)
            .unwrap_or_else(|| usual_stop(kind))
    }

    /// How long a call that first stops the container may take: `stop` seconds
    /// and some more, and never over `until`.
    fn limit_of(&self, stop: i64, until: Instant) -> Duration {
        let rest = until.saturating_duration_since(Instant::now());
        let stop = u64::try_from(stop).map_or(Duration::MAX, Duration::from_secs);
        rest.min(stop.saturating_add(self.limits().after_stop))
    }

    /// The client's own limit is that of a read, so `limit` replaces it.
    fn docker_within(&self, limit: Duration) -> bollard::Docker {
        let docker = self.docker().clone();
        docker.with_timeout(limit + Duration::from_secs(1))
    }
}
