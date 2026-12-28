//! The detail of one image, volume or network, field by field (ADR-0105 D17).

use std::collections::HashMap;

use bollard::models::{ContainerSummary, ImageSummary, NetworkInspect, Volume};
use serde::Serialize;

use super::super::detail::{marked, seconds, sorted};
use super::super::origin::{history_of, label_paths, Image, LabelPaths};
use super::super::size::Room;
use super::{driver, plain_id, tags, ContainerState, NamedImage, UsingContainer};
use crate::shown::{self, COMPOSE_PROJECT, COMPOSE_SERVICE};
use crate::{ComposeProject, EngineKind, Label, Layer, Port, RebuiltDockerfile};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectDetail {
    Image(Box<ImageDetail>),
    Volume(Box<VolumeDetail>),
    Network(Box<NetworkDetail>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageDetail {
    pub id: String,
    pub tags: Vec<String>,
    pub size: Option<u64>,
    pub created: Option<i64>,
    pub compose: Option<ComposeProject>,
    /// The newest first, as those of the origin of a container.
    pub layers: Vec<Layer>,
    pub rebuilt: Option<RebuiltDockerfile>,
    pub containers: Vec<UsingContainer>,
    pub images: Option<Vec<NamedImage>>,
    pub labels: Vec<Label>,
    /// Items of the lists are left out, to stay under the size limit.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolumeDetail {
    pub name: String,
    pub driver: String,
    pub scope: Option<String>,
    pub created: Option<i64>,
    /// The folder of the volume in the data of its engine.
    pub mount_point: Option<String>,
    pub compose: Option<ComposeProject>,
    pub containers: Vec<VolumeMount>,
    pub labels: Vec<Label>,
    /// The options of its driver, whose values can be a password.
    pub options: Vec<Label>,
    pub truncated: bool,
}

/// A container that mounts a volume, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolumeMount {
    pub id: String,
    pub name: Option<String>,
    pub state: ContainerState,
    pub status: Option<String>,
    pub destination: Option<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkDetail {
    pub id: String,
    pub name: String,
    pub driver: Option<String>,
    pub scope: Option<String>,
    pub created: Option<i64>,
    /// It reaches no network outside the engine.
    pub internal: bool,
    pub ipv6: bool,
    pub subnets: Vec<String>,
    pub gateway: Option<String>,
    pub compose: Option<ComposeProject>,
    pub containers: Vec<NetworkMember>,
    pub labels: Vec<Label>,
    pub truncated: bool,
}

/// A container on a network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkMember {
    pub id: String,
    pub name: Option<String>,
    pub state: ContainerState,
    /// `None` for a container that does not run.
    pub address: Option<String>,
    pub aliases: Vec<String>,
    pub ports: Vec<Port>,
}

/// The paths of the labels of the first of `listed` that is of the compose project
/// `project`, for a container of the image `image`.
fn declared(
    listed: &[ContainerSummary],
    project: Option<&ComposeProject>,
    image: Option<&Image>,
) -> LabelPaths {
    let of_project = |one: &&ContainerSummary| {
        let labels = one.labels.as_ref();
        let own = labels.and_then(|labels| labels.get(COMPOSE_PROJECT));
        own.is_some() && own == project.map(|project| &project.project)
    };
    let labels = listed.iter().find(of_project);
    let labels = labels.and_then(|one| one.labels.as_ref());
    label_paths(labels, image.map(|image| &image.config))
}

fn compose_of(labels: &HashMap<String, String>) -> Option<ComposeProject> {
    Some(ComposeProject {
        project: labels.get(COMPOSE_PROJECT)?.clone(),
        service: labels.get(COMPOSE_SERVICE).cloned(),
    })
}

/// `listed` is the entry of the image in the list of the images.
pub(crate) fn image_detail(
    listed: &ImageSummary,
    image: &Image,
    (containers, every): (Vec<UsingContainer>, &[ContainerSummary]),
    images: Option<Vec<NamedImage>>,
    most: usize,
) -> (ImageDetail, LabelPaths) {
    let labels = image.config.labels.as_ref();
    let compose = labels.and_then(compose_of);
    let (layers, rebuilt) = history_of(Some(image), image.config.env.as_ref(), labels);
    let paths = declared(every, compose.as_ref(), Some(image));
    let mut detail = ImageDetail {
        id: plain_id(&listed.id).to_owned(),
        tags: tags(listed),
        size: u64::try_from(listed.size).ok(),
        created: Some(listed.created).filter(|at| *at > 0),
        compose,
        layers: Vec::new(),
        rebuilt: None,
        containers: Vec::new(),
        images: None,
        labels: Vec::new(),
        truncated: false,
    };
    let mut room = Room::around(&detail, most);
    detail.containers = room.keep(containers);
    detail.images = images.map(|images| room.keep(images));
    detail.layers = room.keep(layers);
    detail.rebuilt = rebuilt.map(|rebuilt| RebuiltDockerfile {
        lines: room.keep(rebuilt.lines),
    });
    detail.labels = room.keep(labels.map_or_default(marked));
    detail.truncated = room.is_cut();
    (detail, paths)
}

/// The folder of a volume holds its name, and is the engine's own. Any other one
/// is a mount source, which is not shown.
fn own_folder(volume: &Volume) -> Option<String> {
    let folder = volume.mountpoint.replace('\\', "/");
    let is_own = folder.ends_with(&format!("/volumes/{}/_data", volume.name));
    is_own.then(|| volume.mountpoint.clone())
}

fn mounted(one: &ContainerSummary, user: &UsingContainer, volume: &str) -> Vec<VolumeMount> {
    let mounts = one.mounts.iter().flatten();
    let of_volume = mounts.filter(|mount| mount.name.as_deref() == Some(volume));
    let mount = of_volume.map(|mount| VolumeMount {
        id: user.id.clone(),
        name: user.name.clone(),
        state: user.state,
        status: user.status.clone(),
        destination: mount.destination.clone(),
        read_only: mount.rw == Some(false),
    });
    mount.collect()
}

pub(crate) fn volume_detail(
    kind: EngineKind,
    volume: &Volume,
    (users, every): (Vec<UsingContainer>, &[ContainerSummary]),
    most: usize,
) -> (VolumeDetail, LabelPaths) {
    let compose = compose_of(&volume.labels);
    let paths = declared(every, compose.as_ref(), None);
    let mounts = users.iter().flat_map(|user| {
        let one = every.iter().find(|one| one.id.as_ref() == Some(&user.id));
        one.map_or_default(|one| mounted(one, user, &volume.name))
    });
    let mounts: Vec<VolumeMount> = mounts.collect();
    let mut detail = VolumeDetail {
        name: volume.name.clone(),
        driver: driver(kind, volume),
        scope: volume.scope.map(|scope| scope.to_string()),
        created: volume.created_at.as_deref().and_then(seconds),
        mount_point: own_folder(volume),
        compose,
        containers: Vec::new(),
        labels: Vec::new(),
        options: Vec::new(),
        truncated: false,
    };
    let mut room = Room::around(&detail, most);
    detail.containers = room.keep(mounts);
    detail.options = room.keep(marked(&volume.options));
    detail.labels = room.keep(marked(&volume.labels));
    detail.truncated = room.is_cut();
    (detail, paths)
}

/// What the inspect of a container says of its place on `network`.
pub(crate) type Aliases = HashMap<String, Vec<String>>;

fn member(
    kind: EngineKind,
    one: &ContainerSummary,
    network: &str,
    aliases: &Aliases,
) -> NetworkMember {
    let settings = one.network_settings.as_ref();
    let endpoint = settings
        .and_then(|settings| settings.networks.as_ref())
        .and_then(|networks| networks.get(network));
    let address = endpoint
        .and_then(|endpoint| endpoint.ip_address.clone())
        .filter(|address| !address.is_empty())
        .or_else(|| endpoint.and_then(|endpoint| endpoint.global_ipv6_address.clone()))
        .filter(|address| !address.is_empty());
    let shown = shown::container(kind, one.clone());
    let own = aliases.get(&shown.id).cloned().unwrap_or_default();
    NetworkMember {
        address,
        aliases: sorted(own.into_iter()),
        ports: shown.ports,
        state: shown.state,
        name: shown.name,
        id: shown.id,
    }
}

pub(crate) fn network_detail(
    kind: EngineKind,
    network: NetworkInspect,
    (users, every): (Vec<UsingContainer>, &[ContainerSummary]),
    aliases: &Aliases,
    most: usize,
) -> (NetworkDetail, LabelPaths) {
    let labels = network.labels.unwrap_or_default();
    let compose = compose_of(&labels);
    let paths = declared(every, compose.as_ref(), None);
    let name = network.name.unwrap_or_default();
    let configs = network.ipam.and_then(|ipam| ipam.config);
    let configs = configs.unwrap_or_default();
    let gateway = configs.iter().find_map(|config| config.gateway.clone());
    let subnets = configs.iter().filter_map(|config| config.subnet.clone());
    let members = users.iter().filter_map(|user| {
        let one = every.iter().find(|one| one.id.as_ref() == Some(&user.id))?;
        Some(member(kind, one, &name, aliases))
    });
    let members: Vec<NetworkMember> = members.collect();
    let mut detail = NetworkDetail {
        id: network.id.unwrap_or_default(),
        driver: network.driver,
        scope: network.scope,
        created: network.created.as_deref().and_then(seconds),
        internal: network.internal == Some(true),
        ipv6: network.enable_ipv6 == Some(true),
        subnets: subnets.collect(),
        gateway,
        compose,
        name,
        containers: Vec::new(),
        labels: Vec::new(),
        truncated: false,
    };
    let mut room = Room::around(&detail, most);
    detail.containers = room.keep(members);
    detail.labels = room.keep(marked(&labels));
    detail.truncated = room.is_cut();
    (detail, paths)
}
