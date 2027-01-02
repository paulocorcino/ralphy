//! The images, the volumes and the networks of an engine (ADR-0105 D9). Who uses
//! each one comes from the list of the containers of the same read, so the two never
//! disagree.

use bollard::models::{ContainerSummary, ImageSummary};
use bollard::query_parameters::{ListImagesOptions, ListNetworksOptions, ListVolumesOptions};
use futures_util::stream::{self, StreamExt as _, TryStreamExt as _};

use crate::origin::if_there;
use crate::shown::{images, networks, volumes, Used};
use crate::{Engine, EngineCause, EngineError, EngineKind, ObjectKind, Objects};

mod built;
mod detail;
mod sizes;

/// The calls about single objects that are made at the same time.
const AT_ONCE: usize = 8;

impl Engine {
    /// The objects of the kind `what`, and how many are over the limit of one answer.
    /// All of it takes no longer than one call may.
    pub async fn objects(
        &self,
        kind: EngineKind,
        what: ObjectKind,
    ) -> Result<(Objects, usize), EngineError> {
        let read = Box::pin(self.read_objects(kind, what));
        let read = tokio::time::timeout(self.limits().call, read);
        read.await.map_err(|_elapsed| EngineCause::TimedOut)?
    }

    async fn read_objects(
        &self,
        kind: EngineKind,
        what: ObjectKind,
    ) -> Result<(Objects, usize), EngineError> {
        let most = self.limits().objects;
        Ok(match what {
            ObjectKind::Images => {
                let (containers, every) =
                    tokio::try_join!(self.every_container(), self.listed_images())?;
                let built = self.built_on(&every).await;
                let listed = first(&every, most);
                let used = Used::images(&containers);
                let images = images(listed, &used, built.as_ref(), &every);
                (Objects::Images(images), every.len() - listed.len())
            }
            ObjectKind::Volumes => {
                let docker = self.docker();
                let list = self.call(docker.list_volumes(None::<ListVolumesOptions>));
                let (containers, list) = tokio::try_join!(self.containers_with_mounts(), list)?;
                let every = list.volumes.unwrap_or_default();
                let listed = first(&every, most);
                let volumes = volumes(kind, listed, &Used::volumes(&containers));
                (Objects::Volumes(volumes), every.len() - listed.len())
            }
            ObjectKind::Networks => {
                let docker = self.docker();
                let list = self.call(docker.list_networks(None::<ListNetworksOptions>));
                let (containers, every) = tokio::try_join!(self.every_container(), list)?;
                let listed = first(&every, most);
                let networks = networks(kind, listed, &Used::networks(&containers));
                (Objects::Networks(networks), every.len() - listed.len())
            }
        })
    }

    pub(crate) async fn listed_images(&self) -> Result<Vec<ImageSummary>, EngineError> {
        let docker = self.docker();
        self.call(docker.list_images(None::<ListImagesOptions>))
            .await
    }

    /// The containers with their mounts. Podman 3.4.4 lists none (measured), so the
    /// inspect of each one gives them. A failure fails the read: a volume in use
    /// must never look unused.
    async fn containers_with_mounts(&self) -> Result<Vec<ContainerSummary>, EngineError> {
        let listed = self.every_container().await?;
        // Collected first: a lazy `map` over borrows makes a future that is not `Send`.
        let read: Vec<_> = listed
            .into_iter()
            .map(|one| self.with_mounts(one))
            .collect();
        stream::iter(read).buffered(AT_ONCE).try_collect().await
    }

    async fn with_mounts(
        &self,
        mut listed: ContainerSummary,
    ) -> Result<ContainerSummary, EngineError> {
        if listed.mounts.is_none() {
            let id = listed.id.as_deref().unwrap_or_default();
            // One that was removed since the list was read uses nothing.
            let inspected = if_there(self.inspect(id).await)?;
            listed.mounts = inspected.and_then(|inspected| inspected.mounts);
        }
        Ok(listed)
    }
}

/// The first `most` of `list`.
fn first<T>(list: &[T], most: usize) -> &[T] {
    list.get(..most).unwrap_or(list)
}
