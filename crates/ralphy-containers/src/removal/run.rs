//! The order of a removal: containers, then networks, volumes and images. A failure of
//! one item does not end the others.

use std::time::Duration;

use bollard::models::ImageSummary;

use super::blocked::{tags, Going};
use super::plan::plan;
use super::progress::{Kept, Outcome};
use super::seen::Seen;
use super::{ConfirmedItem, Facts, Halt, HaltNow, ItemKind, KeptWhy};
use super::{RemovalItem, RemovalProgress, RemovalTarget};
use crate::shown::plain_id;
use crate::{Engine, EngineError, EngineKind, TunnelCommand};

/// One removal, with how it reaches its engine.
#[derive(Clone, Copy)]
pub(super) struct Run<'a> {
    pub(super) engine: &'a Engine,
    pub(super) kind: EngineKind,
    /// The command-line program of the engine.
    pub(super) program: Option<&'a TunnelCommand>,
    pub(super) target: &'a RemovalTarget,
    pub(super) progress: &'a RemovalProgress,
    pub(super) halt: HaltNow<'a>,
}

impl Run<'_> {
    /// The time ends every step: what was begun then is unknown, and the rest is kept.
    pub(super) async fn within(&self, limit: Option<Duration>) -> Result<(), EngineError> {
        let steps = Box::pin(self.steps());
        match limit {
            Some(limit) => tokio::time::timeout(limit, steps).await.unwrap_or(Ok(())),
            None => steps.await,
        }
    }

    /// Whether what runs must be cut short too.
    pub(super) fn is_ending(&self) -> bool {
        (self.halt)() == Some(Halt::Ending)
    }

    async fn steps(&self) -> Result<(), EngineError> {
        let is_confirmed = |kind: &ItemKind| !self.progress.waiting(*kind).is_empty();
        let kinds: Vec<ItemKind> = ItemKind::EVERY.into_iter().filter(is_confirmed).collect();
        let seen = self.seen(&kinds, Facts::default()).await?;
        self.sort_out(&seen);
        let mut facts = self.containers(seen).await;
        for kind in [ItemKind::Network, ItemKind::Volume, ItemKind::Image] {
            for item in self.in_order(kind) {
                if (self.halt)().is_some() {
                    return Ok(());
                }
                facts = self.object(&item, facts).await;
            }
        }
        Ok(())
    }

    pub(super) async fn seen(&self, asked: &[ItemKind], facts: Facts) -> Result<Seen, EngineError> {
        let engine = self.engine;
        engine.seen(self.kind, self.target, asked, facts).await
    }

    /// A parent image waits for the image that takes it along.
    fn in_order(&self, kind: ItemKind) -> Vec<ConfirmedItem> {
        let mut items = self.progress.waiting(kind);
        items.sort_by_key(|item| kind == ItemKind::Image && item.tags.is_empty());
        items
    }

    /// Ends the turn of each confirmed item that the plan of now does not let go.
    fn sort_out(&self, seen: &Seen) {
        let plan = plan(seen, self.target).items;
        self.progress.name(&plan);
        for kind in ItemKind::EVERY {
            for item in self.progress.waiting(kind) {
                let of_plan = plan
                    .iter()
                    .find(|one| (one.kind, &one.id) == (kind, &item.id));
                let outcome = match of_plan {
                    Some(one) => kept_by_plan(one, &item).map(Outcome::Kept),
                    None if is_there(seen, &item) => Some(Outcome::Kept(KeptWhy::NotPart.into())),
                    None => Some(Outcome::Removed),
                };
                if let Some(outcome) = outcome {
                    self.progress.end(&item, outcome);
                }
            }
        }
    }

    /// The next step of an object, after a new look at what this one step needs.
    async fn object(&self, item: &ConfirmedItem, facts: Facts) -> Facts {
        let seen = match self.seen(&[item.kind], facts).await {
            Ok(seen) => seen,
            Err(error) => {
                self.progress.end(item, self.not_read(item, &error));
                return Facts::default();
            }
        };
        let outcome = match self.kept_now(&seen, item) {
            Some(outcome) => outcome,
            None if (self.halt)().is_some() => return seen.facts,
            None if item.kind == ItemKind::Volume && self.kind == EngineKind::Podman => {
                self.podman_volume(item).await
            }
            None => {
                self.progress.begin(item);
                let image = seen.image(&item.id);
                for parent in image.into_iter().flat_map(|one| seen.parents_that_go(one)) {
                    let id = plain_id(&parent.id);
                    self.progress.take_along(ItemKind::Image, id);
                }
                self.remove(item).await
            }
        };
        self.progress.end(item, outcome);
        seen.facts
    }

    /// What is known of `item` when the engine cannot be read right before its step.
    pub(super) fn not_read(&self, item: &ConfirmedItem, error: &EngineError) -> Outcome {
        if self.progress.is_taken(item) {
            return Outcome::Unknown;
        }
        Outcome::Kept(Kept::not_read(error))
    }

    /// The second check: what changed since the plan, or since another step. Every
    /// container counts here, also one of the target: it is still there.
    fn kept_now(&self, seen: &Seen, item: &ConfirmedItem) -> Option<Outcome> {
        let nothing = Going::new();
        let id = &item.id;
        let kept = match item.kind {
            // A container has its own steps.
            ItemKind::Container => return None,
            ItemKind::Network => seen
                .network(id)
                .map(|one| seen.network_blocked(one, &nothing).map(Kept::from)),
            ItemKind::Volume => seen.volume(id).map(|one| {
                let changed = seen.is_another(item).then(|| KeptWhy::Changed.into());
                changed.or_else(|| seen.volume_blocked(one, &nothing).map(Kept::from))
            }),
            ItemKind::Image => seen
                .image(id)
                .map(|image| self.image_kept(seen, item, image)),
        };
        match kept {
            None => Some(Outcome::Removed),
            Some(kept) => kept.map(Outcome::Kept),
        }
    }

    fn image_kept(&self, seen: &Seen, item: &ConfirmedItem, image: &ImageSummary) -> Option<Kept> {
        if !has_tags(item, &tags(image)) {
            return Some(KeptWhy::Changed.into());
        }
        let mut parents = seen.parents_that_go(image).into_iter();
        let is_known = |parent: &ImageSummary| {
            let id = plain_id(&parent.id);
            self.progress.confirmed(ItemKind::Image, id).is_some()
        };
        if !parents.all(is_known) {
            return Some(KeptWhy::NotConfirmed.into());
        }
        let blocked = seen.image_blocked(image, &Going::new());
        blocked.map(Kept::from)
    }
}

