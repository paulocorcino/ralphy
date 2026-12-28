//! The reads behind the origin of one container (ADR-0105 D18).

use std::collections::HashSet;
use std::future::Future;

use bollard::models::{ImageHistoryResponseItem, ImageSummary};
use bollard::query_parameters::{InspectImageOptions, ListContainersOptions};
use bollard::query_parameters::{ListImagesOptions, ListNetworksOptions};
use futures_util::future::join_all;

use crate::shown::origin::{container_origin, network, Base, Image, Read};
use crate::{ContainerOrigin, Engine, EngineCause, EngineError, EngineKind, LabelPaths};

mod changes;

/// The images of this host whose history is compared, the newest first.
const MOST_BASES: usize = 8;
/// What an image with no name has as its name.
const NO_NAME: &str = "<none>:<none>";

impl Engine {
    /// Where the container `id` of this engine, which is of `kind`, comes from, and what
    /// it reaches. All of it takes no longer than one call may.
    pub async fn origin(
        &self,
        kind: EngineKind,
        id: &str,
    ) -> Result<(ContainerOrigin, LabelPaths), EngineError> {
        let read = Box::pin(self.read_origin(kind, id));
        let read = tokio::time::timeout(self.limits().call, read);
        match read.await {
            Ok(read) => Ok(container_origin(read?, self.limits().detail)),
            Err(_elapsed) => Err(EngineCause::TimedOut.into()),
        }
    }

    async fn read_origin(&self, kind: EngineKind, id: &str) -> Result<Read, EngineError> {
        let inspected = self.inspect(id).await?;
        // A plain ID, because `sha256:` is no part of a path.
        let image = inspected.image.as_deref();
        let image = image.map(|image| image.trim_start_matches("sha256:"));
        let docker = self.docker();
        let own = network::own_networks(&inspected);
        let running = async {
            let running = docker.list_containers(None::<ListContainersOptions>);
            let running = self.call(running).await?;
            let neighbors = network::neighbor_ids(id, own, &running);
            let aliases = self.aliases(neighbors).await;
            Ok::<_, EngineError>((running, aliases))
        };
        let networks = self.call(docker.list_networks(None::<ListNetworksOptions>));
        let (image, changes, networks, running) = tokio::join!(
            self.image(image.unwrap_or_default()),
            self.extra(self.changed_files(id)),
            self.extra(networks),
            running,
        );
        let (running, aliases) = running?;
        Ok(Read {
            kind,
            inspected,
            image: image?,
            changes,
            networks: networks.unwrap_or_default(),
            running,
            aliases,
        })
    }

    /// A part that the answer can go without: `None` when it fails or takes long.
    pub(crate) async fn extra<T>(
        &self,
        part: impl Future<Output = Result<T, EngineError>>,
    ) -> Option<T> {
        match tokio::time::timeout(self.limits().extra, part).await {
            Ok(Ok(part)) => Some(part),
            Ok(Err(_)) | Err(_) => None,
        }
    }

    /// `None` when the engine has no image `id`.
    pub(crate) async fn image(&self, id: &str) -> Result<Option<Image>, EngineError> {
        if id.is_empty() {
            return Ok(None);
        }
        let docker = self.docker();
        let inspect = self.call(docker.inspect_image(id, None::<InspectImageOptions>));
        let (inspected, history) = tokio::join!(inspect, self.history(id));
        let (Some(inspected), Some(history)) = (if_there(inspected)?, if_there(history)?) else {
            return Ok(None);
        };
        let base = self.extra(self.base(id, &history)).await.flatten();
        Ok(Some(Image {
            config: inspected.config.unwrap_or_default(),
            history,
            base,
        }))
    }

    pub(crate) async fn history(
        &self,
        id: &str,
    ) -> Result<Vec<ImageHistoryResponseItem>, EngineError> {
        self.call(self.docker().image_history(id)).await
    }

    /// The image with a name on this host whose history is the longest end of `history`,
    /// which is that of the image `id`. `BuildKit` gives its layers no ID, so the time
    /// that the base was made finds it.
    async fn base(
        &self,
        id: &str,
        history: &[ImageHistoryResponseItem],
    ) -> Result<Option<Base>, EngineError> {
        let images = self.docker().list_images(None::<ListImagesOptions>);
        let images = self.call(images).await?;
        let times: HashSet<i64> = history.iter().map(|entry| entry.created).collect();
        let mut likely: Vec<(&ImageSummary, &String)> = images
            .iter()
            .filter(|image| times.contains(&image.created) && !image.id.ends_with(id))
            .filter_map(|image| {
                let mut names = image.repo_tags.iter();
                Some((image, names.find(|name| *name != NO_NAME)?))
            })
            .collect();
        likely.sort_by_key(|(image, _)| std::cmp::Reverse(image.created));
        likely.truncate(MOST_BASES);
        let read = likely.into_iter().map(async |(image, name)| {
            let own = self.history(image.id.trim_start_matches("sha256:")).await;
            let entries = own.ok().filter(|own| is_older_end(own, history))?.len();
            let name = name.clone();
            Some(Base { name, entries })
        });
        let found = join_all(read).await;
        Ok(found.into_iter().flatten().max_by_key(|base| base.entries))
    }
}

/// `None` for an answer that says that the engine has no such thing.
pub(crate) fn if_there<T>(answer: Result<T, EngineError>) -> Result<Option<T>, EngineError> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if *error.cause() == EngineCause::Refused { status: 404 } => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether `base` is a history that `history` goes on from.
pub(crate) fn is_older_end(
    base: &[ImageHistoryResponseItem],
    history: &[ImageHistoryResponseItem],
) -> bool {
    let key = |entry: &ImageHistoryResponseItem| (entry.created, entry.created_by.clone());
    !base.is_empty()
        && base.len() < history.len()
        && base
            .iter()
            .rev()
            .zip(history.iter().rev())
            .all(|(a, b)| key(a) == key(b))
}
