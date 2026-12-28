//! The origin of one container (ADR-0105 D18), and its files that a project of this
//! host has. A label is written by who made the image, so its path is only answered
//! as a file of a registered project.

use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

use ralphy_containers::{Change, ContainerNetwork, ContainerOrigin};
use ralphy_containers::{LabelPaths, Layer, RebuiltDockerfile, RunShell};

use super::one::OneRead;
use super::{Containers, EngineKey, ObjectId};
use crate::confine::confine;
use crate::dir_list::MAX_PATH_BYTES;
use crate::registry::{self, RegistryStore};
use crate::routes::blocking_read;

/// The compose files of one label that are looked for.
const MOST_FILES: usize = 8;
/// How long the files are looked for: a folder of a project can be on a slow disk.
const FILES_LIMIT: Duration = Duration::from_secs(3);
const DOCKERFILE: &str = "Dockerfile";

/// The origin of a container, with its fields at the top of the reply.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Origin {
    #[serde(skip_serializing_if = "Option::is_none")]
    compose: Option<Compose>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dockerfile: Option<ProjectFile>,
    layers: Vec<Layer>,
    /// Only when no project has the real one.
    #[serde(skip_serializing_if = "Option::is_none")]
    rebuilt: Option<RebuiltDockerfile>,
    run: String,
    run_shell: RunShell,
    changes: Option<Vec<Change>>,
    networks: Vec<ContainerNetwork>,
    truncated: bool,
}

#[derive(Debug, serde::Serialize)]
struct Compose {
    project: String,
    service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<ProjectFile>,
}

/// A file as a project of this host and a path inside it.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct ProjectFile {
    repo: String,
    path: String,
}

/// The files that the labels of a container lead to.
#[derive(Debug, Default)]
pub(super) struct Files {
    pub(super) compose: Option<ProjectFile>,
    pub(super) dockerfile: Option<ProjectFile>,
}

impl Origin {
    fn with(origin: ContainerOrigin, files: Files) -> Self {
        Self {
            compose: origin.compose.map(|compose| Compose {
                project: compose.project,
                service: compose.service,
                file: files.compose,
            }),
            rebuilt: origin.rebuilt.filter(|_| files.dockerfile.is_none()),
            dockerfile: files.dockerfile,
            layers: origin.layers,
            run: origin.run,
            run_shell: origin.run_shell,
            changes: origin.changes,
            networks: origin.networks,
            truncated: origin.truncated,
        }
    }
}

impl Containers {
    /// The origin of the container `id` of `engine` now, with the projects of `registry`.
    pub(crate) async fn origin(
        &self,
        engine: &EngineKey,
        id: &ObjectId,
        registry: &Path,
    ) -> anyhow::Result<OneRead<Origin>> {
        let read = self.read_one(engine, async |kind, client| {
            let (origin, paths) = client.origin(kind, id.as_str()).await?;
            let files = files_of(registry.to_owned(), paths).await;
            Ok(Origin::with(origin, files))
        });
        read.await
    }
}

/// The files that `paths` lead to in the projects of `registry`.
pub(super) async fn files_of(registry: PathBuf, paths: LabelPaths) -> Files {
    found_within(FILES_LIMIT, move || files(&registry, &paths)).await
}

/// What `find` finds on a thread of its own, or no file after `limit`.
async fn found_within(limit: Duration, find: impl FnOnce() -> Files + Send + 'static) -> Files {
    let found = tokio::time::timeout(limit, blocking_read(find)).await;
    if found.is_err() {
        tracing::warn!("the files of a container were not found in time");
    }
    found.ok().flatten().unwrap_or_default()
}

fn files(registry: &Path, paths: &LabelPaths) -> Files {
    let projects = match registry::load_from(registry) {
        Ok(projects) => projects,
        Err(error) => {
            let error = format!("{error:#}");
            tracing::warn!(error, "no project for the files of a container");
            return Files::default();
        }
    };
    let compose = paths.compose_files.iter().take(MOST_FILES);
    let mut compose = compose.filter_map(|path| project_file(&projects, path));
    Files {
        compose: compose.next(),
        dockerfile: dockerfile(&projects, paths),
    }
}

/// The Dockerfile of an image that compose built. No label names it, only the folder of
/// the compose file and the service, so it is one of the two usual places, and none when
/// both have one.
fn dockerfile(projects: &RegistryStore, paths: &LabelPaths) -> Option<ProjectFile> {
    let (folder, service) = paths.build.as_ref()?;
    let folder = Path::new(folder);
    let places = [folder.join(service), folder.to_owned()];
    let files = places.iter().map(|place| place.join(DOCKERFILE));
    let mut found = files.filter_map(|file| project_file(projects, file.to_str()?));
    match (found.next(), found.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// The file at `path`, a path of a label, when a project of `projects` holds it.
fn project_file(projects: &RegistryStore, path: &str) -> Option<ProjectFile> {
    if path.len() > MAX_PATH_BYTES || path.chars().any(char::is_control) {
        return None;
    }
    let path = Path::new(path);
    // Before anything asks the file system: a path of a share signs in to its computer.
    if !is_on_this_computer(path) {
        return None;
    }
    // Both sides are canonical, so a link is its target and the case is that of the disk.
    let file = path.canonicalize().ok()?;
    let (repo, root) = projects.holder_of(&file)?;
    let inside = file.strip_prefix(&root).ok()?;
    let inside = inside.to_str()?;
    let confined = confine(&root, inside).ok()?;
    confined.is_file().then(|| ProjectFile {
        repo: repo.to_owned(),
        path: inside.replace(std::path::MAIN_SEPARATOR, "/"),
    })
}

fn is_on_this_computer(path: &Path) -> bool {
    let is_local = match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        Some(Component::RootDir) => true,
        Some(Component::CurDir | Component::ParentDir | Component::Normal(_)) | None => false,
    };
    is_local && path.is_absolute()
}

#[cfg(test)]
mod tests;
