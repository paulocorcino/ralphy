//! The images, the volumes and the networks of the engines (ADR-0105 D9, D21). A
//! page reads them as it reads the containers; only a verb measures the sizes.

use std::path::Path;

use futures_util::future::join_all;
use ralphy_containers::{ObjectDetail, ObjectKind, VolumeSize};

use super::one::OneRead;
use super::operate::{NotDone, Why};
use super::origin::{files_of, ProjectFile};
use super::{Containers, EngineKey, ObjectId, Search, View};

/// What `GET /api/containers` gives in place of the containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ListKind {
    Images,
    Volumes,
    Networks,
    /// How many images, volumes and networks each engine has.
    Counts,
}

impl ListKind {
    /// The objects that it lists; `None` for the counts.
    pub(crate) fn objects(self) -> Option<ObjectKind> {
        match self {
            Self::Images => Some(ObjectKind::Images),
            Self::Volumes => Some(ObjectKind::Volumes),
            Self::Networks => Some(ObjectKind::Networks),
            Self::Counts => None,
        }
    }
}

impl From<ObjectKind> for ListKind {
    fn from(what: ObjectKind) -> Self {
        match what {
            ObjectKind::Images => Self::Images,
            ObjectKind::Volumes => Self::Volumes,
            ObjectKind::Networks => Self::Networks,
        }
    }
}

/// The detail of an object, with its files that a project of this host has.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Object {
    /// Written as the field of its kind.
    #[serde(flatten)]
    detail: ObjectDetail,
    #[serde(skip_serializing_if = "Option::is_none")]
    compose_file: Option<ProjectFile>,
    /// Of an image that compose built. There is no rebuilt one then.
    #[serde(skip_serializing_if = "Option::is_none")]
    dockerfile: Option<ProjectFile>,
}

impl Containers {
    /// Every engine of this machine with what `what` asks of it, or its reason.
    pub(crate) async fn read_listed(&self, which: Search, what: ListKind) -> anyhow::Result<View> {
        if !self.enabled() {
            return Ok(View::Off([]));
        }
        let rows = self.rows(which).await?.into_iter();
        let answers = join_all(rows.map(|row| row.read_listed(what))).await;
        Ok(self.view(answers))
    }

    /// The object `id` of the kind `what` of `engine` now, with the projects of
    /// `registry`.
    pub(crate) async fn object_detail(
        &self,
        engine: &EngineKey,
        (what, id): (ObjectKind, &ObjectId),
        registry: &Path,
    ) -> anyhow::Result<OneRead<Object>> {
        let read = self.read_one(engine, async |kind, client| {
            let (mut detail, paths) = client.object_detail(kind, what, id.as_str()).await?;
            let files = files_of(registry.to_owned(), paths).await;
            if let ObjectDetail::Image(image) = &mut detail {
                image.rebuilt = image.rebuilt.take().filter(|_| files.dockerfile.is_none());
            }
            Ok(Object {
                detail,
                compose_file: files.compose,
                dockerfile: files.dockerfile,
            })
        });
        // The engine says of each object what it says of a container that it has not.
        Ok(match read.await? {
            OneRead::NoContainer => OneRead::NoObject,
            read @ (OneRead::Ready(_)
            | OneRead::NoObject
            | OneRead::NoEngine
            | OneRead::NotRead { .. }
            | OneRead::Off) => read,
        })
    }

    /// The size of each volume of `engine` that it can measure.
    pub(crate) async fn volume_sizes(
        &self,
        engine: &EngineKey,
    ) -> Result<Vec<VolumeSize>, NotDone> {
        if !self.enabled() {
            return Err(Why::Off.into());
        }
        let (_, client) = self.reached(engine).await?;
        Ok(client.volume_sizes().await?)
    }
}
