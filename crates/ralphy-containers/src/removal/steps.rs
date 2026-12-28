//! The calls that remove a network, a volume or an image, and what is known after a
//! call that failed.

use bollard::auth::DockerCredentials;
use bollard::query_parameters::RemoveVolumeOptions;
use bollard::query_parameters::{
    InspectImageOptions, InspectNetworkOptions, RemoveImageOptionsBuilder,
};
use tokio::time::Instant;

use super::progress::{Kept, Outcome};
use super::run::Run;
use super::{ConfirmedItem, ItemKind, KeptWhy};
use crate::client::within;
use crate::origin::if_there;
use crate::shown::plain_id;
use crate::{wsl, EngineCause, EngineError, EngineKind, ImageReference, TunnelEnd};

const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_millis(250);

impl Run<'_> {
    pub(super) async fn remove(&self, item: &ConfirmedItem) -> Outcome {
        match item.kind {
            ItemKind::Container => Outcome::Unknown,
            ItemKind::Network | ItemKind::Volume => {
                let is_wsl = self.kind == EngineKind::WslContainers;
                let done = if is_wsl {
                    self.by_program(item).await
                } else {
                    self.by_api(item).await
                };
                self.after_delete(done, item).await
            }
            ItemKind::Image => self.image(item).await,
        }
    }

    async fn by_api(&self, item: &ConfirmedItem) -> Result<(), EngineError> {
        let limit = self.engine.limits().operation;
        let docker = self.engine.docker_within(limit);
        if item.kind == ItemKind::Network {
            return within(limit, docker.remove_network(&item.id)).await;
        }
        let options = None::<RemoveVolumeOptions>;
        within(limit, docker.remove_volume(&item.id, options)).await
    }

    /// The service of Windows keeps the name of a network, and the file of a volume, that
    /// the API removes (measured, `wslc` 3.0.5). It knows no network that the API made: it
    /// then ends with no code, and the API removes that one.
    async fn by_program(&self, item: &ConfirmedItem) -> Result<(), EngineError> {
        let program = self.program.ok_or(EngineCause::NotInstalled)?;
        let limit = self.engine.limits().operation;
        let is_network = item.kind == ItemKind::Network;
        let object = if is_network { "network" } else { "volume" };
        let done = wsl::remove_object(program, object, &item.id, limit).await;
        match done {
            Err(error) if is_network && ended_with_no_code(&error) => {
                if self.is_there(item).await? {
                    self.by_api(item).await
                } else {
                    Ok(())
                }
            }
            done => done,
        }
    }

    /// Each tag but the last by its name, then the image by its ID: an engine refuses an
    /// ID with several tags, and the last call removes nothing that got a new tag.
    async fn image(&self, item: &ConfirmedItem) -> Outcome {
        let mut gone = Vec::new();
        for tag in item.tags.iter().skip(1) {
            if (self.is_ending)() {
                return tags_gone(Outcome::Kept(KeptWhy::Stopping.into()), gone);
            }
            if let Err(outcome) = self.untag(item, tag).await {
                return tags_gone(outcome, gone);
            }
            gone.push(tag.clone());
        }
        let done = self.delete_image(&item.id).await;
        tags_gone(self.after_delete(done, item).await, gone)
    }

    /// The engine does not say that a tag moved to another image: this look right before
    /// the call is the only guard.
    async fn untag(&self, item: &ConfirmedItem, tag: &str) -> Result<(), Outcome> {
        if ImageReference::parse(tag).is_none() {
            return Err(Outcome::Kept(KeptWhy::OddName.into()));
        }
        let docker = self.engine.docker();
        let found = if_there(
            self.engine
                .call(docker.inspect_image(tag, None::<InspectImageOptions>))
                .await,
        );
        let id = found.map(|image| image.and_then(|image| image.id));
        match id {
            Ok(Some(id)) if plain_id(&id) == item.id => {}
            Ok(_) => return Err(Outcome::Kept(KeptWhy::Changed.into())),
            Err(_) => return Err(Outcome::Kept(KeptWhy::NotRead.into())),
        }
        match self.delete_image(tag).await {
            Ok(()) => Ok(()),
            Err(error) => Err(self.after(&error, item).await),
        }
    }

    async fn delete_image(&self, name: &str) -> Result<(), EngineError> {
        let limit = self.engine.limits().operation;
        let docker = self.engine.docker_within(limit);
        // Without `noprune` the untagged parents go too, and no plan of Docker shows them.
        let options = RemoveImageOptionsBuilder::new().noprune(true).build();
        let nobody = None::<DockerCredentials>;
        let done = docker.remove_image(name, Some(options), nobody);
        within(limit, done).await.map(drop)
    }

    /// What is known after a call that failed: the engine is asked again.
    pub(super) async fn after(&self, error: &EngineError, item: &ConfirmedItem) -> Outcome {
        if !is_final(error) {
            return self.gone_in_time(item).await;
        }
        match self.is_there(item).await {
            Ok(false) => Outcome::Removed,
            Ok(true) => Outcome::Kept(Kept {
                text: error.text().cloned(),
                ..why(error).into()
            }),
            Err(_) => Outcome::Unknown,
        }
    }

    /// Looks for a while if the engine still does what it was asked.
    pub(super) async fn gone_in_time(&self, item: &ConfirmedItem) -> Outcome {
        let until = Instant::now() + self.engine.limits().after_stop;
        loop {
            match self.is_there(item).await {
                Ok(false) => return Outcome::Removed,
                Ok(true) | Err(_) if Instant::now() < until => {}
                Ok(true) | Err(_) => return Outcome::Unknown,
            }
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    }

    async fn is_there(&self, item: &ConfirmedItem) -> Result<bool, EngineError> {
        let (engine, id) = (self.engine, item.id.as_str());
        let docker = engine.docker();
        let found = match item.kind {
            ItemKind::Container => engine.inspect(id).await.map(drop),
            ItemKind::Network => {
                let options = None::<InspectNetworkOptions>;
                let read = engine.call(docker.inspect_network(id, options));
                read.await.map(drop)
            }
            ItemKind::Volume => engine.call(docker.inspect_volume(id)).await.map(drop),
            ItemKind::Image => engine
                .call(docker.inspect_image(id, None::<InspectImageOptions>))
                .await
                .map(drop),
        };
        Ok(if_there(found)?.is_some())
    }
}

