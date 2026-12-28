//! The containers of a removal: each one is stopped and then removed.

use bollard::models::{ContainerInspectResponse, ContainerSummary};
use bollard::query_parameters::RemoveContainerOptions;
use futures_util::future::join_all;

use super::blocked::{has_to_stop, Going};
use super::plan::going;
use super::progress::{Kept, Outcome};
use super::run::Run;
use super::seen::Seen;
use super::{ConfirmedItem, ItemKind, KeptWhy};
use crate::client::within;
use crate::{EngineCause, EngineError};

/// The containers that are stopped at the same time: a program may take all its stop time.
const AT_ONCE: usize = 8;

impl Run<'_> {
    /// Each round first takes the containers that no waiting one needs. The state is read
    /// again before each round.
    pub(super) async fn containers(&self, mut seen: Seen) {
        loop {
            let waiting = self.progress.waiting(ItemKind::Container);
            if waiting.is_empty() || (self.is_ending)() {
                return;
            }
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
            join_all(round.into_iter().map(|item| self.container(&seen, item))).await;
            seen = match self.engine.seen(self.kind, self.target).await {
                Ok(seen) => seen,
                Err(error) => return self.not_read(&error),
            };
        }
    }

    fn not_read(&self, error: &EngineError) {
        for item in self.progress.waiting(ItemKind::Container) {
            let kept = Kept {
                text: error.text().cloned(),
                ..KeptWhy::NotRead.into()
            };
            self.progress.end(&item, Outcome::Kept(kept));
        }
    }

    async fn container(&self, seen: &Seen, item: &ConfirmedItem) {
        let mut listed = seen.containers.iter();
        let one = listed.find(|one| one.id.as_ref() == Some(&item.id));
        let inspected = seen.inspected.get(&item.id);
        let outcome = match (one, inspected) {
            (Some(one), Some(inspected)) => {
                if let Some(kept) = self.container_kept(seen, one) {
                    Outcome::Kept(kept)
                } else {
                    self.progress.begin(item);
                    let goes = seen.goes_at_stop(one);
                    self.stop_and_remove(item, one, inspected, goes).await
                }
            }
            _ => Outcome::Removed,
        };
        self.progress.end(item, outcome);
    }

    /// A stop of a container made with `--rm` cannot be taken back, so everything that
    /// goes with it is confirmed before the stop.
    fn container_kept(&self, seen: &Seen, one: &ContainerSummary) -> Option<Kept> {
        let own: Vec<&ContainerSummary> = seen.of(self.target).collect();
        let going = going(seen, &own);
        let id = one.id.as_deref().unwrap_or_default();
        if let Some(blocked) = seen.container_blocked(id, &Going::new()) {
            return Some(blocked.into());
        }
        if !seen.goes_at_stop(one) {
            return None;
        }
        let volumes = match seen.volumes_that_go(one, &going) {
            Ok(volumes) => volumes,
            Err(why) => return Some(why.into()),
        };
        let mut volumes = volumes.into_iter();
        let is_confirmed = |name| self.progress.has(ItemKind::Volume, name);
        (!volumes.all(is_confirmed)).then(|| KeptWhy::NotConfirmed.into())
    }

    async fn stop_and_remove(
        &self,
        item: &ConfirmedItem,
        one: &ContainerSummary,
        inspected: &ContainerInspectResponse,
        goes_at_stop: bool,
    ) -> Outcome {
        let is_stopped = has_to_stop(one);
        if is_stopped {
            let stop = self.engine.stop_to_remove(self.kind, &item.id, inspected);
            if let Err(error) = stop.await {
                return self.after(&error, item).await;
            }
            if goes_at_stop {
                return self.gone_in_time(item).await;
            }
            if (self.is_ending)() {
                let stopped = true;
                let why = KeptWhy::Stopping.into();
                return Outcome::Kept(Kept { stopped, ..why });
            }
        }
        let done = self.delete_container(&item.id).await;
        let mut outcome = self.after_delete(done, item).await;
        if let Outcome::Kept(kept) = &mut outcome {
            kept.stopped = is_stopped;
        }
        outcome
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
