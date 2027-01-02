//! The images, the volumes and the networks of an engine, and which containers use
//! each one.

use std::collections::{BTreeMap, HashMap};

use bollard::models::{ContainerSummary, ImageSummary, Network, Volume};
use serde::{Deserialize, Serialize};

use super::detail::seconds;
use super::{own_name, state, wsl_label, ContainerState, COMPOSE_PROJECT};
use crate::EngineKind;

mod detail;

pub(crate) use detail::{image_detail, network_detail, volume_detail};
pub use detail::{
    ImageDetail, NetworkDetail, NetworkMember, ObjectDetail, VolumeDetail, VolumeMount,
};

/// What an image with no tag has as its tag.
pub(crate) const NO_TAG: &str = "<none>:<none>";

/// A list of the view beside the one of the containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Images,
    Volumes,
    Networks,
}

/// The objects of one kind, written as the field of that name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Objects {
    Images(Vec<EngineImage>),
    Volumes(Vec<EngineVolume>),
    Networks(Vec<EngineNetwork>),
}

/// A container that uses an object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsingContainer {
    pub id: String,
    pub name: Option<String>,
    pub state: ContainerState,
    /// The state in the words of the engine.
    pub status: Option<String>,
}

/// An image that another one leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NamedImage {
    pub id: String,
    /// Its first tag.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineImage {
    /// With no `sha256:`.
    pub id: String,
    pub tags: Vec<String>,
    /// In bytes.
    pub size: Option<u64>,
    /// In seconds since the Unix epoch.
    pub created: Option<i64>,
    pub containers: Vec<UsingContainer>,
    /// The images built on this one; `None` when the histories were not compared.
    pub images: Option<Vec<NamedImage>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineVolume {
    pub name: String,
    pub driver: String,
    pub created: Option<i64>,
    /// The compose project that made it.
    pub project: Option<String>,
    pub containers: Vec<UsingContainer>,
    /// In bytes. Only the verb that measures the sizes knows it (ADR-0105 D21).
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineNetwork {
    pub id: String,
    pub name: String,
    pub driver: Option<String>,
    pub subnets: Vec<String>,
    pub created: Option<i64>,
    /// Every engine of its kind has it, and none removes it.
    pub built_in: bool,
    pub project: Option<String>,
    pub containers: Vec<UsingContainer>,
}

/// The size of one volume, as the engine measured it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolumeSize {
    pub name: String,
    /// In bytes.
    pub size: u64,
}

/// The containers that use each object, by what the container list says of it.
#[derive(Debug, Default)]
pub(crate) struct Used(HashMap<String, Vec<UsingContainer>>);

impl Used {
    /// Under the ID of its image, with no `sha256:`.
    pub(crate) fn images(listed: &[ContainerSummary]) -> Self {
        Self::by(listed, |one| {
            let image = one.image_id.as_deref();
            image.map(plain_id).map(str::to_owned).into_iter().collect()
        })
    }

    /// Under the name of each volume that it mounts.
    pub(crate) fn volumes(listed: &[ContainerSummary]) -> Self {
        Self::by(listed, |one| {
            let mounts = one.mounts.iter().flatten();
            let volumes = mounts.filter(|mount| mount.typ.as_deref() == Some("volume"));
            volumes.filter_map(|mount| mount.name.clone()).collect()
        })
    }

    /// Under the ID of each network, or under its name where the engine gives no ID:
    /// Docker for a container that never ran, and Podman, which writes the name as
    /// the ID (measured on 28.1.1 and 3.4.4).
    pub(crate) fn networks(listed: &[ContainerSummary]) -> Self {
        Self::by(listed, |one| {
            let settings = one.network_settings.as_ref();
            let networks = settings.and_then(|settings| settings.networks.as_ref());
            let key = |(name, endpoint): (&String, &bollard::models::EndpointSettings)| {
                let id = endpoint.network_id.clone().filter(|id| !id.is_empty());
                id.unwrap_or_else(|| name.clone())
            };
            networks.into_iter().flatten().map(key).collect()
        })
    }

    fn by(listed: &[ContainerSummary], keys: impl Fn(&ContainerSummary) -> Vec<String>) -> Self {
        let mut by_key = HashMap::<String, Vec<UsingContainer>>::new();
        for one in listed {
            let user = user(one);
            let mut keys = keys(one);
            keys.sort();
            keys.dedup();
            for key in keys {
                by_key.entry(key).or_default().push(user.clone());
            }
        }
        Self(by_key)
    }

    /// The containers under any of `keys`, by name.
    pub(crate) fn of(&self, keys: &[&str]) -> Vec<UsingContainer> {
        let mut keys = keys.to_vec();
        keys.dedup();
        let found = keys.iter().filter_map(|key| self.0.get(*key));
        let mut users: Vec<UsingContainer> = found.flatten().cloned().collect();
        users.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        users
    }
}

