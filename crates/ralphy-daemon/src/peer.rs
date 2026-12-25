//! The local fleet's peer descriptor (docs/adr/0052 §3): what a daemon announces
//! about itself into a directory another daemon can read — its identity triple,
//! the loopback address it bound, a human environment label, its OWN access
//! token, and the peer protocol version it speaks.
//!
//! Mirrors `registry`: pure sync, path-explicit, no `ralphy-core`.
//!
//! A descriptor is a CLAIM, not a fact: nothing here proves the peer is up. That
//! is `peer::client`'s job, computed fresh on every request and never persisted.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub mod askpass;
pub mod client;
pub(crate) mod cloud_sender;
mod environment;
pub(crate) mod join;
pub mod key;
pub mod nudge;
mod store;
pub(crate) mod subscription;
pub(crate) mod telegram_claim;
mod token;
pub mod tunnel;

pub use environment::{
    detect_environment, environment_label, linux_release, macos_release, system_release,
};
pub(crate) use store::read_peer_store;
pub use store::{fold, known_in, read_store, remove_descriptor, write_descriptor, PeerReject};
pub(crate) use token::places_in as token_places_in;

#[cfg(test)]
mod tests;

/// The peer handshake protocol version this daemon speaks. Two daemons upgrade
/// independently (ADR-0052 §3), so this — not the descriptor's field set — is
/// the compatibility gate. A change to the shape of a reply that a peer can
/// answer raises it, unless each change is a new field the page reads as
/// optional (ADR-0052, amendment of 2026-10-10). The pin in
/// `crates/xtask/tests/ratchets/` fails until the change makes one of the two.
/// Version 5 moves a relayed console and a relayed spawn verb onto a channel
/// of the peer's page socket `/ws`: a peer of version 4 takes that socket but
/// ignores `channel.open`, so without the raise the relay would wait forever
/// instead of naming the older peer. Version 6 renames `slug` to `id` in the
/// rows of `/api/repos` and drops `former_slugs` (ADR-0099 D5, D6): a peer
/// of version 5 can still change a repo key, and is shown degraded instead.
/// Version 7 adds `read_at` and `current` to the rows of `/api/repos`.
pub const PEER_PROTOCOL_VERSION: u32 = 7;

/// How to wake a peer that is not answering. Only ever populated by a daemon
/// running inside WSL, which is the one environment whose host can start it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NudgeSpec {
    pub distro: String,
    pub unit: String,
}

/// How to reach a peer on another machine: an `ssh` local forward that the
/// local daemon holds open (ADR-0067 §2). Written by hand or by the add flow,
/// never announced by the peer itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunnelSpec {
    /// An `~/.ssh/config` alias or `user@host`.
    pub destination: String,
    /// The peer's TCP port. 0 when `peer_socket` names the destination.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub peer_port: u16,
    /// The absolute path of the peer account's socket on the host. Set instead
    /// of `peer_port` when the host reports a socket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_socket: Option<String>,
    /// Always equal to the descriptor's `port`: the local end is what we dial.
    pub local_port: u16,
    /// The key file that the operator chose for this host. A tunnel that uses
    /// the peer key has none on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_file: Option<String>,
    /// Whether `ssh` signs in with the peer key, whichever file it is now
    /// (ADR-0110 D3).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uses_peer_key: bool,
    /// The first label of the host's machine name, which the local network
    /// announces as `<label>.local`. Empty when the host has no name to dial;
    /// absent in a descriptor written before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_name: Option<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if calls it with a reference to the field"
)]
fn is_zero(n: &u16) -> bool {
    *n == 0
}

impl TunnelSpec {
    /// The tunnel as `ssh` runs it now: one that uses the peer key of `store`
    /// names the file of the generation in use.
    pub fn with_key_path(&self, store: &Path) -> Result<TunnelSpec> {
        let mut spec = self.clone();
        if spec.uses_peer_key {
            let path = key::current_key_path(store)?
                .context("this computer has no SSH key of Ralphy: add the host again")?;
            spec.identity_file = Some(path.display().to_string());
        }
        Ok(spec)
    }

    /// Replaces the path of a key file that is the peer key of `store` by the
    /// mark: an older version wrote the path.
    pub fn mark_peer_key(&mut self, store: &Path) {
        let path = self.identity_file.as_deref().map(Path::new);
        if path.is_some_and(|path| key::is_peer_key(store, path)) {
            self.identity_file = None;
            self.uses_peer_key = true;
        }
    }
}

