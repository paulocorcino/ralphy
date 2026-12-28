//! How many containers, images, volumes and networks an engine has, read with the
//! list of its containers.

use std::future::Future;

use bollard::query_parameters::{ListNetworksOptions, ListVolumesOptions};
use serde::Serialize;
use tokio::sync::watch;

use crate::{ContainerList, Engine, EngineError, EngineKind, ObjectKind};

/// A count that the engine did not give in time is `None`, never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ListCounts {
    pub containers: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volumes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub networks: Option<usize>,
}

impl Engine {
    /// [`Engine::containers`] with the counts. A count is read at the same time as
    /// the list, and is waited for no longer than [`crate::Limits::counts_after`]
    /// after it: the counts must not hold back the containers.
    pub(crate) async fn counted_containers(
        &self,
        kind: EngineKind,
    ) -> Result<(ContainerList, ListCounts), EngineError> {
        let listed = watch::Sender::new(false);
        let list = async {
            let list = self.containers(kind).await;
            listed.send_replace(true);
            list
        };
        let count = |what| self.count_until(what, listed.subscribe());
        let (list, images, volumes, networks) = tokio::join!(
            list,
            count(ObjectKind::Images),
            count(ObjectKind::Volumes),
            count(ObjectKind::Networks),
        );
        let list = list?;
        let counts = ListCounts {
            containers: list.containers.len() + list.more,
            images,
            volumes,
            networks,
        };
        Ok((list, counts))
    }

    async fn count_until(
        &self,
        what: ObjectKind,
        mut listed: watch::Receiver<bool>,
    ) -> Option<usize> {
        let enough = async {
            if listed.wait_for(|listed| *listed).await.is_ok() {
                tokio::time::sleep(self.limits().counts_after).await;
            }
        };
        tokio::select! {
            biased;
            count = self.count(what) => count,
            () = enough => None,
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
