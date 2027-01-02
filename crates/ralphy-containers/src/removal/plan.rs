//! The plan of a removal (ADR-0105 D16): each object that can go, whether it is
//! offered, and why not.

use std::collections::BTreeSet;

use bollard::models::{ContainerSummary, ImageSummary, Network, Volume};

use super::blocked::{container_name, image_name, tags, Blocked, Going};
use super::seen::{volumes_of, Seen};
use super::volumes::Made;
use super::{ItemKind, KeptWhy, RemovalItem, RemovalPlan, RemovalTarget};
use crate::shown::{is_built_in, plain_id, COMPOSE_FOLDER, COMPOSE_PROJECT};

/// Nothing is listed twice, and a named volume is never selected.
pub(super) fn plan(seen: &Seen, target: &RemovalTarget) -> RemovalPlan {
    let items = match target {
        RemovalTarget::Image(id) => {
            let image = seen.image(id);
            image.map(|image| images(seen, image, &Going::new(), true))
        }
        RemovalTarget::Volumes(names) => Some(own_volumes(seen, names)),
        RemovalTarget::Networks(ids) => Some(own_networks(seen, ids)),
        RemovalTarget::Container(_) | RemovalTarget::Containers(_) | RemovalTarget::Project(_) => {
            return with_containers(seen, target)
        }
    };
    RemovalPlan {
        items: items.unwrap_or_default(),
        several_folders: false,
    }
}

/// The volumes `names`, which are the target: each one goes when no container uses it.
fn own_volumes(seen: &Seen, names: &[String]) -> Vec<RemovalItem> {
    let volumes = names.iter().filter_map(|name| seen.volume(name));
    let item = |one: &Volume| {
        let mut item = RemovalItem::new(ItemKind::Volume, &one.name, one.name.clone());
        item.created.clone_from(&one.created_at);
        item.selected = true;
        item.or_kept(seen.volume_blocked(one, &Going::new()))
    };
    volumes.map(item).collect()
}

/// The networks `ids`, which are the target.
fn own_networks(seen: &Seen, ids: &[String]) -> Vec<RemovalItem> {
    let item = |id: &String| {
        let network = seen.network(id)?;
        let name = network.name.clone().unwrap_or_default();
        let built_in = is_built_in(seen.kind, network).then(|| KeptWhy::BuiltIn.into());
        let mut item = RemovalItem::new(ItemKind::Network, id, name);
        item.selected = true;
        let blocked = built_in.or_else(|| seen.network_blocked(network, &Going::new()));
        Some(item.or_kept(blocked))
    };
    ids.iter().filter_map(item).collect()
}

fn with_containers(seen: &Seen, target: &RemovalTarget) -> RemovalPlan {
    let own: Vec<&ContainerSummary> = seen.of(target).collect();
    let going = going(seen, &own);
    let mut items: Vec<RemovalItem> = own.iter().map(|one| container(seen, one, &going)).collect();
    items.extend(networks(seen, target, &own, &going));
    items.extend(volumes(seen, target, &own, &going));
    let ids = own.iter().filter_map(|one| one.image_id.as_deref());
    let ids: BTreeSet<&str> = ids.map(plain_id).collect();
    for image in ids.into_iter().filter_map(|id| seen.image(id)) {
        items.extend(images(seen, image, &going, false));
    }
    RemovalPlan {
        items,
        several_folders: project_of(target).is_some() && folders(&own) > 1,
    }
}

/// How many folders the containers `own` were made from.
fn folders(own: &[&ContainerSummary]) -> usize {
    let labels = own.iter().filter_map(|one| one.labels.as_ref());
    let folders = labels.filter_map(|labels| labels.get(COMPOSE_FOLDER));
    folders.collect::<BTreeSet<_>>().len()
}

impl RemovalItem {
    fn new(kind: ItemKind, id: &str, name: String) -> Self {
        Self {
            kind,
            id: id.to_owned(),
            name,
            size: None,
            created: None,
            offered: true,
            selected: false,
            why: None,
            used_by: Vec::new(),
            tags: Vec::new(),
            goes_with: None,
        }
    }

    fn or_kept(mut self, blocked: Option<Blocked>) -> Self {
        if let Some(Blocked { why, by }) = blocked {
            self.offered = false;
            self.selected = false;
            self.why = Some(why);
            self.used_by = by;
        }
        self
    }

    /// The engine takes this one with the item `other`: it is no choice of its own.
    fn going_with(mut self, why: KeptWhy, other: &str) -> Self {
        self.offered = false;
        self.why = Some(why);
        self.goes_with = Some(other.to_owned());
        self
    }
}

fn id_of(one: &ContainerSummary) -> &str {
    one.id.as_deref().unwrap_or_default()
}

/// The containers of `own` that can go: one that stays can keep another one.
pub(super) fn going<'a>(seen: &Seen, own: &[&'a ContainerSummary]) -> Going<'a> {
    let mut going: Going<'a> = own.iter().map(|one| id_of(one)).collect();
    loop {
        let blocked = |one: &&&str| seen.container_blocked(one, &going).is_some();
        let kept: Vec<&str> = going.iter().filter(blocked).copied().collect();
        if kept.is_empty() {
            return going;
        }
        going.retain(|one| !kept.contains(one));
    }
}

