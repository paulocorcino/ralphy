//! The operations on one container (ADR-0105 D10).

use std::time::Duration;

use bollard::query_parameters::{
    InspectContainerOptions, RestartContainerOptions, StartContainerOptions, StopContainerOptions,
};
use tokio::time::Instant;

use crate::client::within;
use crate::{wsl, Engine, EngineCause, EngineError, EngineKind, FoundEngine, TunnelCommand};

/// How often a restart tries the start again while the engine says that a port is in use:
/// the helper of Podman that holds it can end after the container.
const PORT_TRIES: usize = 3;
const PORT_WAIT: Duration = Duration::from_millis(500);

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

/// How an operation reaches the container `id`.
#[derive(Clone, Copy)]
struct Operated<'a> {
    kind: EngineKind,
    /// The command-line program of the engine.
    program: Option<&'a TunnelCommand>,
    id: &'a str,
    until: Instant,
}

impl FoundEngine {
    /// Does `operation` on the container `id`.
    pub async fn operate(
        &self,
        id: &str,
        operation: ContainerOperation,
    ) -> Result<(), EngineError> {
        let Some((engine, facts)) = self.answered() else {
            return Err(EngineCause::NotReachable.into());
        };
        let done = engine.operate(facts.kind, self.program(), id, operation);
        done.await
    }
}

impl Engine {
    /// Does `operation` on the container `id` of an engine of this `kind`, whose
    /// command-line program is `program`: only WSL containers need it. To start one that
    /// runs, or to stop one that does not, is no error.
    pub async fn operate(
        &self,
        kind: EngineKind,
        program: Option<&TunnelCommand>,
        id: &str,
        operation: ContainerOperation,
    ) -> Result<(), EngineError> {
        let until = Instant::now() + self.limits().longest_operation;
        let on = Operated {
            kind,
            program,
            id,
            until,
        };
        match operation {
            ContainerOperation::Start => self.start(on).await,
            ContainerOperation::Stop => self.stop(on).await,
            ContainerOperation::Restart => self.restart(on).await,
        }
    }

    async fn start(&self, on: Operated<'_>) -> Result<(), EngineError> {
        let rest = on.until.saturating_duration_since(Instant::now());
        let limit = self.limits().operation.min(rest);
        if on.kind == EngineKind::WslContainers {
            let program = on.program.ok_or(EngineCause::NotInstalled)?;
            return wsl::start_container(program, on.id, limit).await;
        }
        let options = None::<StartContainerOptions>;
        let docker = self.docker_within(limit);
        let started = within(limit, docker.start_container(on.id, options)).await;
        started.map(drop).map_err(EngineError::of_operation)
    }

    async fn stop(&self, on: Operated<'_>) -> Result<(), EngineError> {
        let limit = self.limit_of(self.stop_time(on.kind, on.id).await, on.until);
        let options = None::<StopContainerOptions>;
        let docker = self.docker_within(limit);
        let stopped = within(limit, docker.stop_container(on.id, options)).await;
        stopped.map(drop).map_err(EngineError::of_operation)
    }

    async fn restart(&self, on: Operated<'_>) -> Result<(), EngineError> {
        match on.kind {
            EngineKind::DockerLinux | EngineKind::DockerWindows => self.restart_at_once(on).await,
            // The restart of Podman 3.4.4 takes the ports before its old helper lets them go
            // (measured), and WSL containers are started by their program.
            EngineKind::Podman | EngineKind::WslContainers => {
                self.stop(on).await?;
                self.start_again(on)
                    .await
                    .map_err(EngineError::after_a_stop)
            }
        }
    }

    async fn restart_at_once(&self, on: Operated<'_>) -> Result<(), EngineError> {
        let limit = self.limit_of(self.stop_time(on.kind, on.id).await, on.until);
        // Docker reads the stop time of the container itself.
        let options = None::<RestartContainerOptions>;
        let docker = self.docker_within(limit);
        let restarted = within(limit, docker.restart_container(on.id, options)).await;
        restarted.map_err(EngineError::of_operation)
    }

    async fn start_again(&self, on: Operated<'_>) -> Result<(), EngineError> {
        let tries = if on.kind == EngineKind::Podman {
            PORT_TRIES
        } else {
            0
        };
        for _ in 0..tries {
            match self.start(on).await {
                Err(error) if *error.cause() == EngineCause::PortInUse => {}
                done => return done,
            }
            tokio::time::sleep(PORT_WAIT).await;
        }
        self.start(on).await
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
