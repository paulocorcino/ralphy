//! What a removal reads of an engine right before it decides anything.

use std::collections::{HashMap, HashSet};

use bollard::models::{ContainerInspectResponse, ContainerSummary, ImageSummary, Network, Volume};
use bollard::query_parameters::{ListImagesOptions, ListNetworksOptions, ListVolumesOptions};
use futures_util::stream::{self, StreamExt as _, TryStreamExt as _};
use serde::Deserialize;

use super::RemovalTarget;
use crate::origin::if_there;
use crate::shown::{plain_id, COMPOSE_PROJECT};
use crate::{Engine, EngineCause, EngineError, EngineKind};

const AT_ONCE: usize = 8;
/// The bytes that are read of one answer of the own API of Podman.
const PODMAN_ANSWER: usize = 1024 * 1024;

pub(super) struct Seen {
    pub(super) kind: EngineKind,
    /// Every one has its mounts.
    pub(super) containers: Vec<ContainerSummary>,
    /// The inspect answers by ID: of every container on Podman, else of those of the
    /// target.
    pub(super) inspected: HashMap<String, ContainerInspectResponse>,
    pub(super) images: Vec<ImageSummary>,
    pub(super) volumes: Vec<Volume>,
    pub(super) networks: Vec<Network>,
    /// The containers of the target that hold a pod of Podman.
    pub(super) infra: HashSet<String>,
    /// Whether Podman made each volume of the target itself.
    pub(super) made_by_podman: HashMap<String, bool>,
}

/// The own API of Podman says these; the API of Docker that it serves does not
/// (3.4.4, measured).
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct PodmanObject {
    anonymous: bool,
    is_infra: bool,
}

impl Seen {
    /// The containers of `target`.
    pub(super) fn of<'a>(
        &'a self,
        target: &'a RemovalTarget,
    ) -> impl Iterator<Item = &'a ContainerSummary> {
        let own = move |one: &&ContainerSummary| is_part(one, target);
        self.containers.iter().filter(own)
    }

    pub(super) fn image(&self, id: &str) -> Option<&ImageSummary> {
        self.images.iter().find(|image| plain_id(&image.id) == id)
    }

    pub(super) fn network(&self, id: &str) -> Option<&Network> {
        let mut networks = self.networks.iter();
        networks.find(|network| network.id.as_deref() == Some(id))
    }

    pub(super) fn volume(&self, name: &str) -> Option<&Volume> {
        self.volumes.iter().find(|volume| volume.name == name)
    }
}

fn is_part(one: &ContainerSummary, target: &RemovalTarget) -> bool {
    match target {
        RemovalTarget::Container(id) => one.id.as_ref() == Some(id),
        RemovalTarget::Project(name) => {
            let labels = one.labels.as_ref();
            labels.and_then(|labels| labels.get(COMPOSE_PROJECT)) == Some(name)
        }
        RemovalTarget::Image(_) => false,
    }
}

/// The names of the volumes that `one` mounts.
pub(super) fn volumes_of(one: &ContainerSummary) -> impl Iterator<Item = &str> {
    let mounts = one.mounts.iter().flatten();
    let volumes = mounts.filter(|mount| mount.typ.as_deref() == Some("volume"));
    volumes.filter_map(|mount| mount.name.as_deref())
}

impl Engine {
    /// The state now, with the details of the containers of `target`. Any failure fails
    /// the whole read: what is in use must never look unused.
    pub(super) async fn seen(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
    ) -> Result<Seen, EngineError> {
        Box::pin(self.read_all(kind, target)).await
    }

    async fn read_all(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
    ) -> Result<Seen, EngineError> {
        let docker = self.docker();
        let every = ListImagesOptions {
            all: true,
            ..ListImagesOptions::default()
        };
        let (listed, images, volumes, networks) = tokio::try_join!(
            self.every_container(),
            self.call(docker.list_images(Some(every))),
            self.call(docker.list_volumes(None::<ListVolumesOptions>)),
            self.call(docker.list_networks(None::<ListNetworksOptions>)),
        )?;
        let (containers, inspected) = self.inspected(kind, target, listed).await?;
        let mut seen = Seen {
            kind,
            containers,
            inspected,
            images,
            volumes: volumes.volumes.unwrap_or_default(),
            networks,
            infra: HashSet::new(),
            made_by_podman: HashMap::new(),
        };
        if kind == EngineKind::Podman {
            self.ask_podman(&mut seen, target).await?;
        }
        Ok(seen)
    }

