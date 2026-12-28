//! The origin of one container: what made it, what it changed and what it reaches.

use std::collections::{BTreeSet, HashMap};

use bollard::models::{ContainerInspectResponse, ContainerSummary};
use bollard::models::{ImageConfig, ImageHistoryResponseItem, Network};
use serde::Serialize;

use super::size::Room;
use super::{container_detail, ComposeProject, COMPOSE_SERVICE};
use crate::aliases::Aliases;
use crate::EngineKind;

mod changes;
mod dockerfile;
pub(crate) mod network;
mod run;

pub(crate) use changes::changes;
pub use changes::{Change, ChangeKind};
pub(crate) use dockerfile::Base;
pub use dockerfile::{Layer, RebuiltDockerfile, RebuiltLine};
pub use network::{ContainerNetwork, Neighbor};
pub use run::RunShell;

const COMPOSE_FILES: &str = "com.docker.compose.project.config_files";
const COMPOSE_FOLDER: &str = "com.docker.compose.project.working_dir";

/// What may be shown of the origin of one container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerOrigin {
    pub compose: Option<ComposeProject>,
    /// The newest first; empty when the engine has no history of the image.
    pub layers: Vec<Layer>,
    pub rebuilt: Option<RebuiltDockerfile>,
    /// The command that makes such a container, in the quotes of this host.
    pub run: String,
    pub run_shell: RunShell,
    /// `None` when the engine did not say it in time.
    pub changes: Option<Vec<Change>>,
    pub networks: Vec<ContainerNetwork>,
    /// Items of the lists are left out, to stay under a limit.
    pub truncated: bool,
}

/// The paths that the labels of a container name. Who made the image wrote them, so
/// they are no part of an answer: only a file of a project may be (ADR-0105 D18).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct LabelPaths {
    pub compose_files: Vec<String>,
    /// The folder and the service of an image that compose built.
    pub build: Option<(String, String)>,
}

impl std::fmt::Debug for LabelPaths {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LabelPaths({} compose files)", self.compose_files.len())
    }
}

/// The answers of an engine about one container.
#[derive(Debug)]
pub(crate) struct Read {
    pub(crate) kind: EngineKind,
    pub(crate) inspected: ContainerInspectResponse,
    /// `None` for an image that the engine has no more.
    pub(crate) image: Option<Image>,
    /// The files that changed, and whether some are left out.
    pub(crate) changes: Option<(Vec<Change>, bool)>,
    /// The networks of the engine, and its containers that run.
    pub(crate) networks: Vec<Network>,
    pub(crate) running: Vec<ContainerSummary>,
    /// Those of the containers that are on a network of this one.
    pub(crate) aliases: Aliases,
}

#[derive(Debug)]
pub(crate) struct Image {
    pub(crate) config: ImageConfig,
    /// The newest first, as the engine gives it.
    pub(crate) history: Vec<ImageHistoryResponseItem>,
    pub(crate) base: Option<Base>,
}

/// The origin in `read`, in at most `most` bytes of JSON.
pub(crate) fn container_origin(read: Read, most: usize) -> (ContainerOrigin, LabelPaths) {
    let inspected = read.inspected;
    let id = inspected.id.clone().unwrap_or_default();
    let config = inspected.config.clone().unwrap_or_default();
    let host = inspected.host_config.clone().unwrap_or_default();
    let endpoints = network::own_networks(&inspected);
    // The run command has a name for each item of the detail: half is enough for it.
    let detail = container_detail(read.kind, inspected, most / 2);
    let image = read.image;
    let of_image = image.as_ref().map(|image| &image.config);
    let given = run::Given::of(read.kind, &config, &host, of_image);
    let labels = config.labels.as_ref();
    let (layers, rebuilt) = history_of(image.as_ref(), config.env.as_ref(), labels);
    let changes = read.changes;
    let is_cut = detail.truncated || changes.as_ref().is_some_and(|(_, is_cut)| *is_cut);
    let origin = ContainerOrigin {
        compose: detail.compose.clone(),
        layers,
        rebuilt,
        run: run::run_command(read.kind, &detail, &given),
        run_shell: RunShell::of_this_host(),
        changes: changes.map(|(changes, _)| changes),
        networks: network::networks(
            &id,
            endpoints,
            &read.networks,
            (&read.running, &read.aliases),
        ),
        truncated: is_cut,
    };
    (
        cut(origin, most),
        label_paths(config.labels.as_ref(), of_image),
    )
}

/// The layers of `image`, and the Dockerfile that its history gives. A container or
/// an image has the `environment` and the `labels` that mark what a line may show.
pub(crate) fn history_of(
    image: Option<&Image>,
    environment: Option<&Vec<String>>,
    labels: Option<&HashMap<String, String>>,
) -> (Vec<Layer>, Option<RebuiltDockerfile>) {
    let of_image = image.map(|image| &image.config);
    let known = dockerfile::Known {
        variables: names(environment),
        labels: labels
            .into_iter()
            .flatten()
            .map(|(key, _)| key.clone())
            .collect(),
        command: of_image
            .and_then(|image| image.cmd.clone())
            .unwrap_or_default(),
        has_entrypoint: of_image
            .and_then(|image| image.entrypoint.as_ref())
            .is_some_and(|words| !words.is_empty()),
    };
    let rebuilt =
        image.and_then(|image| dockerfile::rebuilt(&image.history, image.base.as_ref(), &known));
    let (layers, rebuilt) = rebuilt.unzip();
    (layers.unwrap_or_default(), rebuilt)
}

fn names(environment: Option<&Vec<String>>) -> BTreeSet<String> {
    let entries = environment.into_iter().flatten();
    let names = entries.map(|entry| {
        entry
            .split_once('=')
            .map_or(entry.as_str(), |(name, _)| name)
    });
    names.map(str::to_owned).collect()
}

/// The paths that the `labels` of a container name, for one that runs `image`.
pub(crate) fn label_paths(
    labels: Option<&HashMap<String, String>>,
    image: Option<&ImageConfig>,
) -> LabelPaths {
    let label = |key: &str| labels?.get(key).cloned();
    let files = label(COMPOSE_FILES).unwrap_or_default();
    // The container of any service has the label, but only an image that compose built.
    let built = image.and_then(|image| image.labels.as_ref()?.get(COMPOSE_SERVICE).cloned());
    LabelPaths {
        compose_files: files
            .split(',')
            .map(|file| file.trim().to_owned())
            .collect(),
        build: label(COMPOSE_FOLDER).zip(built),
    }
}

/// `origin` in at most `most` bytes of JSON. Whole items leave the ends of the lists.
fn cut(mut origin: ContainerOrigin, most: usize) -> ContainerOrigin {
    let networks = std::mem::take(&mut origin.networks);
    let layers = std::mem::take(&mut origin.layers);
    let rebuilt = origin.rebuilt.take();
    let changes = origin.changes.take();
    let mut room = Room::around(&origin, most);
    origin.networks = room.keep(networks);
    origin.layers = room.keep(layers);
    origin.rebuilt = rebuilt.map(|rebuilt| RebuiltDockerfile {
        lines: room.keep(rebuilt.lines),
    });
    origin.changes = changes.map(|changes| room.keep(changes));
    origin.truncated |= room.is_cut();
    origin
}
