//! What keeps an object, by what the engine has now. The plan and the check right
//! before each removal ask the same functions.

use std::collections::HashSet;

use bollard::models::{ContainerSummary, ContainerSummaryStateEnum, HostConfig, ImageSummary};
use bollard::models::{Network, Volume};

use super::seen::{is_volume_name, volumes_of, Seen};
use super::KeptWhy;
use crate::shown::{is_removed_when_it_stops, own_name, plain_id, Used, UsingContainer, NO_TAG};
use crate::{EngineKind, ImageReference};

/// On Docker and WSL containers: also on a volume that `volume create` made with no name
/// (28.1.1 and `wslc` 3.0.5, measured).
const ANONYMOUS: &str = "com.docker.volume.anonymous";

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

/// Who made a volume that a container mounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Made {
    ByEngine,
    ByOperator,
    Unknown,
}

fn blocked(why: KeptWhy, by: Vec<String>) -> Option<Blocked> {
    (!by.is_empty()).then_some(Blocked { why, by })
}

fn staying(users: Vec<UsingContainer>, going: &Going<'_>) -> Vec<String> {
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
    pub(super) fn volume_blocked(&self, volume: &Volume, going: &Going<'_>) -> Option<Blocked> {
        if !is_volume_name(&volume.name) {
            return Some(KeptWhy::OddName.into());
        }
        let users = Used::volumes(&self.containers).of(&[&volume.name]);
        blocked(KeptWhy::UsedBy, staying(users, going))
    }

    /// An engine removes a network that only stopped containers use (measured on all
    /// three), and those cannot start again: this check is the only guard.
    pub(super) fn network_blocked(&self, network: &Network, going: &Going<'_>) -> Option<Blocked> {
        let (id, name) = (network.id.as_deref(), network.name.as_deref());
        let keys: Vec<&str> = id.into_iter().chain(name).collect();
        let users = Used::networks(&self.containers).of(&keys);
        blocked(KeptWhy::UsedBy, staying(users, going))
    }

    pub(super) fn image_blocked(&self, image: &ImageSummary, going: &Going<'_>) -> Option<Blocked> {
        let id = plain_id(&image.id);
        let users = Used::images(&self.containers).of(&[id]);
        let on_it = self
            .images
            .iter()
            .filter(|other| plain_id(&other.parent_id) == id);
        let on_it = on_it.map(image_name).collect();
        blocked(KeptWhy::UsedBy, staying(users, going))
            .or_else(|| blocked(KeptWhy::BuiltOn, on_it))
            .or_else(|| odd_names(image).map(Blocked::from))
    }

    /// Podman refuses to remove these, but only after their stop.
    pub(super) fn container_blocked(&self, id: &str, going: &Going<'_>) -> Option<Blocked> {
        if self.infra.contains(id) {
            return Some(KeptWhy::PodInfra.into());
        }
        let needing = self.containers.iter().filter(|one| {
            let own = one.id.as_deref().unwrap_or_default();
            !going.contains(own) && self.needs(own, id)
        });
        let by = needing.map(container_name).collect();
        blocked(KeptWhy::NeededBy, by)
    }

    /// Whether the container `one` runs in a namespace of the container `other`, which
    /// Podman then does not remove. Docker does.
    pub(super) fn needs(&self, one: &str, other: &str) -> bool {
        if self.kind != EngineKind::Podman {
            return false;
        }
        let host = self.host_config(one);
        let modes = host.map(|host| [&host.network_mode, &host.ipc_mode, &host.pid_mode]);
        let mut joined = modes.into_iter().flatten().flatten();
        joined.any(|mode| mode.strip_prefix("container:") == Some(other))
    }

    fn host_config(&self, id: &str) -> Option<&HostConfig> {
        self.inspected.get(id)?.host_config.as_ref()
    }

    /// Who made `volume`, which the container `id` mounts. A volume that the operator gave
    /// is in the container's own settings, also one whose name is 64 hex digits.
    pub(super) fn made(&self, id: &str, volume: &str) -> Made {
        if self.kind == EngineKind::Podman {
            return match self.made_by_podman.get(volume) {
                Some(true) => Made::ByEngine,
                Some(false) => Made::ByOperator,
                None => Made::Unknown,
            };
        }
        let Some(host) = self.host_config(id) else {
            return Made::Unknown;
        };
        if is_given(host, volume) {
            return Made::ByOperator;
        }
        // The settings of this container do not say what another one was given.
        if host.volumes_from.iter().flatten().next().is_some() {
            return Made::Unknown;
        }
        if self.is_anonymous(volume) {
            Made::ByEngine
        } else {
            Made::Unknown
        }
    }

    fn is_anonymous(&self, name: &str) -> bool {
        let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let is_hex = name.len() == 64 && name.bytes().all(hex);
        let volume = self.volume(name);
        is_hex || volume.is_some_and(|volume| volume.labels.contains_key(ANONYMOUS))
    }

    /// Whether a stop of the container `one` also removes it, or nothing says that it
    /// does not.
    pub(super) fn goes_at_stop(&self, one: &ContainerSummary) -> bool {
        let id = one.id.as_deref().unwrap_or_default();
        let inspected = self.inspected.get(id);
        let removed =
            inspected.and_then(|inspected| is_removed_when_it_stops(self.kind, inspected));
        removed != Some(false) && has_to_stop(one)
    }

    /// The volumes that the engine removes with `one` when it stops: those that it made
    /// and that no container that stays mounts. An error when nothing says who made one.
    pub(super) fn volumes_that_go<'a>(
        &self,
        one: &'a ContainerSummary,
        going: &Going<'_>,
    ) -> Result<Vec<&'a str>, KeptWhy> {
        let id = one.id.as_deref().unwrap_or_default();
        let used = Used::volumes(&self.containers);
        let mut go = Vec::new();
        for name in volumes_of(one) {
            let stays = !staying(used.of(&[name]), going).is_empty();
            match self.made(id, name) {
                _ if stays => {}
                Made::ByOperator => {}
                Made::ByEngine => go.push(name),
                Made::Unknown => return Err(KeptWhy::VolumesUnknown),
            }
        }
        Ok(go)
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

/// Whether the settings of a container name `volume`: `name:/path` in the binds, or as the
/// source of a mount, as WSL containers write it.
fn is_given(host: &HostConfig, volume: &str) -> bool {
    let binds = host.binds.iter().flatten();
    let mut bound = binds.filter_map(|bind| bind.split_once(':'));
    let mut mounts = host.mounts.iter().flatten();
    bound.any(|(source, _)| source == volume)
        || mounts.any(|mount| mount.source.as_deref() == Some(volume))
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
