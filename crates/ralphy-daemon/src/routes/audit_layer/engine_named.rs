//! What the audit line of an Engine verb names (ADR-0105 D10).

use ralphy_containers::{ConfirmedItem, ItemKind, RemovalTarget};

use crate::audit::{clip, Event, RemovedCounts};

/// The engine of a verb, and what the verb is of.
#[derive(Debug, Clone)]
pub(crate) struct EngineNamed {
    engine: String,
    target: String,
    tags: Vec<String>,
    volumes: Vec<String>,
    items: Option<RemovedCounts>,
}

impl EngineNamed {
    pub(crate) fn new(engine: &str, target: &str) -> Self {
        Self {
            engine: clip(engine),
            target: clip(target),
            tags: Vec::new(),
            volumes: Vec::new(),
            items: None,
        }
    }

    /// What the operator confirmed for a removal of `target`: a volume by its name, so that
    /// it can be found when its data is missed.
    pub(crate) fn removing(mut self, target: &RemovalTarget, items: &[ConfirmedItem]) -> Self {
        let is_image =
            |item: &&ConfirmedItem| matches!(target, RemovalTarget::Image(id) if *id == item.id);
        // Each tag passed the grammar of an image name before the verb was taken.
        let own = items.iter().find(is_image);
        self.tags = own.map_or_else(Vec::new, |item| item.tags.clone());
        let volumes = items.iter().filter(|item| item.kind == ItemKind::Volume);
        self.volumes = volumes.map(|item| item.id.clone()).collect();
        let count = |kind| items.iter().filter(|item| item.kind == kind).count();
        self.items = Some(RemovedCounts {
            container: count(ItemKind::Container),
            network: count(ItemKind::Network),
            volume: count(ItemKind::Volume),
            image: count(ItemKind::Image),
        });
        self
    }

    pub(super) fn write_in(self, event: &mut Event) {
        event.engine = Some(self.engine);
        event.target = Some(self.target);
        event.tags = self.tags;
        event.volumes = self.volumes;
        event.items = self.items;
    }
}
