//! The pull of an image in a console (ADR-0105 D15): spawned here, or relayed to the
//! peer of its engine.

use std::sync::Arc;

use ralphy_containers::ImageReference;

use super::console_launch::{failed, no_client};
use super::upgrade::{Open, Opened};
use super::EnginePull;
use crate::containers::EngineKey;
use crate::DaemonFailure;

impl Open {
    /// Open the console that pulls the image that `asked` names. The program of the engine
    /// uses its own logins, and Ralphy reads none. A name that does not fit is in no log
    /// and no audit line: it can hold a password.
    pub(super) async fn image_pull(mut self, asked: EnginePull) -> Opened {
        // Only an operator session may change an engine (ADR-0105 D12).
        if !self.who.is_operator() {
            return failed(DaemonFailure::ContainersOperatorOnly);
        }
        let Some(engine) = EngineKey::parse(&asked.engine) else {
            return failed(DaemonFailure::ContainersBadTarget);
        };
        let Some(image) = ImageReference::parse(&asked.reference) else {
            return failed(DaemonFailure::ContainersBadImage);
        };
        self.query.engine_pull = Some(asked);
        let other = self.query.daemon.take();
        if let Some(daemon) = other.filter(|daemon| *daemon != self.daemon_id) {
            let target = (engine.as_str(), image.as_str());
            return self.engine_on_peer(&daemon, target).await;
        }
        let command = match self.containers.pull(&engine, &image).await {
            Ok(command) => command,
            Err(refused) => return no_client(refused),
        };
        let Some(place) = self.sessions.pull_place() else {
            return failed(DaemonFailure::ContainersTooManyPulls);
        };
        let sessions = Arc::clone(&self.sessions);
        let spawn = move |spec| sessions.spawn_pull(place, spec);
        self.client(command, image.as_str().to_owned(), spawn).await
    }
}
