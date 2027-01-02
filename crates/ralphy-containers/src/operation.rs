//! The operations on one container (ADR-0105 D10).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bollard::models::ContainerInspectResponse;
use bollard::query_parameters::{
    RestartContainerOptions, StartContainerOptions, StopContainerOptions,
};
use tokio::time::Instant;

use crate::client::within;
use crate::shown::is_removed_when_it_stops;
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

/// Whether the process that asks is at its end: a new operation does not begin then.
pub type IsEnding<'a> = &'a (dyn Fn() -> bool + Sync);

/// How an operation reaches the container `id`.
#[derive(Clone, Copy)]
struct Operated<'a> {
    kind: EngineKind,
    /// The command-line program of the engine.
    program: Option<&'a TunnelCommand>,
    id: &'a str,
    until: Instant,
    is_ending: IsEnding<'a>,
    /// Set when a restart stopped the container and still has to start it.
    left_stopped: &'a AtomicBool,
}

impl Operated<'_> {
    /// Asked right before the first call that changes the container.
    fn may_begin(&self) -> Result<(), EngineError> {
        if (self.is_ending)() {
            return Err(EngineCause::Ending.into());
        }
        Ok(())
    }
}

impl FoundEngine {
    /// Does `operation` on the container `id`, unless this process `is_ending`. While a
    /// restart has stopped the container and not started it, `left_stopped` is true: a
    /// caller that drops the restart reads it there.
    pub async fn operate(
        &self,
        id: &str,
        operation: ContainerOperation,
        is_ending: IsEnding<'_>,
        left_stopped: &AtomicBool,
    ) -> Result<(), EngineError> {
        let Some((engine, facts)) = self.answered() else {
            return Err(EngineCause::NotReachable.into());
        };
        let on = Operated {
            kind: facts.kind,
            program: self.program(),
            id,
            until: Instant::now() + engine.limits().longest_operation,
            is_ending,
            left_stopped,
        };
        engine.operate_on(on, operation).await
    }
}

impl Engine {
    /// Does `operation` on the container `id` of an engine of this `kind`, whose
    /// command-line program is `program`: only WSL containers need it. To start one that
    /// runs, or to stop one that does not, is no error.
    pub async fn operate(
        &self,
        (kind, program): (EngineKind, Option<&TunnelCommand>),
        id: &str,
        operation: ContainerOperation,
        is_ending: IsEnding<'_>,
    ) -> Result<(), EngineError> {
        let on = Operated {
            kind,
            program,
            id,
            until: Instant::now() + self.limits().longest_operation,
            is_ending,
            left_stopped: &AtomicBool::new(false),
        };
        self.operate_on(on, operation).await
    }

    async fn operate_on(
        &self,
        on: Operated<'_>,
        operation: ContainerOperation,
    ) -> Result<(), EngineError> {
        match operation {
            ContainerOperation::Start => {
                on.may_begin()?;
                self.start(on).await
            }
            ContainerOperation::Stop => {
                // The operation itself says why a container cannot be read.
                let read = self.inspect(on.id).await.ok();
                self.stop(on, stop_time(on.kind, read.as_ref())).await
            }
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

    /// Stops a container that has `time` seconds to stop.
    async fn stop(&self, on: Operated<'_>, time: i64) -> Result<(), EngineError> {
        on.may_begin()?;
        let limit = self.limit_of(time, on.until);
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
            EngineKind::Podman | EngineKind::WslContainers => self.stop_and_start(on).await,
        }
    }

    /// Never stops a container that would then be removed, nor one of which nothing says this.
    async fn stop_and_start(&self, on: Operated<'_>) -> Result<(), EngineError> {
        let container = self.inspect(on.id).await?;
        let is_removed = is_removed_when_it_stops(on.kind, &container);
        if is_removed.ok_or(EngineCause::RemovalUnknown)? {
            return Err(EngineCause::RemovedAtStop.into());
        }
        let until = on.until.checked_sub(self.limits().start_after_stop);
        let first = Operated {
            until: until.unwrap_or(on.until),
            ..on
        };
        self.stop(first, stop_time(on.kind, Some(&container)))
            .await?;
        on.left_stopped.store(true, Ordering::Relaxed);
        self.start_again(on)
            .await
            .map_err(EngineError::after_a_stop)
    }

    async fn restart_at_once(&self, on: Operated<'_>) -> Result<(), EngineError> {
        let read = self.inspect(on.id).await.ok();
        on.may_begin()?;
        let limit = self.limit_of(stop_time(on.kind, read.as_ref()), on.until);
        // Docker reads the stop time of the container itself, and keeps one that it removes
        // when it stops (28.1.1, measured).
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

    /// How long a call that first stops the container may take: `stop` seconds
    /// and some more, and never over `until`.
    fn limit_of(&self, stop: i64, until: Instant) -> Duration {
        let rest = until.saturating_duration_since(Instant::now());
        let stop = u64::try_from(stop).map_or(Duration::MAX, Duration::from_secs);
        rest.min(stop.saturating_add(self.limits().after_stop))
    }

    /// Stops the container `id`, which is removed next, within the longest time of an
    /// operation.
    pub(crate) async fn stop_to_remove(
        &self,
        kind: EngineKind,
        id: &str,
        container: Option<&ContainerInspectResponse>,
    ) -> Result<(), EngineError> {
        let on = Operated {
            kind,
            program: None,
            id,
            until: Instant::now() + self.limits().longest_operation,
            is_ending: &|| false,
            left_stopped: &AtomicBool::new(false),
        };
        self.stop(on, stop_time(kind, container)).await
    }

    /// The client's own limit is that of a read, so `limit` replaces it.
    pub(crate) fn docker_within(&self, limit: Duration) -> bollard::Docker {
        let docker = self.docker().clone();
        docker.with_timeout(limit + Duration::from_secs(1))
    }
}

/// The seconds that `container` has to stop, below 0 for no end.
fn stop_time(kind: EngineKind, container: Option<&ContainerInspectResponse>) -> i64 {
    let config = container.and_then(|container| container.config.as_ref());
    config
        .and_then(|config| config.stop_timeout)
        .unwrap_or_else(|| usual_stop(kind))
}
