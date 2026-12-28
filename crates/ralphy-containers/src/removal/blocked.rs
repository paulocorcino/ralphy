//! What keeps an object, by what the engine has now. The plan and the check right
//! before each removal ask the same functions.

use std::collections::HashSet;

use bollard::models::Network;
use bollard::models::{ContainerSummary, ContainerSummaryStateEnum, HostConfig, ImageSummary};

use super::seen::Seen;
use super::KeptWhy;
use crate::origin::is_older_end;
use crate::shown::{own_name, plain_id, Used, UsingContainer, NO_TAG};
use crate::{EngineKind, ImageReference};

/// Why an object stays, with the names of what `why` speaks of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Blocked {
    pub(super) why: KeptWhy,
    pub(super) by: Vec<String>,
}

impl From<KeptWhy> for Blocked {
    fn from(why: KeptWhy) -> Self {
        let by = Vec::new();
        Self { why, by }
    }
}

/// The IDs of the containers that go too.
pub(super) type Going<'a> = HashSet<&'a str>;

pub(super) fn blocked(why: KeptWhy, by: Vec<String>) -> Option<Blocked> {
    (!by.is_empty()).then_some(Blocked { why, by })
}

pub(super) fn staying(users: Vec<UsingContainer>, going: &Going<'_>) -> Vec<String> {
    let stay = users
        .into_iter()
        .filter(|user| !going.contains(user.id.as_str()));
    stay.map(|user| user.name.unwrap_or_else(|| short(&user.id)))
        .collect()
}

pub(super) fn short(id: &str) -> String {
    id.chars().take(12).collect()
}

pub(super) fn container_name(one: &ContainerSummary) -> String {
    let name = one.names.as_deref().and_then(own_name);
    name.unwrap_or_else(|| short(one.id.as_deref().unwrap_or_default()))
}

impl Seen {
    /// An engine removes a network that only stopped containers use (measured on all
    /// three), and those cannot start again: this check is the only guard.
    pub(super) fn network_blocked(&self, network: &Network, going: &Going<'_>) -> Option<Blocked> {
        let (id, name) = (network.id.as_deref(), network.name.as_deref());
        let keys: Vec<&str> = id.into_iter().chain(name).collect();
        let users = Used::networks(&self.containers).of(&keys);
        blocked(KeptWhy::UsedBy, staying(users, going))
    }

    pub(super) fn image_blocked(&self, image: &ImageSummary, going: &Going<'_>) -> Option<Blocked> {
        let users = Used::images(&self.containers).of(&[plain_id(&image.id)]);
        blocked(KeptWhy::UsedBy, staying(users, going))
            .or_else(|| blocked(KeptWhy::BuiltOn, self.built_on(image)))
            .or_else(|| (!self.has_histories()).then(|| KeptWhy::HistoryNotRead.into()))
            .or_else(|| odd_names(image).map(Blocked::from))
    }

    /// The images built on `image`, by the comparison of the Images list and by the parent
    /// that the engine names, which only some builders write.
    fn built_on(&self, image: &ImageSummary) -> Vec<String> {
        let id = plain_id(&image.id);
        let histories = &self.facts.histories;
        let own = histories.get(id);
        let is_on_it = |other: &&ImageSummary| {
            let history = histories.get(plain_id(&other.id));
            let goes_on = own
                .zip(history)
                .is_some_and(|(own, on)| is_older_end(own, on));
            goes_on || plain_id(&other.parent_id) == id
        };
        self.images
            .iter()
            .filter(is_on_it)
            .map(image_name)
            .collect()
    }

    fn has_histories(&self) -> bool {
        let known = &self.facts.histories;
        let mut images = self.images.iter();
        images.all(|image| known.contains_key(plain_id(&image.id)))
    }

    /// Podman refuses to remove these, but only after their stop. The other engines remove
    /// a container that another one needs, and that one cannot start again.
    pub(super) fn container_blocked(&self, id: &str, going: &Going<'_>) -> Option<Blocked> {
        let own = self.facts.podman.get(id);
        if own.is_some_and(|own| own.is_infra) {
            return Some(KeptWhy::PodInfra.into());
        }
        let needing = self.containers.iter().filter(|one| {
            let own = one.id.as_deref().unwrap_or_default();
            !going.contains(own) && self.needs(own, id)
        });
        let by = needing.map(container_name).collect();
        blocked(KeptWhy::NeededBy, by)
    }