fn container(seen: &Seen, one: &ContainerSummary, going: &Going<'_>) -> RemovalItem {
    let id = id_of(one);
    let mut item = RemovalItem::new(ItemKind::Container, id, container_name(one));
    item.selected = true;
    let volumes = || {
        let unknown = seen
            .goes_at_stop(one)
            .then(|| seen.volumes_that_go(one, going));
        unknown.and_then(Result::err).map(Blocked::from)
    };
    item.or_kept(seen.container_blocked(id, going).or_else(volumes))
}

/// The networks of a container, or those with the label of the project.
fn networks(
    seen: &Seen,
    target: &RemovalTarget,
    own: &[&ContainerSummary],
    going: &Going<'_>,
) -> Vec<RemovalItem> {
    let project = project_of(target);
    let joined: Vec<(&String, Option<&String>)> = own
        .iter()
        .filter_map(|one| one.network_settings.as_ref()?.networks.as_ref())
        .flatten()
        .map(|(name, endpoint)| (name, endpoint.network_id.as_ref()))
        .collect();
    let is_joined = |network: &Network| {
        let (id, name) = (network.id.as_ref(), network.name.as_ref());
        joined.iter().any(|(own_name, own_id)| {
            let by_id = own_id.filter(|own_id| !own_id.is_empty());
            by_id.map_or(name == Some(*own_name), |own_id| {
                Some(own_id) == id || Some(own_id) == name
            })
        })
    };
    let is_own = |network: &&Network| match project {
        Some(project) => {
            let labels = network.labels.as_ref();
            labels.and_then(|labels| labels.get(COMPOSE_PROJECT)) == Some(project)
        }
        None => is_joined(network),
    };
    let of_target = seen.networks.iter().filter(is_own);
    let items = of_target.filter_map(|network| {
        let id = network.id.as_deref()?;
        let name = network.name.clone().unwrap_or_default();
        if is_built_in(seen.kind, network) {
            return None;
        }
        let mut item = RemovalItem::new(ItemKind::Network, id, name);
        item.selected = project.is_some();
        Some(item.or_kept(seen.network_blocked(network, going)))
    });
    items.collect()
}

fn project_of(target: &RemovalTarget) -> Option<&String> {
    match target {
        RemovalTarget::Project(name) => Some(name),
        RemovalTarget::Container(_)
        | RemovalTarget::Containers(_)
        | RemovalTarget::Image(_)
        | RemovalTarget::Volumes(_)
        | RemovalTarget::Networks(_) => None,
    }
}

/// The volumes that the containers mount, and those with the label of the project.
fn volumes(
    seen: &Seen,
    target: &RemovalTarget,
    own: &[&ContainerSummary],
    going: &Going<'_>,
) -> Vec<RemovalItem> {
    let project = project_of(target);
    let is_own = |volume: &&Volume| {
        let is_labelled = project.is_some() && volume.labels.get(COMPOSE_PROJECT) == project;
        is_labelled || mounting(own, &volume.name).next().is_some()
    };
    let of_target = seen.volumes.iter().filter(is_own);
    let item = |one: &Volume| volume(seen, one, own, going);
    of_target.map(item).collect()
}

fn mounting<'a>(
    own: &'a [&'a ContainerSummary],
    volume: &'a str,
) -> impl Iterator<Item = &'a ContainerSummary> {
    let mounts = move |one: &&ContainerSummary| volumes_of(one).any(|name| name == volume);
    own.iter().copied().filter(mounts)
}

fn volume(
    seen: &Seen,
    volume: &Volume,
    own: &[&ContainerSummary],
    going: &Going<'_>,
) -> RemovalItem {
    let name = &volume.name;
    let mut item = RemovalItem::new(ItemKind::Volume, name, name.clone());
    item.created.clone_from(&volume.created_at);
    if let Some(blocked) = seen.volume_blocked(volume, going) {
        return item.or_kept(Some(blocked));
    }
    let mut users = mounting(own, name).map(|one| seen.made(id_of(one), name));
    // One doubt is enough: it is then offered as a named one is.
    let first = users.next();
    item.selected = first == Some(Made::ByEngine) && users.all(|made| made == Made::ByEngine);
    let taker = mounting(own, name).find(|one| {
        let volumes = seen
            .goes_at_stop(one)
            .then(|| seen.volumes_that_go(one, going));
        volumes.is_some_and(|go| go.is_ok_and(|go| go.contains(&name.as_str())))
    });
    match taker {
        Some(one) => item.going_with(KeptWhy::GoesWithContainer, id_of(one)),
        None => item,
    }
}

/// The image, and the untagged ones that go with it.
fn images(
    seen: &Seen,
    image: &ImageSummary,
    going: &Going<'_>,
    is_selected: bool,
) -> Vec<RemovalItem> {
    let one = |image: &ImageSummary| {
        let id = plain_id(&image.id);
        let mut item = RemovalItem::new(ItemKind::Image, id, image_name(image));
        item.size = u64::try_from(image.size).ok();
        item.tags = tags(image);
        item.selected = is_selected;
        item
    };
    let own = one(image).or_kept(seen.image_blocked(image, going));
    if !own.offered {
        return vec![own];
    }
    let id = own.id.clone();
    let parents = seen.parents_that_go(image).into_iter();
    let parents = parents.map(|parent| one(parent).going_with(KeptWhy::GoesWithImage, &id));
    std::iter::once(own).chain(parents).collect()
}
