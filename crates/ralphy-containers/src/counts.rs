//! How many images, volumes and networks an engine has. It is a read of its own: the
//! image list alone takes 95 ms on Docker (measured), which the containers must not wait.

use std::future::Future;

use bollard::query_parameters::{ListNetworksOptions, ListVolumesOptions};
use serde::Serialize;

use crate::{Engine, ObjectKind};

/// A count that the engine did not give in time is `None`, never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ListCounts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volumes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub networks: Option<usize>,
}

impl Engine {
    /// The three counts, whose lists are read at the same time. Each has
    /// [`crate::Limits::extra`], so a slow one does not hold the others longer.
    pub(crate) async fn counts(&self) -> ListCounts {
        let (images, volumes, networks) = tokio::join!(
            Box::pin(self.count(ObjectKind::Images)),
            Box::pin(self.count(ObjectKind::Volumes)),
            Box::pin(self.count(ObjectKind::Networks)),
        );
        ListCounts {
            images,
            volumes,
            networks,
        }
    }

    async fn count(&self, what: ObjectKind) -> Option<usize> {
        let docker = self.docker();
        match what {
            ObjectKind::Images => counted(Box::pin(self.extra(self.listed_images()))).await,
            ObjectKind::Volumes => {
                let list = self.call(docker.list_volumes(None::<ListVolumesOptions>));
                let list = self.extra(list).await?;
                Some(list.volumes.map_or(0, |volumes| volumes.len()))
            }
            ObjectKind::Networks => {
                let list = self.call(docker.list_networks(None::<ListNetworksOptions>));
                counted(Box::pin(self.extra(list))).await
            }
        }
    }
}

async fn counted<T>(list: impl Future<Output = Option<Vec<T>>>) -> Option<usize> {
    Some(list.await?.len())
}
