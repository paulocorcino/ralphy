//! The removal of containers, a compose project, an image, volumes or networks (ADR-0105
//! D10, D16): the
//! shape of what a page confirms, its plan, and the removal.

use std::sync::Arc;
use std::time::Duration;

use ralphy_containers::{ConfirmedItem, EngineCause, EngineError, ImageReference, ItemKind};
use ralphy_containers::{RemovalPlan, RemovalReport, RemovalTarget};
use serde_json::Value;

use super::followed::Row;
use super::removals::Turn;
use super::{Containers, EngineKey, NotDone, ObjectId, OneRead, Why};

/// The most items that one removal takes, and the most tags of one of them.
const MOST_ITEMS: usize = 500;
const MOST_TAGS: usize = 100;
/// The most containers, volumes or networks that one removal is of.
const MOST_TARGETS: usize = 100;
/// The longest name of a compose project.
const LONGEST_PROJECT: usize = 255;
/// The longest time that an engine writes for a volume.
const LONGEST_CREATED: usize = 64;

/// What a removal is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Container,
    /// Each by its ID.
    Containers,
    Project,
    Image,
    /// Each by its name.
    Volumes,
    /// Each by its ID.
    Networks,
}

impl TargetKind {
    /// What the daemon removes with no page that waits.
    pub(super) const OWNED: &[Self] = &[Self::Containers, Self::Volumes, Self::Networks];

    pub(crate) fn is_owned(self) -> bool {
        Self::OWNED.contains(&self)
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Container => "container",
            Self::Containers => "containers",
            Self::Project => "project",
            Self::Image => "image",
            Self::Volumes => "volumes",
            Self::Networks => "networks",
        }
    }

    pub(crate) fn of(target: &RemovalTarget) -> Self {
        match target {
            RemovalTarget::Container(_) => Self::Container,
            RemovalTarget::Containers(_) => Self::Containers,
            RemovalTarget::Project(_) => Self::Project,
            RemovalTarget::Image(_) => Self::Image,
            RemovalTarget::Volumes(_) => Self::Volumes,
            RemovalTarget::Networks(_) => Self::Networks,
        }
    }

    /// The target `id`, or `None` for a text that no such target has. Several IDs have a
    /// `,` between them.
    pub(crate) fn target(self, id: &str) -> Option<RemovalTarget> {
        let whole = || Some(ObjectId::parse(id)?.as_str().to_owned());
        match self {
            Self::Container => Some(RemovalTarget::Container(whole()?)),
            Self::Containers => several(id, ObjectId::parse).map(RemovalTarget::Containers),
            Self::Volumes => several(id, ObjectId::volume_name).map(RemovalTarget::Volumes),
            Self::Networks => several(id, ObjectId::parse).map(RemovalTarget::Networks),
            Self::Image => Some(RemovalTarget::Image(whole()?)),
            Self::Project => {
                let fits = (1..=LONGEST_PROJECT).contains(&id.len());
                let fits = fits && !id.chars().any(char::is_control);
                fits.then(|| RemovalTarget::Project(id.to_owned()))
            }
        }
    }
}

/// The IDs in `text`, each one there once.
fn several(text: &str, parse: fn(&str) -> Option<ObjectId>) -> Option<Vec<String>> {
    let ids = text.split(',').take(MOST_TARGETS + 1);
    let ids: Vec<String> = ids
        .map(|id| Some(parse(id)?.as_str().to_owned()))
        .collect::<Option<_>>()?;
    let different: std::collections::HashSet<&String> = ids.iter().collect();
    (ids.len() <= MOST_TARGETS && different.len() == ids.len()).then_some(ids)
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
        RemovalTarget::Containers(ids) => {
            item.kind != ItemKind::Container || ids.contains(&item.id)
        }
        RemovalTarget::Project(_) => true,
        RemovalTarget::Image(_) => item.kind == ItemKind::Image,
        RemovalTarget::Volumes(names) => item.kind == ItemKind::Volume && names.contains(&item.id),
        RemovalTarget::Networks(ids) => item.kind == ItemKind::Network && ids.contains(&item.id),
    };
    let tags = &item.tags;
    let has_tags = tags.is_empty() || item.kind == ItemKind::Image;
    let tags_fit = tags.len() <= MOST_TAGS && tags.iter().all(|tag| is_tag(tag));
    has_id && is_part && has_tags && tags_fit && created_fits(item)
}

/// Only a volume has a time, which the engine wrote in its own form.
fn created_fits(item: &ConfirmedItem) -> bool {
    item.created.as_ref().is_none_or(|created| {
        let is_time = (1..=LONGEST_CREATED).contains(&created.len())
            && created.bytes().all(|byte| byte.is_ascii_graphic());
        item.kind == ItemKind::Volume && is_time
    })
}

fn is_tag(tag: &str) -> bool {
    ImageReference::parse(tag).is_some()
}

