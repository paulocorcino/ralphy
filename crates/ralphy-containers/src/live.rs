//! What an engine says while a page shows it (ADR-0105 D13, D14): its events, and
//! the load of its containers.

use std::future::ready;

use bollard::models::{ContainerStatsResponse, EventMessage, EventMessageTypeEnum as Kind};
use bollard::query_parameters::{EventsOptions, ListContainersOptions, StatsOptions};
use futures_util::stream::{BoxStream, StreamExt as _};

use crate::{shown, ContainerState, Engine, EngineCause, EngineError, LoadSample};

impl Engine {
    /// One item for each change of a container, an image, a volume or a network,
    /// from now on. The stream has no time limit: only a `ping` tells an engine
    /// with no change from one that is gone.
    pub fn changes(&self) -> BoxStream<'_, Result<(), EngineError>> {
        let events = self.docker().events(None::<EventsOptions>);
        events
            .filter_map(|event| {
                ready(match event {
                    Ok(event) => is_change(&event).then_some(Ok(())),
                    Err(error) => Some(Err(EngineError::of(&error))),
                })
            })
            .boxed()
    }

    /// The load of the running containers, at most `Limits::sampled` of them.
    /// `previous` is the sample before this one, which the CPU percent needs.
    pub async fn load(&self, previous: Option<&LoadSample>) -> Result<LoadSample, EngineError> {
        let mut sample = LoadSample::default();
        for id in self.running().await? {
            let error = match self.stats(&id).await {
                Ok(stats) => {
                    shown::container_load(&mut sample, id, &stats, previous);
                    continue;
                }
                Err(error) => error,
            };
            // The container ended after the list was read, or only its answer is
            // not readable: the others still have their load.
            let is_of_one = matches!(
                error.cause(),
                EngineCause::Refused { .. } | EngineCause::BadAnswer
            );
            if !is_of_one {
                return Err(error);
            }
        }
        Ok(sample)
    }

    async fn running(&self) -> Result<Vec<String>, EngineError> {
        let only_running = None::<ListContainersOptions>;
        let listed = self
            .call(self.docker().list_containers(only_running))
            .await?;
        let running = listed
            .into_iter()
            .filter(|container| shown::state(container.state) == ContainerState::Running);
        Ok(running
            .filter_map(|container| container.id)
            .take(self.limits().sampled)
            .collect())
    }

    async fn stats(&self, id: &str) -> Result<ContainerStatsResponse, EngineError> {
        // Without `one_shot` the engine takes a second for each container.
        let once = StatsOptions {
            stream: false,
            one_shot: true,
        };
        let mut answers = self.docker().stats(id, Some(once));
        let answer = self.call(async { answers.next().await.transpose() });
        answer.await?.ok_or_else(|| EngineCause::BadAnswer.into())
    }
}

/// Whether a list that a page shows may differ after `event`. A health check
/// starts a command in its container every few seconds, and that changes nothing.
fn is_change(event: &EventMessage) -> bool {
    let shown = matches!(
        event.typ,
        Some(Kind::CONTAINER | Kind::IMAGE | Kind::VOLUME | Kind::NETWORK)
    );
    let action = event.action.as_deref().unwrap_or_default();
    shown && !action.starts_with("exec")
}
