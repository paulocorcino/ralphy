//! The volumes of a removal: who made each one, which ones a stop takes along, and which
//! ones an engine could mix up.

use bollard::models::{ContainerSummary, HostConfig, Volume};

use super::blocked::{blocked, has_to_stop, staying, Blocked, Going};
use super::seen::{volumes_of, Seen};
use super::{ConfirmedItem, KeptWhy};
use crate::shown::{is_removed_when_it_stops, Used};
use crate::EngineKind;

/// On Docker and WSL containers: also on a volume that `volume create` made with no name
/// (28.1.1 and `wslc` 3.0.5, measured).
const ANONYMOUS: &str = "com.docker.volume.anonymous";

/// Who made a volume that a container mounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Made {
    ByEngine,
    ByOperator,
    Unknown,
}

impl Seen {
    pub(super) fn volume_blocked(&self, volume: &Volume, going: &Going<'_>) -> Option<Blocked> {
        if !is_volume_name(&volume.name) {
            return Some(KeptWhy::OddName.into());
        }
        let users = Used::volumes(&self.containers).of(&[&volume.name]);
        blocked(KeptWhy::UsedBy, staying(users, going))
            .or_else(|| blocked(KeptWhy::NamedAlike, self.found_by(&volume.name)))
    }

    /// The other volumes that Podman can take for `name` once that one is gone: it looks
    /// for the only name that starts with it. Podman 3.4.4 deleted one that way (measured).
    /// Later ones ask SQL for `LIKE '<name>%'`, where `_` is any character and the case of a
    /// letter does not count.
    fn found_by(&self, name: &str) -> Vec<String> {
        if self.kind != EngineKind::Podman {
            return Vec::new();
        }
        let others = self.volumes.iter().map(|volume| &volume.name);
        let alike = others.filter(|other| *other != name && is_like(name, other));
        alike.cloned().collect()
    }

    /// Who made `volume`, which the container `id` mounts. A volume that the operator gave
    /// is in the container's own settings, also one whose name is 64 hex digits.
    pub(super) fn made(&self, id: &str, volume: &str) -> Made {
        let Some(host) = self.host_config(id) else {
            return Made::Unknown;
        };
        let has_others = host.volumes_from.iter().flatten().next().is_some();
        if self.kind == EngineKind::Podman {
            return self.made_on_podman(id, volume, has_others);
        }
        if is_given(host, volume) {
            return Made::ByOperator;
        }
        // The settings of this container do not say what another one was given.
        if !has_others && self.is_anonymous(volume) {
            Made::ByEngine
        } else {
            Made::Unknown
        }
    }

    /// The settings on Podman name every volume, also those that it made. It makes them
    /// after their container, so an older one was given to it (3.4.4, measured).
    fn made_on_podman(&self, id: &str, name: &str, has_others: bool) -> Made {
        let Some(volume) = self.podman_volumes.get(name) else {
            return Made::Unknown;
        };
        if !volume.anonymous {
            return Made::ByOperator;
        }
        let time = |text: &str| text.parse::<jiff::Timestamp>().ok();
        let container = self.facts.podman.get(id);
        let container = container.and_then(|own| time(&own.created));
        let is_older = || Some(time(&volume.created_at)? < container?);
        if !has_others && is_older() == Some(false) {
            Made::ByEngine
        } else {
            Made::Unknown
        }
    }

    fn is_anonymous(&self, name: &str) -> bool {
        let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let is_hex = name.len() == 64 && name.bytes().all(hex);
        let volume = self.volume(name);
        is_hex || volume.is_some_and(|volume| volume.labels.contains_key(ANONYMOUS))
    }

    /// What the engine says of `--rm`; `None` when nothing says it.
    pub(super) fn said_of_stop(&self, one: &ContainerSummary) -> Option<bool> {
        let inspected = self.facts.inspected.get(one.id.as_deref()?)?;
        is_removed_when_it_stops(self.kind, inspected)
    }

    /// Whether a stop of the container `one` can remove it, if it runs or not.
    pub(super) fn may_go_at_stop(&self, one: &ContainerSummary) -> bool {
        self.said_of_stop(one) != Some(false)
    }

    /// Whether a stop of the container `one` also removes it, or nothing says that it
    /// does not.
    pub(super) fn goes_at_stop(&self, one: &ContainerSummary) -> bool {
        self.may_go_at_stop(one) && has_to_stop(one)
    }

    /// Whether the stop of the container `id`, which it does not survive, removes `volume`
    /// too when nobody else mounts it; `None` when nothing says it.
    fn goes_with(&self, id: &str, volume: &str) -> Option<bool> {
        if self.kind == EngineKind::Podman {
            let volume = self.podman_volumes.get(volume);
            return volume.map(|volume| volume.anonymous);
        }
        match self.made(id, volume) {
            Made::ByEngine => Some(true),
            Made::ByOperator => Some(false),
            Made::Unknown => None,
        }
    }

    /// The volumes that the engine removes with `one` when it stops, without those that a
    /// container that stays mounts. An error when nothing says if one goes.
    pub(super) fn volumes_that_go<'a>(
        &self,
        one: &'a ContainerSummary,
        going: &Going<'_>,
    ) -> Result<Vec<&'a str>, KeptWhy> {
        let id = one.id.as_deref().unwrap_or_default();
        let used = Used::volumes(&self.containers);
        let mut go = Vec::new();
        for name in volumes_of(one) {
            let stays = !staying(used.of(&[name]), going).is_empty();
            match self.goes_with(id, name) {
                _ if stays => {}
                Some(false) => {}
                Some(true) => go.push(name),
                None => return Err(KeptWhy::VolumesUnknown),
            }
        }
        Ok(go)
    }

    /// Whether the volume that `item` names is not the one that the operator saw: a name
    /// can come back with other data.
    pub(super) fn is_another(&self, item: &ConfirmedItem) -> bool {
        let volume = self.volume(&item.id);
        volume.is_some_and(|volume| volume.created_at != item.created)
    }
}

/// Whether `other` starts with `name` in the eyes of any Podman.
fn is_like(name: &str, other: &str) -> bool {
    let mut rest = other.chars();
    name.chars().all(|wanted| {
        let next = rest.next();
        next.is_some_and(|next| wanted == '_' || next.eq_ignore_ascii_case(&wanted))
    })
}

/// Whether the settings of a container name `volume`: `name:/path` in the binds, or as the
/// source of a mount, as WSL containers write it.
fn is_given(host: &HostConfig, volume: &str) -> bool {
    let binds = host.binds.iter().flatten();
    let mut bound = binds.filter_map(|bind| bind.split_once(':'));
    let mut mounts = host.mounts.iter().flatten();
    bound.any(|(source, _)| source == volume)
        || mounts.any(|mount| mount.source.as_deref() == Some(volume))
}

/// A volume name that a path and an argument may hold: a letter or a digit first.
pub(super) fn is_volume_name(name: &str) -> bool {
    let known = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-');
    let starts = name.bytes().next();
    name.len() <= 255
        && starts.is_some_and(|byte| byte.is_ascii_alphanumeric())
        && name.bytes().all(known)
}