impl Containers {
    /// What a removal of `target` in `engine` can take now.
    pub(crate) async fn removal_plan(
        &self,
        engine: &EngineKey,
        target: &RemovalTarget,
    ) -> anyhow::Result<OneRead<RemovalPlan>> {
        let read = self.read_one(engine, async |kind, client| {
            client.removal_plan(kind, target).await
        });
        Ok(match read.await? {
            OneRead::Ready(plan) if plan.items.is_empty() => match target {
                RemovalTarget::Container(_) | RemovalTarget::Containers(_) => OneRead::NoContainer,
                RemovalTarget::Project(_)
                | RemovalTarget::Image(_)
                | RemovalTarget::Volumes(_)
                | RemovalTarget::Networks(_) => OneRead::NoObject,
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
    /// begun, also because another removal runs there.
    pub(crate) async fn remove(
        &self,
        engine: &EngineKey,
        target: &RemovalTarget,
        items: &[ConfirmedItem],
    ) -> Result<RemovalReport, NotDone> {
        let (row, turn) = self.turn(engine, target, items).await?;
        let progress = Arc::clone(turn.progress());
        let target = target.clone();
        // A page that goes away drops this call, and a half removal helps nobody.
        let limit = Some(self.search.limits().longest_operation);
        let done = tokio::spawn(async move {
            let done = to_its_end(&row, &target, &turn, limit).await;
            (done, turn.halt())
        });
        let (done, halt) = done.await.unwrap_or_else(|stopped| {
            tracing::warn!(%stopped, "a removal stopped");
            (Ok(()), None)
        });
        done.map_err(nothing_sent)?;
        Ok(progress.report(halt))
    }

    /// Begins to remove what is confirmed of `target` in `engine`, and gives the number of
    /// this removal. Each read of the engines says how far it is, and then what it left.
    pub(crate) async fn begin_removal(
        &self,
        engine: &EngineKey,
        target: &RemovalTarget,
        items: &[ConfirmedItem],
    ) -> Result<String, NotDone> {
        let (row, turn) = self.turn(engine, target, items).await?;
        let (number, target) = (turn.number().to_owned(), target.clone());
        tokio::spawn(async move {
            if let Err(error) = to_its_end(&row, &target, &turn, None).await {
                turn.progress().not_begun(&error);
            }
        });
        Ok(number)
    }

    async fn turn(
        &self,
        engine: &EngineKey,
        target: &RemovalTarget,
        items: &[ConfirmedItem],
    ) -> Result<(Row, Turn), NotDone> {
        self.may_begin()?;
        let (row, _) = self.reached(engine).await?;
        let heard = (self.ending.clone(), self.feed.known());
        let turn = self.removals.begin(engine, (target, items), heard)?;
        // The list of the page has them before the first read of the removal.
        turn.progress()
            .name_containers(|id| self.name_of(&ObjectId::parse(id)?));
        Ok((row, turn))
    }

    /// Begins no new step of the removal `number`: what began goes to its end.
    pub(crate) fn cancel_removal(&self, engine: &EngineKey, number: &str) {
        self.removals.cancel(engine, number);
        self.changed(engine);
    }

    /// Forgets what the removal `number` left: no page shows it any more.
    pub(crate) fn close_removal(&self, engine: &EngineKey, number: &str) {
        self.removals.close(engine, number);
        self.changed(engine);
    }

    fn changed(&self, engine: &EngineKey) {
        let engine = Some(engine.as_str().to_owned());
        self.feed.known().send_modify(|known| known.change(engine));
    }
}

/// An error of a removal, which ended before its first change.
fn nothing_sent(error: EngineError) -> NotDone {
    let is_late = *error.cause() == EngineCause::TimedOut;
    let done = NotDone::from(error);
    let why = if is_late { Why::NothingSent } else { done.why };
    NotDone { why, ..done }
}

/// The removal, also while the daemon stops, but not longer than the stop waits. What is
/// cut then stays in its progress as begun.
async fn to_its_end(
    row: &Row,
    target: &RemovalTarget,
    turn: &Turn,
    limit: Option<Duration>,
) -> Result<(), EngineError> {
    if turn.ending().has_begun() {
        return Err(EngineCause::Ending.into());
    }
    let halt = || turn.halt();
    let removing = Box::pin(row.found().remove(target, turn.progress(), limit, &halt));
    let removing = async {
        tokio::select! {
            done = removing => done,
            () = turn.tell_each_end() => Ok(()),
        }
    };
    let done = turn.ending().clone().or_cut(removing).await;
    let engine = turn.engine();
    for volume in turn.progress().report(None).gone_too {
        tracing::warn!(
            engine,
            volume,
            "a volume whose name starts with that of a removed one is gone too"
        );
    }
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
        let volume = json!({ "kind": "volume", "id": "data", "created": "2026-12-28T06:00:00Z" });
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
            json!([{ "kind": "volume", "id": "data", "created": "a b" }]),
            json!([{ "kind": "volume", "id": "data", "created": "1".repeat(65) }]),
            json!([{ "kind": "network", "id": id, "created": "2026" }]),
            many(501),
        ] {
            assert_eq!(of(container, items.clone()), None, "{items}");
        }
        assert_eq!(of(TargetKind::Image, json!([volume])), None);
        let network = json!({ "kind": "network", "id": id });
        let alone = json!({ "kind": "volume", "id": id });
        assert_eq!(of(TargetKind::Networks, json!([network])), Some(1));
        assert_eq!(of(TargetKind::Volumes, json!([alone])), Some(1));
        for (kind, items) in [
            (TargetKind::Networks, json!([alone])),
            (TargetKind::Volumes, json!([network])),
            (TargetKind::Volumes, json!([alone, volume])),
        ] {
            assert_eq!(of(kind, items.clone()), None, "{kind:?} {items}");
        }
        assert_eq!(TargetKind::Container.target("shop-db-1"), None);
        assert_eq!(TargetKind::Project.target("a\nb"), None);
        assert_eq!(TargetKind::Project.target(""), None);
    }
}
