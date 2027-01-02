//! What the audit line of an Engine verb names (ADR-0105 D10).

use ralphy_containers::{ConfirmedItem, ItemKind, RemovalTarget};

use crate::audit::{clip, Event, RemovedCounts};

/// The names of one list in a line. The rest is a count.
const MOST_NAMES: usize = 50;

/// The engine of a verb, and what the verb is of.
#[derive(Debug, Clone)]
pub(crate) struct EngineNamed {
    engine: String,
    target: String,
    tags: Vec<String>,
    volumes: Vec<String>,
    images: Vec<String>,
    networks: Vec<String>,
    containers: Vec<String>,
    items: Option<RemovedCounts>,
}

impl EngineNamed {
    pub(crate) fn new(engine: &str, target: &str) -> Self {
        Self {
            engine: clip(engine),
            target: clip(target),
            tags: Vec::new(),
            volumes: Vec::new(),
            images: Vec::new(),
            networks: Vec::new(),
            containers: Vec::new(),
            items: None,
        }
    }

    /// What the operator confirmed for a removal of `target`: a volume by its name, and an
    /// image by its ID, so that each can be found when it is missed.
    pub(crate) fn removing(mut self, target: &RemovalTarget, items: &[ConfirmedItem]) -> Self {
        let is_image =
            |item: &&ConfirmedItem| matches!(target, RemovalTarget::Image(id) if *id == item.id);
        // Each tag passed the grammar of an image name before the verb was taken.
        let own = items.iter().find(is_image);
        self.tags = listed(own.into_iter().flat_map(|item| &item.tags));
        let of = |kind| items.iter().filter(move |item| item.kind == kind);
        self.volumes = listed(of(ItemKind::Volume).map(|item| &item.id));
        // The target of the line is that image.
        if !matches!(target, RemovalTarget::Image(_)) {
            self.images = listed(of(ItemKind::Image).map(|item| &item.id));
        }
        self.networks = listed(of(ItemKind::Network).map(|item| &item.id));
        let count = |kind| of(kind).count();
        self.items = Some(RemovedCounts {
            container: count(ItemKind::Container),
            network: count(ItemKind::Network),
            volume: count(ItemKind::Volume),
            image: count(ItemKind::Image),
        });
        self
    }

    /// The names of the containers, when the verb is of several.
    pub(crate) fn with_containers(mut self, names: &[String]) -> Self {
        self.containers = listed(names.iter());
        self
    }

    pub(super) fn write_in(self, event: &mut Event) {
        event.engine = Some(self.engine);
        event.target = Some(self.target);
        event.tags = self.tags;
        event.volumes = self.volumes;
        event.images = self.images;
        event.networks = self.networks;
        event.containers = self.containers;
        event.items = self.items;
    }
}

/// The first names, and then how many more there are.
fn listed<'a>(mut names: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut first: Vec<String> = names.by_ref().take(MOST_NAMES).cloned().collect();
    let more = names.count();
    if more > 0 {
        first.push(format!("and {more} more"));
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_ends_with_a_count() {
        let of = |kind, count: usize| {
            let item = move |n| ConfirmedItem {
                kind,
                id: format!("n{n}"),
                tags: Vec::new(),
                created: None,
            };
            (0..count).map(item)
        };
        let project = RemovalTarget::Project("shop".to_owned());
        let items: Vec<_> = of(ItemKind::Volume, 50)
            .chain(of(ItemKind::Image, 53))
            .collect();
        let named = EngineNamed::new("e1", "shop").removing(&project, &items);
        let first: Vec<String> = (0..50).map(|n| format!("n{n}")).collect();
        assert_eq!(named.volumes, first);
        assert_eq!(named.images[..50], first);
        assert_eq!(named.images[50..], ["and 3 more"]);

        let image = RemovalTarget::Image("n0".to_owned());
        let mut own: Vec<_> = of(ItemKind::Image, 1).collect();
        own[0].tags = (0..51).map(|n| format!("n{n}")).collect();
        let named = EngineNamed::new("e1", "n0").removing(&image, &own);
        assert_eq!(named.tags[..50], first);
        assert_eq!(named.tags[50..], ["and 1 more"]);
    }
}
