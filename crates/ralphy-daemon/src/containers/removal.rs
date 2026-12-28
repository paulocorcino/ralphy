//! The removal of a container, a compose project or an image (ADR-0105 D10, D16): the
//! shape of what a page confirms, its plan, and the removal.

use std::sync::Arc;

use ralphy_containers::{ConfirmedItem, EngineCause, ImageReference, ItemKind};
use ralphy_containers::{RemovalItem, RemovalProgress, RemovalReport, RemovalTarget};
use serde_json::Value;

use super::{Containers, Ending, EngineKey, NotDone, ObjectId, OneRead};

/// The most items that one removal takes, and the most tags of one of them.
const MOST_ITEMS: usize = 500;
const MOST_TAGS: usize = 100;
/// The longest name of a compose project.
const LONGEST_PROJECT: usize = 255;

/// What a removal is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Container,
    Project,
    Image,
}

impl TargetKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Container => "container",
            Self::Project => "project",
            Self::Image => "image",
        }
    }

    /// The target `id`, or `None` for a text that no such target has.
    pub(crate) fn target(self, id: &str) -> Option<RemovalTarget> {
        let whole = || Some(ObjectId::parse(id)?.as_str().to_owned());
        match self {
            Self::Container => Some(RemovalTarget::Container(whole()?)),
            Self::Image => Some(RemovalTarget::Image(whole()?)),
            Self::Project => {
                let fits = (1..=LONGEST_PROJECT).contains(&id.len());
                let fits = fits && !id.chars().any(char::is_control);
                fits.then(|| RemovalTarget::Project(id.to_owned()))
            }
        }
    }
}

/// The items that a page confirmed for `target`, each one in its shape and there once.
pub(crate) fn confirmed(target: &RemovalTarget, items: &Value) -> Option<Vec<ConfirmedItem>> {
    let listed = items.as_array()?;
    if listed.is_empty() || listed.len() > MOST_ITEMS {
        return None;
    }
    let read = |item: &Value| serde_json::from_value::<ConfirmedItem>(item.clone()).ok();
    let items: Vec<ConfirmedItem> = listed.iter().map(read).collect::<Option<_>>()?;
    let mut seen = std::collections::HashSet::new();
    let fit = items
        .iter()
        .all(|item| is_of(target, item) && seen.insert((item.kind, item.id.as_str())));
    fit.then_some(items)
}

/// Whether `item` can be a part of `target`, with an ID of its kind.
fn is_of(target: &RemovalTarget, item: &ConfirmedItem) -> bool {
    let has_id = match item.kind {
        ItemKind::Container | ItemKind::Network | ItemKind::Image => {
            ObjectId::parse(&item.id).is_some()
        }
        ItemKind::Volume => ObjectId::volume_name(&item.id).is_some(),
    };
    let is_part = match target {
        RemovalTarget::Container(id) => item.kind != ItemKind::Container || item.id == *id,
        RemovalTarget::Project(_) => true,
        RemovalTarget::Image(_) => item.kind == ItemKind::Image,
    };
    let tags = &item.tags;
    let has_tags = tags.is_empty() || item.kind == ItemKind::Image;
    let tags_fit = tags.len() <= MOST_TAGS && tags.iter().all(|tag| is_tag(tag));
    has_id && is_part && has_tags && tags_fit
}

fn is_tag(tag: &str) -> bool {
    ImageReference::parse(tag).is_some()
}

/// The plan, as the route gives it beside what was asked.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Plan {
    items: Vec<RemovalItem>,
}

impl Containers {
    /// What a removal of `target` in `engine` can take now.
    pub(crate) async fn removal_plan(
        &self,
        engine: &EngineKey,
        target: &RemovalTarget,
    ) -> anyhow::Result<OneRead<Plan>> {
        let read = self.read_one(engine, async |kind, client| {
            let items = client.removal_plan(kind, target).await?;
            Ok(Plan { items })
        });
        Ok(match read.await? {
            OneRead::Ready(Plan { items }) if items.is_empty() => match target {
                RemovalTarget::Container(_) => OneRead::NoContainer,
                RemovalTarget::Project(_) | RemovalTarget::Image(_) => OneRead::NoObject,
            },
            read @ (OneRead::Ready(_)
            | OneRead::NoContainer
            | OneRead::NoObject
            | OneRead::NoEngine
            | OneRead::NotRead { .. }
            | OneRead::Off) => read,
        })
    }