/// One daemon's self-announcement, written as `<store>/peers/<daemon_id>.toml`.
///
/// NOT `deny_unknown_fields` on purpose: a newer peer announcing an extra field
/// must be usable by an older reader, so the `protocol_version` gate is the only
/// compatibility check (ADR-0052 §3).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerDescriptor {
    pub daemon_id: String,
    pub name: String,
    pub avatar: String,
    pub address: String,
    pub port: u16,
    pub environment: String,
    /// The peer's OS family (`std::env::consts::OS`: `windows`, `linux`,
    /// `macos`). It picks the workbench icon; the `environment` label is for
    /// people. Empty in a descriptor written before the field existed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub os: String,
    /// The access token of the peer. On disk, a descriptor with a tunnel has none: it is in a
    /// sealed file of its own.
    #[serde(default)]
    pub token: String,
    pub protocol_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nudge: Option<NudgeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel: Option<TunnelSpec>,
}

/// What a host daemon says about itself to a computer that pairs with it
/// (`ralphy daemon describe`). The producer and the consumer share this one
/// type, so the field set cannot drift between them.
///
/// NOT `deny_unknown_fields`, for the same reason as [`PeerDescriptor`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonDescription {
    pub daemon_id: Option<String>,
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub environment: String,
    pub os: String,
    pub port: u16,
    pub protocol_version: u32,
    pub require_token: bool,
    pub autostart: bool,
    pub running: bool,
    /// The absolute path of the daemon's socket, set only when a connection
    /// to it succeeded. Optional: an older daemon and Windows never set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// It has no token: a descriptor can go into a log line.
impl std::fmt::Debug for PeerDescriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerDescriptor")
            .field("daemon_id", &self.daemon_id)
            .field("name", &self.name)
            .field("avatar", &self.avatar)
            .field("address", &self.address)
            .field("port", &self.port)
            .field("environment", &self.environment)
            .field("os", &self.os)
            .field("protocol_version", &self.protocol_version)
            .field("nudge", &self.nudge)
            .field("tunnel", &self.tunnel)
            .finish_non_exhaustive()
    }
}

/// It has no token, as the one of [`PeerDescriptor`].
impl std::fmt::Debug for DaemonDescription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonDescription")
            .field("daemon_id", &self.daemon_id)
            .field("name", &self.name)
            .field("avatar", &self.avatar)
            .field("environment", &self.environment)
            .field("os", &self.os)
            .field("port", &self.port)
            .field("protocol_version", &self.protocol_version)
            .field("require_token", &self.require_token)
            .field("autostart", &self.autostart)
            .field("running", &self.running)
            .field("socket", &self.socket)
            .finish_non_exhaustive()
    }
}

impl PeerDescriptor {
    /// The tunnel section as every `ssh` to the host reads it: a section
    /// written before `local_name` existed takes the peer's name in its place.
    pub fn tunnel_spec(&self) -> Option<TunnelSpec> {
        let mut spec = self.tunnel.clone()?;
        if spec.local_name.is_none() {
            spec.local_name = Some(self.name.clone());
        }
        Some(spec)
    }
}

/// The local descriptor for a host reached through an `ssh` local forward:
/// the local end `127.0.0.1:<local_port>` is what the fleet dials.
pub fn paired_descriptor(
    d: &DaemonDescription,
    destination: &str,
    local_port: u16,
    identity_file: Option<String>,
) -> Result<PeerDescriptor> {
    let daemon_id = d
        .daemon_id
        .clone()
        .context("the host daemon has no identity")?;
    // The id names the descriptor file, and it comes from the other machine.
    if daemon_id.parse::<ulid::Ulid>().is_err() {
        anyhow::bail!("the host daemon's identity {daemon_id:?} is not a valid id");
    }
    let name = d.name.clone().context("the host daemon has no name")?;
    let token = d
        .token
        .clone()
        .context("the host daemon did not give its access token")?;
    Ok(PeerDescriptor {
        daemon_id,
        name,
        avatar: d.avatar.clone().unwrap_or_default(),
        address: "127.0.0.1".to_owned(),
        port: local_port,
        environment: d.environment.clone(),
        os: d.os.clone(),
        token,
        protocol_version: d.protocol_version,
        nudge: None,
        tunnel: Some(TunnelSpec {
            destination: destination.to_owned(),
            peer_port: if d.socket.is_some() { 0 } else { d.port },
            peer_socket: d.socket.clone(),
            local_port,
            identity_file,
            uses_peer_key: false,
            local_name: None,
        }),
    })
}