fn tags_gone(mut outcome: Outcome, gone: Vec<String>) -> Outcome {
    if let Outcome::Kept(kept) = &mut outcome {
        kept.tags_gone = gone;
    }
    outcome
}

/// Whether `error` says that the engine did nothing and does nothing any more.
fn is_final(error: &EngineError) -> bool {
    match error.cause() {
        // Docker says it of a container that another call removes (28.1.1, measured).
        EngineCause::Refused { .. } => {
            let text = error.text();
            !text.is_some_and(|text| text.contains("is already in progress"))
        }
        EngineCause::ProgramFailed(_) | EngineCause::NotInstalled => true,
        EngineCause::NoAccess
        | EngineCause::Stopped
        | EngineCause::TimedOut
        | EngineCause::PortInUse
        | EngineCause::BadAnswer
        | EngineCause::NotReachable
        | EngineCause::TunnelFailed(_)
        | EngineCause::RemovedAtStop
        | EngineCause::RemovalUnknown
        | EngineCause::Ending => false,
    }
}

fn why(error: &EngineError) -> KeptWhy {
    if *error.cause() == EngineCause::NotInstalled {
        KeptWhy::NoProgram
    } else {
        KeptWhy::Refused
    }
}

fn ended_with_no_code(error: &EngineError) -> bool {
    let cause = error.cause();
    matches!(cause, EngineCause::ProgramFailed(TunnelEnd::Exit(_)))
}