    /// Removes what is confirmed of `target` in `engine`. An error says that nothing was
    /// begun.
    pub(crate) async fn remove(
        &self,
        engine: &EngineKey,
        target: &RemovalTarget,
        items: &[ConfirmedItem],
    ) -> Result<RemovalReport, NotDone> {
        self.may_begin()?;
        let (row, _) = self.reached(engine).await?;
        let (engine, target) = (engine.as_str().to_owned(), target.clone());
        let progress = Arc::new(RemovalProgress::of(items.to_vec()));
        let (ending, known) = (self.ending.clone(), self.feed.known());
        // A page that goes away drops this call, and a half removal helps nobody.
        let task = Arc::clone(&progress);
        let done = tokio::spawn(async move {
            let done = to_its_end(row.found(), &target, &task, ending).await;
            known.send_modify(|known| known.change(Some(engine)));
            done
        });
        let done = done.await.unwrap_or_else(|stopped| {
            tracing::warn!(%stopped, "a removal stopped");
            Ok(())
        });
        done?;
        Ok(progress.report(self.ending.has_begun()))
    }
}

/// The removal, also while the daemon stops, but not longer than the stop waits. What is
/// cut then stays in `progress` as begun.
async fn to_its_end(
    engine: &ralphy_containers::FoundEngine,
    target: &RemovalTarget,
    progress: &RemovalProgress,
    ending: Ending,
) -> Result<(), ralphy_containers::EngineError> {
    let is_ending = || ending.has_begun();
    if is_ending() {
        return Err(EngineCause::Ending.into());
    }
    let removing = Box::pin(engine.remove(target, progress, &is_ending));
    let done = ending.clone().or_cut(removing).await;
    done.unwrap_or_else(|| {
        tracing::warn!("the stop of the daemon cut a removal");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_items_of_the_target_are_taken() {
        let id = "0a".repeat(32);
        let other = "0b".repeat(32);
        let own = json!({ "kind": "container", "id": id });
        let volume = json!({ "kind": "volume", "id": "data" });
        let image = json!({ "kind": "image", "id": id, "tags": ["app:1"] });
        let of = |kind: TargetKind, items: Value| {
            let target = kind.target(&id).expect("an ID fits each kind");
            confirmed(&target, &items).map(|items| items.len())
        };
        let container = TargetKind::Container;
        assert_eq!(of(container, json!([own, volume, image])), Some(3));
        assert_eq!(of(TargetKind::Image, json!([image])), Some(1));
        let another = json!({ "kind": "container", "id": other });
        assert_eq!(of(TargetKind::Project, json!([own, another])), Some(2));
        let many = |n: usize| {
            let volume = |n| json!({ "kind": "volume", "id": format!("v{n}") });
            Value::from((0..n).map(volume).collect::<Vec<_>>())
        };
        assert_eq!(of(container, many(500)), Some(500));

        for items in [
            json!(null),
            json!([]),
            json!([own, own]),
            json!([another]),
            json!([{ "kind": "pod", "id": id }]),
            json!([{ "kind": "volume", "id": "-f" }]),
            json!([{ "kind": "volume", "id": "a/b" }]),
            json!([{ "kind": "volume", "id": "a".repeat(256) }]),
            json!([{ "kind": "network", "id": "shop_default" }]),
            json!([{ "kind": "volume", "id": "data", "tags": ["app:1"] }]),
            json!([{ "kind": "image", "id": id, "tags": ["--force"] }]),
            json!([{ "kind": "image", "id": id, "tags": vec!["a:1"; 101] }]),
            json!([{ "kind": "volume", "id": "data", "force": true }]),
            many(501),
        ] {
            assert_eq!(of(container, items.clone()), None, "{items}");
        }
        assert_eq!(of(TargetKind::Image, json!([volume])), None);
        assert_eq!(TargetKind::Container.target("shop-db-1"), None);
        assert_eq!(TargetKind::Project.target("a\nb"), None);
        assert_eq!(TargetKind::Project.target(""), None);
    }
}
