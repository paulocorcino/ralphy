//! A volume of Podman goes only by its exact name (ADR-0105 D16). When no volume has the
//! name of a removal, Podman takes the only one whose name starts with it: its documentation
//! says so, and a volume has no ID
//! (<https://github.com/podman-container-tools/podman/issues/23943>).

use bollard::models::Volume;

use super::progress::Outcome;
use super::run::Run;
use super::volumes::is_changed;
use super::{ConfirmedItem, KeptWhy};

impl Run<'_> {
    /// Nothing comes between the list and the call: what another program does in that short
    /// time cannot be prevented, only told.
    pub(super) async fn podman_volume(&self, item: &ConfirmedItem) -> Outcome {
        let volumes = match self.engine.every_volume().await {
            Ok(volumes) => volumes,
            Err(error) => return self.not_read(item, &error),
        };
        let Some(own) = volumes.iter().find(|volume| volume.name == item.id) else {
            return Outcome::Removed;
        };
        if is_changed(own, item) {
            return Outcome::Kept(KeptWhy::Changed.into());
        }
        let alike = found_by(&volumes, &item.id);
        self.progress.begin(item);
        self.progress.alike_unchecked(item, !alike.is_empty());
        let done = self.by_api(item).await;
        let outcome = self.after_delete(done, item).await;
        // The time can end during the look, and what became of `item` is known by now.
        self.progress.end(item, outcome.clone());
        self.look_for(item, alike).await;
        outcome
    }

    /// Tells which of the volumes `alike` are gone after the call for `item`.
    async fn look_for(&self, item: &ConfirmedItem, mut alike: Vec<String>) {
        if alike.is_empty() {
            return;
        }
        match self.engine.every_volume().await {
            Ok(volumes) => {
                alike.retain(|name| volumes.iter().all(|volume| volume.name != *name));
                self.progress.gone_too(item, alike);
                self.progress.alike_unchecked(item, false);
            }
            Err(error) => log::warn!(
                "the volumes with a name like {} could not be looked for: {error}",
                item.id
            ),
        }
    }
}

/// The volumes that Podman can take for `name` once that one is gone. Podman 3.4.4 compares
/// the start of each name (measured). Later ones ask SQL for `LIKE '<name>%'`, where `_` is
/// any character and the case of a letter does not count.
fn found_by(volumes: &[Volume], name: &str) -> Vec<String> {
    let others = volumes.iter().map(|volume| &volume.name);
    let alike = others.filter(|other| *other != name && is_like(name, other));
    alike.cloned().collect()
}

/// Whether `other` starts with `name` in the eyes of any Podman.
fn is_like(name: &str, other: &str) -> bool {
    let mut rest = other.chars();
    name.chars().all(|wanted| {
        let next = rest.next();
        next.is_some_and(|next| wanted == '_' || next.eq_ignore_ascii_case(&wanted))
    })
}
