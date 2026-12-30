//! The Ralphy version of each peer, and how it stands against the version this
//! computer would send to it (ADR-0067, amendment of 2026-12-29, V1 and V2).

use std::path::Path;

use ralphy_release::{fetch, newest_tag, order, target_for, version_to_send, Build, Order};

use super::{PeerRepoCache, PeerView};
use crate::peer::join::PeerJoin;
use crate::{fleet, release};

/// The path of a peer's own product facts. A daemon of an older peer protocol
/// answers it too.
const PEER_ABOUT: &str = "/api/about";

/// What a peer said of its own binary.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct PeerBuild {
    version: String,
    /// Absent from an older Ralphy.
    #[serde(default)]
    target: Option<String>,
    /// Absent from an older Ralphy.
    #[serde(default)]
    keeps_always_on: bool,
}

/// Ask every peer for its version and remember each answer. A peer that does
/// not answer keeps the last one.
pub(super) async fn remember(join: &PeerJoin, cache: &PeerRepoCache) {
    let answers = join.ask(PEER_ABOUT).await;
    let mut cache = match cache.lock() {
        Ok(cache) => cache,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (peer, answer) in &answers {
        let Some(body) = answer.ok_body() else {
            continue;
        };
        match serde_json::from_slice::<PeerBuild>(body) {
            Ok(build) => cache.entry(peer.daemon_id.clone()).or_default().build = Some(build),
            Err(e) => {
                tracing::warn!(peer = %peer.name, error = %e, "could not read a peer's version");
            }
        }
    }
}

/// What this computer sends to its peers.
pub(super) struct Sender {
    build: Build,
    target: Option<&'static str>,
    /// The newest release; read only for a development build, the one that sends it.
    latest: Option<String>,
}

impl Sender {
    /// This binary, with the releases kept in `store`.
    pub(super) fn here(store: Option<&Path>) -> Sender {
        let build = Build::parse(env!("RALPHY_VERSION"));
        let latest = store
            .filter(|_| build.ahead || build.tag.is_none())
            .and_then(|dir| {
                let releases = fetch::load(&release::cache_path_in(dir));
                newest_tag(&releases).map(str::to_owned)
            });
        let target = target_for(std::env::consts::OS, std::env::consts::ARCH);
        Sender {
            build,
            target,
            latest,
        }
    }

    /// How `peer` on `os` stands against what this computer would send; `None`
    /// when it has nothing to send. An older Ralphy does not name its target:
    /// one on the same OS then counts as having this one, and the update itself
    /// asks the host.
    fn stands(&self, peer: &PeerBuild, os: &str) -> Option<Order> {
        let own_target = match peer.target.as_deref() {
            Some(target) => self.target == Some(target),
            None => os == fleet::THIS_OS,
        };
        let sent = version_to_send(&self.build, own_target, self.latest.as_deref())?;
        Some(order(
            &Build::parse(&peer.version),
            &Build::parse(sent.version()),
        ))
    }

    /// Put the version of each peer in its row.
    pub(super) fn name_versions(&self, rows: &mut [PeerView], cache: &PeerRepoCache) {
        let cache = match cache.lock() {
            Ok(cache) => cache,
            Err(poisoned) => poisoned.into_inner(),
        };
        for row in rows {
            let known = cache.get(&row.daemon_id).and_then(|m| m.build.as_ref());
            let Some(build) = known else {
                continue;
            };
            row.version = Some(build.version.clone());
            row.keeps_always_on = build.keeps_always_on;
            row.update = self.stands(build, &row.os).map(word);
        }
    }
}

/// The word of the page for the version of a host.
fn word(order: Order) -> &'static str {
    match order {
        Order::Older => "older",
        Order::Same => "same",
        Order::Newer => "newer",
        Order::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_development_build_measures_another_system_against_the_release() {
        let sender = Sender {
            build: Build::parse("v0.1.0-rc.51-473-g2aebe49a9"),
            target: Some("windows-x64"),
            latest: Some("v0.1.0-rc.51".to_owned()),
        };
        let stands = |version: &str, target: Option<&str>, os| {
            let build = PeerBuild {
                keeps_always_on: false,
                version: version.to_owned(),
                target: target.map(str::to_owned),
            };
            sender.stands(&build, os)
        };
        let rc51 = "v0.1.0-rc.51";
        let mac = Some("macos-arm64");
        assert_eq!(
            stands("v0.1.0-rc.50-909-gdf987df", None, "macos"),
            Some(Order::Older)
        );
        assert_eq!(stands(rc51, mac, "macos"), Some(Order::Same));
        assert_eq!(
            stands(rc51, Some("windows-x64"), "windows"),
            Some(Order::Older)
        );
        assert_eq!(stands(rc51, None, fleet::THIS_OS), Some(Order::Older));
    }
}