    /// Whether the container `one` runs in a namespace of the container `other`, or
    /// requires it.
    pub(super) fn needs(&self, one: &str, other: &str) -> bool {
        let named = self.facts.podman.get(one);
        let mut named = named.into_iter().flat_map(|own| own.dependencies.iter());
        if named.any(|ids| ids.iter().any(|id| id == other)) {
            return true;
        }
        let modes = self.host_config(one).map(namespaces).into_iter().flatten();
        let mut joined = modes
            .flatten()
            .filter_map(|mode| mode.strip_prefix("container:"));
        joined.any(|named| self.is_of(named, other))
    }

    /// Whether `named` is the ID of the container `id`, the start of it, or its name.
    fn is_of(&self, named: &str, id: &str) -> bool {
        let mut listed = self.containers.iter();
        let one = listed.find(|one| one.id.as_deref() == Some(id));
        !named.is_empty()
            && (id.starts_with(named) || one.is_some_and(|one| container_name(one) == named))
    }

    pub(super) fn host_config(&self, id: &str) -> Option<&HostConfig> {
        self.facts.inspected.get(id)?.host_config.as_ref()
    }

    /// The untagged images under `image` that Podman removes with it, also when it is told
    /// not to (3.4.4, measured).
    pub(super) fn parents_that_go(&self, image: &ImageSummary) -> Vec<&ImageSummary> {
        let mut go: Vec<&ImageSummary> = Vec::new();
        if self.kind != EngineKind::Podman {
            return go;
        }
        let used = Used::images(&self.containers);
        let mut child = image;
        while let Some(parent) = self.image(plain_id(&child.parent_id)) {
            let id = plain_id(&parent.id);
            let children = self.images.iter();
            let children = children.filter(|other| plain_id(&other.parent_id) == id);
            if !tags(parent).is_empty() || children.count() > 1 || !used.of(&[id]).is_empty() {
                break;
            }
            go.push(parent);
            child = parent;
        }
        go
    }
}

/// The settings that can name another container.
fn namespaces(host: &HostConfig) -> [Option<&str>; 5] {
    [
        host.network_mode.as_deref(),
        host.ipc_mode.as_deref(),
        host.pid_mode.as_deref(),
        host.uts_mode.as_deref(),
        host.userns_mode.as_deref(),
    ]
}

/// Whether the engine refuses to remove `one` before a stop.
pub(super) fn has_to_stop(one: &ContainerSummary) -> bool {
    use ContainerSummaryStateEnum::{CREATED, DEAD, EXITED, REMOVING, STOPPED};
    !matches!(
        one.state,
        Some(CREATED | DEAD | EXITED | REMOVING | STOPPED)
    )
}

/// The names that go with `image`: its tags, or its names by digest when it has no tag.
pub(super) fn tags(image: &ImageSummary) -> Vec<String> {
    let own = image.repo_tags.iter().filter(|tag| *tag != NO_TAG);
    let mut own: Vec<String> = own.cloned().collect();
    if own.is_empty() {
        let digests = image.repo_digests.iter();
        own = digests
            .filter(|name| !name.starts_with("<none>@"))
            .cloned()
            .collect();
    }
    own.sort();
    own.dedup();
    own
}

pub(super) fn image_name(image: &ImageSummary) -> String {
    let first = tags(image).into_iter().next();
    first.unwrap_or_else(|| short(plain_id(&image.id)))
}

/// An image whose names could not all be shown, or not all be given to a call.
fn odd_names(image: &ImageSummary) -> Option<KeptWhy> {
    let tags = tags(image);
    if tags.iter().any(|tag| ImageReference::parse(tag).is_none()) {
        return Some(KeptWhy::OddName);
    }
    let repository = |tag: &String| match tag.split_once('@') {
        Some((name, _)) => name.to_owned(),
        None => tag.rsplit_once(':').map_or("", |(name, _)| name).to_owned(),
    };
    let known: HashSet<String> = tags.iter().map(repository).collect();
    let mut digests = image.repo_digests.iter();
    let other =
        digests.any(|name| !name.starts_with("<none>@") && !known.contains(&repository(name)));
    other.then_some(KeptWhy::OtherNames)
}
