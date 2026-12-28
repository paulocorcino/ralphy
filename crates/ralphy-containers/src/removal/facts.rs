//! What a removal reads of single objects. What an engine never changes for an ID, as the
//! settings of a container, is read once in a removal, also when the lists are read again.

use std::collections::{HashMap, HashSet};

use bollard::models::{ContainerInspectResponse, ContainerSummary};
use bollard::models::{ImageHistoryResponseItem, ImageSummary};
use futures_util::stream::{self, StreamExt as _, TryStreamExt as _};
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::blocked::container_name;
use super::seen::{volumes_of, Seen};
use super::volumes::is_volume_name;
use super::RemovalTarget;
use crate::origin::if_there;
use crate::shown::plain_id;
use crate::{Engine, EngineCause, EngineError};

const AT_ONCE: usize = 8;
/// The bytes that are read of one answer of the own API of Podman.
const PODMAN_ANSWER: usize = 1024 * 1024;

/// By ID.
#[derive(Default)]
pub(super) struct Facts {
    pub(super) inspected: HashMap<String, ContainerInspectResponse>,
    pub(super) podman: HashMap<String, PodmanContainer>,
    /// An image whose history could not be read is not here.
    pub(super) histories: HashMap<String, Vec<ImageHistoryResponseItem>>,
}

/// The own API of Podman says these; the API of Docker that it serves does not
/// (3.4.4, measured).
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct PodmanContainer {
    pub(super) is_infra: bool,
    /// Before the volumes that Podman makes for it.
    pub(super) created: String,
    /// The containers that it needs: those of its namespaces, and those of `--requires`.
    pub(super) dependencies: Option<Vec<String>>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct PodmanVolume {
    /// Podman made it with a container, and removes it with each `--rm` container that
    /// mounts it, also when the operator gave it to that one (3.4.4, measured).
    pub(super) anonymous: bool,
    pub(super) created_at: String,
}

impl Engine {
    /// Reads the settings of the containers that `is_asked` takes and that are not known.
    pub(super) async fn inspect_new(
        &self,
        seen: &mut Seen,
        is_asked: impl Fn(&ContainerSummary) -> bool,
    ) -> Result<(), EngineError> {
        let known = &seen.facts.inspected;
        let asked = seen.containers.iter().filter(|one| is_asked(one));
        let ids = asked.filter_map(|one| Some((one.id.clone()?, container_name(one))));
        let new = ids.filter(|(id, _)| !known.contains_key(id));
        // Collected first: a lazy `map` over borrows makes a future that is not `Send`.
        let read: Vec<_> = new
            .map(async |(id, name): (String, String)| {
                let found = if_there(self.inspect(&id).await);
                let found = found.map_err(|error| error.of_container(name))?;
                Ok::<_, EngineError>((id, found))
            })
            .collect();
        let read: Vec<_> = stream::iter(read).buffered(AT_ONCE).try_collect().await?;
        for (id, found) in read {
            match found {
                Some(found) => drop(seen.facts.inspected.insert(id, found)),
                // One that was removed since the list was read uses nothing.
                None => seen.containers.retain(|one| one.id.as_ref() != Some(&id)),
            }
        }
        for one in &mut seen.containers {
            if one.mounts.is_none() {
                let own = one.id.as_ref().and_then(|id| seen.facts.inspected.get(id));
                one.mounts = own.and_then(|own| own.mounts.clone());
            }
        }
        Ok(())
    }

    /// Reads the histories of `images` that are not known, within the time of an extra
    /// read. One that is missing then keeps each image: nothing says what is built on it.
    pub(super) async fn read_histories(&self, images: &[ImageSummary], facts: &mut Facts) {
        let ids = images.iter().map(|image| plain_id(&image.id).to_owned());
        let new = ids.filter(|id| !facts.histories.contains_key(id));
        let read: Vec<_> = new
            .map(async |id: String| {
                let history = self.history(&id).await;
                (id, history)
            })
            .collect();
        let mut read = stream::iter(read).buffer_unordered(AT_ONCE);
        let every = async {
            while let Some((id, history)) = read.next().await {
                if let Ok(history) = history {
                    facts.histories.insert(id, history);
                }
            }
        };
        if tokio::time::timeout(self.limits().extra, every)
            .await
            .is_err()
        {
            log::warn!("the histories of the images took too long for a removal");
        }
    }

    /// Asks Podman about every container that is not known, and about the volumes of
    /// `target`: the name of a volume can come back, so they are asked each time.
    pub(super) async fn ask_podman(
        &self,
        seen: &mut Seen,
        target: &RemovalTarget,
    ) -> Result<(), EngineError> {
        let ids = seen.containers.iter().filter_map(|one| one.id.clone());
        let new = ids.filter(|id| !seen.facts.podman.contains_key(id));
        let containers = self.podman_objects(new.collect(), of_container).await;
        let containers = containers.map_err(|(id, error)| {
            let mut listed = seen.containers.iter();
            match listed.find(|one| one.id.as_ref() == Some(&id)) {
                Some(one) => error.of_container(container_name(one)),
                None => error,
            }
        })?;
        seen.facts.podman.extend(containers);
        let own = seen.of(target).flat_map(volumes_of);
        let names: HashSet<&str> = own.filter(|name| is_volume_name(name)).collect();
        let names = names.into_iter().map(str::to_owned).collect();
        let volumes = self.podman_objects(names, of_volume).await;
        seen.podman_volumes = volumes.map_err(|(_, error)| error)?;
        Ok(())
    }

    /// The objects `ids` that are there, as the own API of Podman gives them. An error
    /// comes with the ID of its object.
    async fn podman_objects<T: DeserializeOwned>(
        &self,
        ids: Vec<String>,
        path_of: fn(&str) -> Option<String>,
    ) -> Result<HashMap<String, T>, (String, EngineError)> {
        let read: Vec<_> = ids
            .into_iter()
            .map(
                async |id: String| match if_there(self.podman_object(&id, path_of).await) {
                    Ok(found) => Ok(found.map(|found| (id, found))),
                    Err(error) => Err((id, error)),
                },
            )
            .collect();
        let read: Vec<_> = stream::iter(read).buffered(AT_ONCE).try_collect().await?;
        Ok(read.into_iter().flatten().collect())
    }

    async fn podman_object<T: DeserializeOwned>(
        &self,
        id: &str,
        path_of: fn(&str) -> Option<String>,
    ) -> Result<T, EngineError> {
        let (body, is_cut) = self.call(self.raw_body(id, path_of, PODMAN_ANSWER)).await?;
        let read = serde_json::from_slice(&body).ok().filter(|_| !is_cut);
        read.ok_or_else(|| EngineCause::BadAnswer.into())
    }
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
