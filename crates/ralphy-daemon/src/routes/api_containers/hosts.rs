//! The rows of the joined list, one for each daemon, and the rule that lists an
//! engine once (ADR-0105 D9).

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::peer::client::PeerStatus;

/// What a row says of its daemon. A closed set, as `DaemonContainers` of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum HostState {
    On,
    /// The operator of that host turned the view off.
    Off,
    NoAnswer,
    /// The peer is older than this daemon.
    NeedsUpdate,
    /// The peer is newer than this daemon, which needs the update.
    Newer,
    TokenRefused,
}

impl HostState {
    /// The state of a peer that a probe found not reachable; `None` for one to ask.
    pub(super) fn of_peer(status: &PeerStatus) -> Option<Self> {
        match status {
            PeerStatus::Reachable => None,
            PeerStatus::Unauthorized { .. } => Some(Self::TokenRefused),
            PeerStatus::VersionMismatch { theirs, ours } if theirs > ours => Some(Self::Newer),
            PeerStatus::VersionMismatch { .. } => Some(Self::NeedsUpdate),
            PeerStatus::Asleep { .. }
            | PeerStatus::Unreachable { .. }
            | PeerStatus::Refused { .. }
            | PeerStatus::TunnelClosed { .. }
            | PeerStatus::TunnelSilent { .. }
            | PeerStatus::TunnelLost { .. } => Some(Self::NoAnswer),
        }
    }

    /// Whether the daemon said what its engines are.
    pub(super) fn gave_list(self) -> bool {
        match self {
            Self::On | Self::Off => true,
            Self::NoAnswer | Self::NeedsUpdate | Self::Newer | Self::TokenRefused => false,
        }
    }
}

/// The containers of one daemon.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Host {
    /// The daemon's id; `None` for one with no identity.
    pub(super) daemon: Option<String>,
    pub(super) state: HostState,
    pub(super) engines: Vec<HostEngine>,
    /// The engines of another row that this daemon reaches too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) also_here: Vec<String>,
}

/// An engine as its daemon wrote it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct HostEngine {
    id: Option<String>,
    runs_here: bool,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl Host {
    /// A daemon whose engines are not known.
    pub(super) fn without_engines(daemon: Option<String>, state: HostState) -> Self {
        Self {
            daemon,
            state,
            engines: Vec::new(),
            also_here: Vec::new(),
        }
    }
}

/// Lists an engine that two daemons reach under the one whose machine runs it. The
/// ID alone does not say that two engines are one: two Podman engines can have the
/// same. So an engine that no answer owns stays where it is.
pub(super) fn under_owners(hosts: &mut [Host]) {
    let engines = hosts.iter().flat_map(|host| &host.engines);
    let owned: HashSet<String> = engines
        .filter(|engine| engine.runs_here)
        .filter_map(|engine| engine.id.clone())
        .collect();
    for host in hosts {
        let engines = std::mem::take(&mut host.engines);
        for engine in engines {
            match engine.id {
                Some(id) if !engine.runs_here && owned.contains(&id) => host.also_here.push(id),
                _ => host.engines.push(engine),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(daemon: &str, engines: &[(&str, bool)]) -> Host {
        let engine = |(id, runs_here): &(&str, bool)| HostEngine {
            id: (!id.is_empty()).then(|| (*id).to_owned()),
            runs_here: *runs_here,
            rest: Map::new(),
        };
        Host {
            engines: engines.iter().map(engine).collect(),
            ..Host::without_engines(Some(daemon.to_owned()), HostState::On)
        }
    }

    #[test]
    fn an_engine_two_daemons_reach_is_listed_under_its_owner() {
        // (engines of each host, engines it keeps, engines it only reaches)
        type Case = (
            &'static [(&'static str, bool)],
            &'static [&'static str],
            &'static [&'static str],
        );
        let windows: Case = (&[("desktop", true)], &["desktop"], &[]);
        let wsl: Case = (
            &[("desktop", false), ("podman", true)],
            &["podman"],
            &["desktop"],
        );
        let cases: [&[Case]; 5] = [
            &[windows, wsl],
            &[wsl, windows],
            // The Windows host gave no answer.
            &[(&[], &[], &[]), (wsl.0, &["desktop", "podman"], &[])],
            // Two distros with the same name have the same Podman ID.
            &[
                (&[("podman", true)], &["podman"], &[]),
                (&[("podman", true)], &["podman"], &[]),
            ],
            // An engine that said no ID.
            &[(&[("", true)], &[""], &[]), (&[("", false)], &[""], &[])],
        ];
        for case in cases {
            let mut hosts: Vec<Host> = case.iter().map(|(all, ..)| host("h", all)).collect();
            under_owners(&mut hosts);
            for (host, (_, kept, reached)) in hosts.iter().zip(case) {
                let ids = host.engines.iter().map(|one| one.id.as_deref());
                let ids: Vec<&str> = ids.map(Option::unwrap_or_default).collect();
                assert_eq!(ids, *kept, "{case:?}");
                assert_eq!(host.also_here, *reached, "{case:?}");
            }
        }
    }
}
