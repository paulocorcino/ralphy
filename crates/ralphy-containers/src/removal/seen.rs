//! What a removal reads of an engine right before it decides anything.

use bollard::models::{ContainerSummary, ImageSummary, Network, Volume};
use bollard::query_parameters::{ListImagesOptions, ListNetworksOptions, ListVolumesOptions};

use super::facts::{Facts, PodmanVolume};
use super::{ItemKind, RemovalTarget};
use crate::shown::{plain_id, COMPOSE_PROJECT};
use crate::{Engine, EngineError, EngineKind};

/// The state now. A list that the step did not ask for is empty, so only what was asked
/// is looked for in it.
pub(super) struct Seen {
    pub(super) kind: EngineKind,
    /// Every one has its mounts when the containers or the volumes were asked for.
    pub(super) containers: Vec<ContainerSummary>,
    pub(super) images: Vec<ImageSummary>,
    pub(super) volumes: Vec<Volume>,
    pub(super) networks: Vec<Network>,
    /// What Podman alone says of the volumes of the target, by name.
    pub(super) podman_volumes: std::collections::HashMap<String, PodmanVolume>,
    pub(super) facts: Facts,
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
        RemovalTarget::Containers(ids) => one.id.as_ref().is_some_and(|id| ids.contains(id)),
        RemovalTarget::Project(name) => {
            let labels = one.labels.as_ref();
            labels.and_then(|labels| labels.get(COMPOSE_PROJECT)) == Some(name)
        }
        RemovalTarget::Image(_) | RemovalTarget::Volumes(_) | RemovalTarget::Networks(_) => false,
    }
}

/// The names of the volumes that `one` mounts.
pub(super) fn volumes_of(one: &ContainerSummary) -> impl Iterator<Item = &str> {
    let mounts = one.mounts.iter().flatten();
    let volumes = mounts.filter(|mount| mount.typ.as_deref() == Some("volume"));
    volumes.filter_map(|mount| mount.name.as_deref())
}

impl Engine {
    /// The state that a step on the kinds `asked` needs: always the containers, which use
    /// the rest. `facts` are those of the step before. Any failure fails the whole read:
    /// what is in use must never look unused.
    pub(super) async fn seen(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
        asked: &[ItemKind],
        facts: Facts,
    ) -> Result<Seen, EngineError> {
        Box::pin(self.read_asked(kind, target, asked, facts)).await
    }

    async fn read_asked(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
        asked: &[ItemKind],
        mut facts: Facts,
    ) -> Result<Seen, EngineError> {
        let has = |kind: ItemKind| asked.contains(&kind);
        // The histories take the longest, so who uses an image is read after them.
        let images = self.images_if(has(ItemKind::Image)).await?;
        self.read_histories(&images, &mut facts).await;
        let (containers, volumes, networks) = tokio::try_join!(
            self.every_container(),
            self.volumes_if(has(ItemKind::Volume)),
            self.networks_if(has(ItemKind::Network)),
        )?;
        let mut seen = Seen {
            kind,
            containers,
            images,
            volumes,
            networks,
            podman_volumes: std::collections::HashMap::new(),
            facts,
        };
        if !has(ItemKind::Container) {
            if has(ItemKind::Volume) {
                self.inspect_new(&mut seen, |one| one.mounts.is_none())
                    .await?;
            }
            return Ok(seen);
        }
        self.inspect_new(&mut seen, |_| true).await?;
        // A stop can take volumes with the container, also when none was asked for.
        if !has(ItemKind::Volume) && seen.of(target).any(|one| seen.may_go_at_stop(one)) {
            seen.volumes = self.volumes_if(true).await?;
        }
        if kind == EngineKind::Podman {
            self.ask_podman(&mut seen, target).await?;
        }
        Ok(seen)
    }

    async fn images_if(&self, is_asked: bool) -> Result<Vec<ImageSummary>, EngineError> {
        if !is_asked {
            return Ok(Vec::new());
        }
        let every = ListImagesOptions {
            all: true,
            ..ListImagesOptions::default()
        };
        self.call(self.docker().list_images(Some(every))).await
    }

    async fn volumes_if(&self, is_asked: bool) -> Result<Vec<Volume>, EngineError> {
        if !is_asked {
            return Ok(Vec::new());
        }
        self.every_volume().await
    }

    pub(super) async fn every_volume(&self) -> Result<Vec<Volume>, EngineError> {
        let list = self.docker().list_volumes(None::<ListVolumesOptions>);
        Ok(self.call(list).await?.volumes.unwrap_or_default())
    }

    async fn networks_if(&self, is_asked: bool) -> Result<Vec<Network>, EngineError> {
        if !is_asked {
            return Ok(Vec::new());
        }
        let docker = self.docker();
        self.call(docker.list_networks(None::<ListNetworksOptions>))
            .await
    }
}