fn kept_by_plan(one: &RemovalItem, item: &ConfirmedItem) -> Option<Kept> {
    // The step that takes a volume looks if it is the confirmed one.
    if item.kind == ItemKind::Image && !has_tags(item, &one.tags) {
        return Some(KeptWhy::Changed.into());
    }
    // It goes with another one, whose own step asks if both were confirmed.
    if one.offered || one.goes_with.is_some() {
        return None;
    }
    let why = one.why.unwrap_or(KeptWhy::NotPart);
    Some(Kept {
        used_by: one.used_by.clone(),
        ..why.into()
    })
}

/// Whether the operator confirmed exactly these `tags`, which are in order.
fn has_tags(item: &ConfirmedItem, tags: &[String]) -> bool {
    let mut confirmed = item.tags.clone();
    confirmed.sort();
    confirmed == tags
}

fn is_there(seen: &Seen, item: &ConfirmedItem) -> bool {
    let id = &item.id;
    match item.kind {
        ItemKind::Container => {
            let mut ids = seen.containers.iter().map(|one| one.id.as_ref());
            ids.any(|own| own == Some(id))
        }
        ItemKind::Network => seen.network(id).is_some(),
        ItemKind::Volume => seen.volume(id).is_some(),
        ItemKind::Image => seen.image(id).is_some(),
    }
}
