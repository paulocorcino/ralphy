//! The containers of a removal: each one is stopped and then removed.

use bollard::models::ContainerSummary;
use bollard::query_parameters::RemoveContainerOptions;
use futures_util::future::join_all;

use super::blocked::{has_to_stop, Going};
use super::plan::going;
use super::progress::{Kept, Outcome};
use super::run::Run;
use super::seen::Seen;
use super::{ConfirmedItem, Facts, ItemKind, KeptWhy};
use crate::client::within;
use crate::{EngineCause, EngineError};

/// The containers that are stopped at the same time: a program may take all its stop time.
const AT_ONCE: usize = 8;

impl Run<'_> {
    /// Each round first takes the containers that no waiting one needs. The state is read
    /// again before each round.
    pub(super) async fn containers(&self, mut seen: Seen) -> Facts {
        loop {
            let waiting = self.progress.waiting(ItemKind::Container);
            if waiting.is_empty() || (self.halt)().is_some() {
                return seen.facts;
            }
            let round = next_round(&seen, &waiting);
            join_all(round.into_iter().map(|item| self.container(&seen, item))).await;
            if self.progress.waiting(ItemKind::Container).is_empty() {
                return seen.facts;
            }
            seen = match self.look_again(seen.facts).await {
                Some(seen) => seen,
                None => return Facts::default(),
            };
        }
    }

    /// `None` when the engine cannot be read: every container that waits is kept then.
    async fn look_again(&self, facts: Facts) -> Option<Seen> {
        match self.seen(&[ItemKind::Container], facts).await {
            Ok(seen) => Some(seen),
            Err(error) => {
                for item in self.progress.waiting(ItemKind::Container) {
                    self.progress.end(&item, self.not_read(&item, &error));
                }
                None
            }
        }
    }

    async fn container(&self, seen: &Seen, item: &ConfirmedItem) {
        let mut listed = seen.containers.iter();
        let Some(one) = listed.find(|one| one.id.as_ref() == Some(&item.id)) else {
            return self.progress.end(item, Outcome::Removed);
        };
        let outcome = match self.volumes_to_go(seen, one) {
            Err(kept) => Outcome::Kept(kept),
            Ok(volumes) => {
                self.progress.begin(item);
                for name in volumes {
                    self.progress.take_along(ItemKind::Volume, name);
                }
                self.stop_and_remove(seen, item, one).await
            }
        };
        self.progress.end(item, outcome);
    }

    /// The volumes that go with the stop of `one`, or why it is kept. A stop of a container
    /// made with `--rm` cannot be taken back, so everything that goes with it is confirmed
    /// before the stop.
    fn volumes_to_go<'a>(
        &self,
        seen: &Seen,
        one: &'a ContainerSummary,
    ) -> Result<Vec<&'a str>, Kept> {
        let own: Vec<&ContainerSummary> = seen.of(self.target).collect();
        let going = going(seen, &own);
        let id = one.id.as_deref().unwrap_or_default();
        if let Some(blocked) = seen.container_blocked(id, &Going::new()) {
            return Err(blocked.into());
        }
        if !seen.goes_at_stop(one) {
            return Ok(Vec::new());
        }
        let volumes = seen.volumes_that_go(one, &going)?;
        for name in &volumes {
            let item = self.progress.confirmed(ItemKind::Volume, name);
            let item = item.ok_or(KeptWhy::NotConfirmed)?;
            if seen.is_another(&item) {
                return Err(KeptWhy::Changed.into());
            }
        }
        Ok(volumes)
    }

    async fn stop_and_remove(
        &self,
        seen: &Seen,
        item: &ConfirmedItem,
        one: &ContainerSummary,
    ) -> Outcome {
        if has_to_stop(one) {
            let inspected = seen.facts.inspected.get(&item.id);
            let stop = self.engine.stop_to_remove(self.kind, &item.id, inspected);
            if let Err(error) = stop.await {
                return self.after(&error, item).await;
            }
            self.progress.stopped(item);
            if let Some(outcome) = self.gone_by_its_stop(seen, item, one).await {
                return outcome;
            }
            if self.is_ending() {
                return Outcome::Kept(KeptWhy::Stopping.into());
            }
        }
        let done = self.delete_container(&item.id).await;
        self.after_delete(done, item).await
    }

    /// What became of a container that its stop may remove. `None` when a removal is still
    /// needed: the engine kept it, and never said that it would not.
    async fn gone_by_its_stop(
        &self,
        seen: &Seen,
        item: &ConfirmedItem,
        one: &ContainerSummary,
    ) -> Option<Outcome> {
        if !seen.goes_at_stop(one) {
            return None;
        }
        match self.is_there_in_time(item).await {
            Ok(false) => Some(Outcome::Removed),
            Ok(true) if seen.said_of_stop(one).is_none() => None,
            Ok(true) | Err(_) => Some(Outcome::Unknown),
        }
    }

    async fn delete_container(&self, id: &str) -> Result<(), EngineError> {
        let limit = self.engine.limits().operation;
        let docker = self.engine.docker_within(limit);
        // `v` is the anonymous volumes and `force` a kill: neither is ever set.
        let options = None::<RemoveContainerOptions>;
        within(limit, docker.remove_container(id, options)).await
    }

    pub(super) async fn after_delete(
        &self,
        done: Result<(), EngineError>,
        item: &ConfirmedItem,
    ) -> Outcome {
        match done {
            Ok(()) => Outcome::Removed,
            Err(error) if *error.cause() == (EngineCause::Refused { status: 404 }) => {
                Outcome::Removed
            }
            Err(error) => self.after(&error, item).await,
        }
    }
}

fn next_round<'a>(seen: &Seen, waiting: &'a [ConfirmedItem]) -> Vec<&'a ConfirmedItem> {
    let is_free = |item: &&ConfirmedItem| {
        let mut others = waiting.iter();
        !others.any(|other| seen.needs(&other.id, &item.id))
    };
    let mut round: Vec<&ConfirmedItem> = waiting.iter().filter(is_free).collect();
    if round.is_empty() {
        // No engine lets two containers need each other.
        round = waiting.iter().collect();
    }
    round.truncate(AT_ONCE);
    round
}