    async fn inspected(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
        listed: Vec<ContainerSummary>,
    ) -> Result<
        (
            Vec<ContainerSummary>,
            HashMap<String, ContainerInspectResponse>,
        ),
        EngineError,
    > {
        // Collected first: a lazy `map` over borrows makes a future that is not `Send`.
        let read: Vec<_> = listed
            .into_iter()
            .map(async |mut one: ContainerSummary| {
                let is_asked =
                    kind == EngineKind::Podman || one.mounts.is_none() || is_part(&one, target);
                if !is_asked {
                    return Ok::<_, EngineError>(Some((one, None)));
                }
                let id = one.id.as_deref().unwrap_or_default();
                // One that was removed since the list was read uses nothing.
                let Some(inspected) = if_there(self.inspect(id).await)? else {
                    return Ok(None);
                };
                one.mounts = one.mounts.or_else(|| inspected.mounts.clone());
                Ok(Some((one, Some(inspected))))
            })
            .collect();
        let read: Vec<_> = stream::iter(read).buffered(AT_ONCE).try_collect().await?;
        let mut inspected = HashMap::new();
        let containers = read.into_iter().flatten().map(|(one, own)| {
            if let (Some(id), Some(own)) = (one.id.clone(), own) {
                inspected.insert(id, own);
            }
            one
        });
        let containers = containers.collect();
        Ok((containers, inspected))
    }

    async fn ask_podman(&self, seen: &mut Seen, target: &RemovalTarget) -> Result<(), EngineError> {
        let own: Vec<&ContainerSummary> = seen.of(target).collect();
        let volumes: HashSet<String> = own
            .iter()
            .flat_map(|one| volumes_of(one))
            .filter(|name| is_volume_name(name))
            .map(str::to_owned)
            .collect();
        let ids: Vec<String> = own.iter().filter_map(|one| one.id.clone()).collect();
        for id in ids {
            let read = if_there(self.podman_object(&id, of_container).await)?;
            if read.is_some_and(|read| read.is_infra) {
                seen.infra.insert(id);
            }
        }
        for name in volumes {
            if let Some(read) = if_there(self.podman_object(&name, of_volume).await)? {
                seen.made_by_podman.insert(name, read.anonymous);
            }
        }
        Ok(())
    }

    async fn podman_object(
        &self,
        id: &str,
        path_of: fn(&str) -> Option<String>,
    ) -> Result<PodmanObject, EngineError> {
        let (body, is_cut) = self.call(self.raw_body(id, path_of, PODMAN_ANSWER)).await?;
        let read = serde_json::from_slice(&body).ok().filter(|_| !is_cut);
        read.ok_or_else(|| EngineCause::BadAnswer.into())
    }
}

/// A volume name that a path and an argument may hold: a letter or a digit first.
pub(super) fn is_volume_name(name: &str) -> bool {
    let known = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-');
    let starts = name.bytes().next();
    name.len() <= 255
        && starts.is_some_and(|byte| byte.is_ascii_alphanumeric())
        && name.bytes().all(known)
}

fn of_container(export: &str) -> Option<String> {
    podman_path(export, "/libpod/containers/")
}

fn of_volume(export: &str) -> Option<String> {
    podman_path(export, "/libpod/volumes/")
}

/// `/v1.40/containers/<id>/export` as `/v1.40/libpod/volumes/<id>/json`.
fn podman_path(export: &str, folder: &str) -> Option<String> {
    let path = export.strip_suffix("/export")?;
    let (version, id) = path.split_once("/containers/")?;
    Some(format!("{version}{folder}{id}/json"))
}
