//! The one client of every engine.

use std::future::Future;
use std::time::Duration;

use bollard::errors::Error as ClientError;
use bollard::Docker;

use crate::{shown, EngineCause, EngineError, EngineFacts, EngineKind, Limits, Transport};

/// An engine that negotiated its API version and answered a `ping`. There is no
/// way to hold one that has not (ADR-0105 D3).
#[derive(Debug, Clone)]
pub struct Engine {
    docker: Docker,
    transport: Transport,
    limits: Limits,
}

impl Engine {
    pub async fn connect(transport: Transport, limits: Limits) -> Result<Self, EngineError> {
        let fresh = transport
            .client(&limits)
            .map_err(|error| EngineError::of(&error))?;
        let health = match transport {
            Transport::Socket(_) => limits.socket_health,
            Transport::EngineTunnel(_) => limits.tunnel_health,
        };
        let docker = within(health, async {
            // The version comes from `/version`: Docker 28 refuses even a `ping`
            // of a newer client, and Podman 3.4 accepts one it cannot serve.
            let docker = fresh.negotiate_version().await?;
            docker.ping().await?;
            Ok(docker)
        })
        .await?;
        Ok(Self {
            docker,
            transport,
            limits,
        })
    }

    /// What the engine says about itself.
    pub async fn facts(&self) -> Result<EngineFacts, EngineError> {
        let version = self.call(self.docker.version()).await?;
        let info = self.call(self.docker.info()).await?;
        let kind = EngineKind::of(&version, &self.transport);
        Ok(shown::facts(kind, info))
    }

    /// Whether the engine answers now.
    pub async fn ping(&self) -> Result<(), EngineError> {
        self.call(self.docker.ping()).await.map(drop)
    }

    /// One call of this engine, ended at the call limit.
    pub(crate) async fn call<T>(
        &self,
        answer: impl Future<Output = Result<T, ClientError>>,
    ) -> Result<T, EngineError> {
        within(self.limits.call, answer).await
    }

    pub(crate) fn docker(&self) -> &Docker {
        &self.docker
    }

    pub(crate) fn transport(&self) -> &Transport {
        &self.transport
    }

    pub(crate) fn limits(&self) -> &Limits {
        &self.limits
    }
}

/// The answer, body included: the limit of `bollard` ends at the headers.
pub(crate) async fn within<T>(
    limit: Duration,
    answer: impl Future<Output = Result<T, ClientError>>,
) -> Result<T, EngineError> {
    match tokio::time::timeout(limit, answer).await {
        Ok(answer) => answer.map_err(|error| EngineError::of(&error)),
        Err(_elapsed) => Err(EngineCause::TimedOut.into()),
    }
}
