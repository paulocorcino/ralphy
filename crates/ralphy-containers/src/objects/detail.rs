//! The detail of one image, volume or network.

use bollard::query_parameters::InspectNetworkOptions;

use crate::shown::Used;
use crate::shown::{built_images, image_detail, network_detail, plain_id, volume_detail};
use crate::{Engine, EngineCause, EngineError, EngineKind, LabelPaths, ObjectDetail, ObjectKind};

impl Engine {
    /// The object `id` of the kind `what` now, and the paths that the labels name for
    /// it. The ID of a volume is its name. All of it takes no longer than one call may.
    pub async fn object_detail(
        &self,
        kind: EngineKind,
        what: ObjectKind,
        id: &str,
    ) -> Result<(ObjectDetail, LabelPaths), EngineError> {
        let read = Box::pin(async {
            match what {
                ObjectKind::Images => self.one_image(id).await,
                ObjectKind::Volumes => self.one_volume(kind, id).await,
                ObjectKind::Networks => self.one_network(kind, id).await,
            }
        });
        let read = tokio::time::timeout(self.limits().call, read);
        read.await.map_err(|_elapsed| EngineCause::TimedOut)?
    }

    async fn one_image(&self, id: &str) -> Result<(ObjectDetail, LabelPaths), EngineError> {
        let (containers, every) = tokio::try_join!(self.every_container(), self.listed_images())?;
        let gone = EngineCause::Refused { status: 404 };
        let listed = every.iter().find(|image| plain_id(&image.id) == id);
        let listed = listed.ok_or_else(|| gone.clone())?;
        let (image, built) = tokio::join!(self.image(id), self.built_on(&every));
        let image = image?.ok_or(gone)?;
        let images = built.map(|built| {
            let on_it = built.get(&listed.id).map(Vec::as_slice);
            built_images(on_it.unwrap_or_default(), &every)
        });
        let users = Used::images(&containers).of(&[id]);
        let most = self.limits().detail;
        let (detail, paths) = image_detail(listed, &image, (users, &containers), images, most);
        Ok((ObjectDetail::Image(Box::new(detail)), paths))
    }

    async fn one_volume(
        &self,
        kind: EngineKind,
        name: &str,
    ) -> Result<(ObjectDetail, LabelPaths), EngineError> {
        let volume = self.call(self.docker().inspect_volume(name));
        let (containers, volume) = tokio::try_join!(self.containers_with_mounts(), volume)?;
        let users = Used::volumes(&containers).of(&[&volume.name]);
        let most = self.limits().detail;
        let (detail, paths) = volume_detail(kind, &volume, (users, &containers), most);
        Ok((ObjectDetail::Volume(Box::new(detail)), paths))
    }

    async fn one_network(
        &self,
        kind: EngineKind,
        id: &str,
    ) -> Result<(ObjectDetail, LabelPaths), EngineError> {
        let docker = self.docker();
        let network = self.call(docker.inspect_network(id, None::<InspectNetworkOptions>));
        let (containers, network) = tokio::try_join!(self.every_container(), network)?;
        let name = network.name.clone().unwrap_or_default();
        let own = network.id.clone().unwrap_or_default();
        let users = Used::networks(&containers).of(&[&own, &name]);
        let asked = users.iter().map(|user| user.id.clone());
        let aliases = self.aliases(asked.collect()).await;
        let most = self.limits().detail;
        let members = (users, containers.as_slice());
        let (detail, paths) = network_detail(kind, network, members, &aliases, most);
        Ok((ObjectDetail::Network(Box::new(detail)), paths))
    }
}