fn user(listed: &ContainerSummary) -> UsingContainer {
    UsingContainer {
        id: listed.id.clone().unwrap_or_default(),
        name: listed.names.as_deref().and_then(own_name),
        state: state(listed.state),
        status: listed.status.clone(),
    }
}

/// An image ID has `sha256:` in the list of images, and not in each engine's list
/// of containers (measured, Podman 3.4.4).
pub(crate) fn plain_id(id: &str) -> &str {
    id.trim_start_matches("sha256:")
}

fn tags(image: &ImageSummary) -> Vec<String> {
    let tags = image.repo_tags.iter().filter(|tag| *tag != NO_TAG);
    tags.cloned().collect()
}

fn named(image: &ImageSummary) -> NamedImage {
    NamedImage {
        id: plain_id(&image.id).to_owned(),
        name: tags(image).into_iter().next(),
    }
}

/// The images of `every` whose IDs `built` has, as the images built on one.
pub(crate) fn built_images(built: &[String], every: &[ImageSummary]) -> Vec<NamedImage> {
    let found = every.iter().filter(|image| built.contains(&image.id));
    found.map(named).collect()
}

/// `built` has, by the ID of an image, the IDs of those built on it.
pub(crate) fn images(
    listed: &[ImageSummary],
    used: &Used,
    built: Option<&BTreeMap<String, Vec<String>>>,
    every: &[ImageSummary],
) -> Vec<EngineImage> {
    let image = |one: &ImageSummary| {
        let id = plain_id(&one.id);
        EngineImage {
            containers: used.of(&[id]),
            images: built.map(|built| {
                let on_it = built.get(&one.id).map(Vec::as_slice);
                built_images(on_it.unwrap_or_default(), every)
            }),
            tags: tags(one),
            size: u64::try_from(one.size).ok(),
            created: Some(one.created).filter(|at| *at > 0),
            id: id.to_owned(),
        }
    };
    listed.iter().map(image).collect()
}

fn driver(kind: EngineKind, volume: &Volume) -> String {
    match kind {
        EngineKind::WslContainers => wsl_label::volume_driver(&volume.labels),
        EngineKind::DockerLinux | EngineKind::DockerWindows | EngineKind::Podman => {
            volume.driver.clone()
        }
    }
}

pub(crate) fn volumes(kind: EngineKind, listed: &[Volume], used: &Used) -> Vec<EngineVolume> {
    let volume = |one: &Volume| EngineVolume {
        name: one.name.clone(),
        driver: driver(kind, one),
        created: one.created_at.as_deref().and_then(seconds),
        project: one.labels.get(COMPOSE_PROJECT).cloned(),
        containers: used.of(&[&one.name]),
        size: None,
    };
    listed.iter().map(volume).collect()
}

fn subnets(network: &Network) -> Vec<String> {
    let ipam = network.ipam.as_ref();
    let configs = ipam.and_then(|ipam| ipam.config.as_ref());
    let subnets = configs.into_iter().flatten();
    subnets.filter_map(|config| config.subnet.clone()).collect()
}

/// The networks that every engine has, and that none removes. A Windows engine also lists
/// those of Windows itself, such as `Default Switch`, with a driver that it offers to nobody.
pub(crate) fn is_built_in(kind: EngineKind, network: &Network) -> bool {
    let name = network.name.as_deref().unwrap_or_default();
    match kind {
        EngineKind::DockerLinux | EngineKind::WslContainers => {
            ["bridge", "host", "none", "ingress", "docker_gwbridge"].contains(&name)
        }
        EngineKind::DockerWindows => {
            let driver = network.driver.as_deref().unwrap_or_default();
            let offered = ["nat", "transparent", "overlay", "l2bridge", "l2tunnel"];
            ["nat", "none", "ingress"].contains(&name) || !offered.contains(&driver)
        }
        EngineKind::Podman => ["podman", "host", "none"].contains(&name),
    }
}

pub(crate) fn networks(kind: EngineKind, listed: &[Network], used: &Used) -> Vec<EngineNetwork> {
    let network = |one: &Network| {
        let id = one.id.clone().unwrap_or_default();
        let name = one.name.clone().unwrap_or_default();
        EngineNetwork {
            containers: used.of(&[&id, &name]),
            driver: one.driver.clone(),
            subnets: subnets(one),
            created: one.created.as_deref().and_then(seconds),
            built_in: is_built_in(kind, one),
            project: one
                .labels
                .as_ref()
                .and_then(|labels| labels.get(COMPOSE_PROJECT).cloned()),
            id,
            name,
        }
    };
    listed.iter().map(network).collect()
}
