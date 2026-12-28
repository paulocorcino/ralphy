//! The order of a removal: containers, then networks, volumes and images. A failure of
//! one item does not end the others.

use super::blocked::{tags, Going};
use super::plan::plan;
use super::progress::{Kept, Outcome};
use super::seen::Seen;
use super::{ConfirmedItem, ItemKind, KeptWhy, RemovalItem, RemovalProgress, RemovalTarget};
use crate::{Engine, EngineError, EngineKind, IsEnding, TunnelCommand};

/// One removal, with how it reaches its engine.
#[derive(Clone, Copy)]
pub(super) struct Run<'a> {
    pub(super) engine: &'a Engine,
    pub(super) kind: EngineKind,
    /// The command-line program of the engine.
    pub(super) program: Option<&'a TunnelCommand>,
    pub(super) target: &'a RemovalTarget,
    pub(super) progress: &'a RemovalProgress,
    pub(super) is_ending: IsEnding<'a>,
}

impl Run<'_> {
    /// The time ends every step: what was begun then is unknown, and the rest is kept.
    pub(super) async fn whole(&self) -> Result<(), EngineError> {
        let limit = self.engine.limits().longest_operation;
        let steps = tokio::time::timeout(limit, Box::pin(self.steps()));
        steps.await.unwrap_or(Ok(()))
    }

    async fn steps(&self) -> Result<(), EngineError> {
        let seen = self.engine.seen(self.kind, self.target).await?;
        self.sort_out(&seen);
        self.containers(seen).await;
        for kind in [ItemKind::Network, ItemKind::Volume, ItemKind::Image] {
            for item in self.in_order(kind) {
                if (self.is_ending)() {
                    return Ok(());
                }
                self.object(&item).await;
            }
        }
        Ok(())
    }

    /// A parent image waits for the image that takes it along.
    fn in_order(&self, kind: ItemKind) -> Vec<ConfirmedItem> {
        let mut items = self.progress.waiting(kind);
        items.sort_by_key(|item| kind == ItemKind::Image && item.tags.is_empty());
        items
    }

    /// Ends the turn of each confirmed item that the plan of now does not let go.
    fn sort_out(&self, seen: &Seen) {
        let plan = plan(seen, self.target);
        for kind in [
            ItemKind::Container,
            ItemKind::Network,
            ItemKind::Volume,
            ItemKind::Image,
        ] {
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

    /// The next step of an object, after a new look at the engine.
    async fn object(&self, item: &ConfirmedItem) {
        let outcome = match self.engine.seen(self.kind, self.target).await {
            Ok(seen) => match self.kept_now(&seen, item) {
                Some(outcome) => outcome,
                None if (self.is_ending)() => return,
                None => {
                    self.progress.begin(item);
                    self.remove(item).await
                }
            },
            Err(error) => Outcome::Kept(Kept {
                text: error.text().cloned(),
                ..KeptWhy::NotRead.into()
            }),
        };
        self.progress.end(item, outcome);
    }

    /// The second check: what changed since the plan, or since another step.
    fn kept_now(&self, seen: &Seen, item: &ConfirmedItem) -> Option<Outcome> {
        let nothing = Going::new();
        let id = &item.id;
        let blocked = match item.kind {
            // A container has its own steps.
            ItemKind::Container => return None,
            ItemKind::Network => seen
                .network(id)
                .map(|one| seen.network_blocked(one, &nothing)),
            ItemKind::Volume => seen
                .volume(id)
                .map(|one| seen.volume_blocked(one, &nothing)),
            ItemKind::Image => {
                let image = seen.image(id);
                if let Some(image) = image {
                    if !has_tags(item, &tags(image)) {
                        return Some(Outcome::Kept(KeptWhy::Changed.into()));
                    }
                    let mut parents = seen.parents_that_go(image).into_iter();
                    let is_known = |parent: &str| self.progress.has(ItemKind::Image, parent);
                    if !parents.all(|one| is_known(crate::shown::plain_id(&one.id))) {
                        return Some(Outcome::Kept(KeptWhy::NotConfirmed.into()));
                    }
                }
                image.map(|image| seen.image_blocked(image, &nothing))
            }
        };
        match blocked {
            None => Some(Outcome::Removed),
            Some(blocked) => blocked.map(|blocked| Outcome::Kept(blocked.into())),
        }
    }
}

fn kept_by_plan(one: &RemovalItem, item: &ConfirmedItem) -> Option<Kept> {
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
