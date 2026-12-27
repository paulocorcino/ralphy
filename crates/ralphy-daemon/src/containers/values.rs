//! The values of one container, for the audited verb of the operator (ADR-0105 D17).

use ralphy_containers::ContainerValues;

use super::operate::{NotDone, Why};
use super::{Containers, EngineKey, ObjectId};

impl Containers {
    /// The values that the detail of the container `id` of `engine` has a mark for. No
    /// line of a log and no error holds one.
    pub(crate) async fn reveal(
        &self,
        engine: &EngineKey,
        id: &ObjectId,
    ) -> Result<ContainerValues, NotDone> {
        if !self.enabled() {
            return Err(Why::Off.into());
        }
        let (_, client) = self.reached(engine).await?;
        Ok(client.reveal(id.as_str()).await?)
    }
}
