//! The descriptor that `ralphy host add` writes for a host: how the daemon reaches it, proved by a
//! request through the tunnel.

use std::io::Write;
use std::path::Path;

use anyhow::{bail, Result};
use ralphy_daemon::peer::{self, DaemonDescription, PeerDescriptor, TunnelSpec};

use super::super::probe::SetupPending;
use super::super::report::Report;
use super::super::ssh::HostShell;
use super::Session;

/// The `daemon_id` that answers through a tunnel opened with this spec and the
/// host's access token, or why nothing answered.
pub(crate) type Probe<'a> = &'a dyn Fn(&TunnelSpec, Option<&str>) -> Result<String>;

/// `descriptor` with the `name` the daemon dials as `<name>.local` when the
/// saved address does not answer. An empty name is stored too: it says the
/// host has none, where an absent one is a descriptor older than the field.
pub(super) fn with_local_name(mut descriptor: PeerDescriptor, name: String) -> PeerDescriptor {
    if let Some(tunnel) = descriptor.tunnel.as_mut() {
        tunnel.local_name = Some(name);
    }
    descriptor
}

/// What `paired` makes of the host daemon `d`, naming the daemon's socket when it
/// answers there and its port otherwise.
pub(super) fn tunnel_descriptor(
    d: &DaemonDescription,
    paired: impl Fn(&DaemonDescription) -> Result<PeerDescriptor>,
    probe: Probe<'_>,
    out: &mut Report<impl Write>,
) -> Result<PeerDescriptor> {
    let descriptor = paired(d)?;
    let Err(why) = reached_through_socket(&descriptor, d, probe) else {
        return Ok(descriptor);
    };
    // The daemon did answer, so its port would refuse too.
    if why.is::<SetupPending>() {
        return Err(why);
    }
    let why = format!("{why:#}");
    let by_port = DaemonDescription {
        socket: None,
        ..d.clone()
    };
    let descriptor = paired(&by_port)?;
    port_fallback(&descriptor, d, &why, probe)?;
    out.note(&format!(
        "The host does not forward a connection to the daemon's socket ({why}). \
         This computer reaches the daemon through its port {}.",
        d.port
    ))?;
    Ok(descriptor)
}

/// The descriptor of `d` at the local port `port`, with the key that `s` signed in with: the mark
/// when it is the peer key.
pub(super) fn paired(
    d: &DaemonDescription,
    s: &Session<'_, impl HostShell>,
    store: &Path,
    port: u16,
) -> Result<PeerDescriptor> {
    let identity_file = s.identity.as_ref().map(|p| p.display().to_string());
    let mut descriptor = peer::paired_descriptor(d, s.dest, port, identity_file)?;
    if let Some(tunnel) = descriptor.tunnel.as_mut() {
        tunnel.mark_peer_key(store);
    }
    Ok(descriptor)
}

/// `Ok` when the descriptor names no socket, or when its daemon answers
/// through it. An `sshd` with `AllowStreamLocalForwarding no` accepts the
/// tunnel and refuses each connection, so only a request shows it (ADR-0067
/// amendment 2026-10-02).
fn reached_through_socket(
    descriptor: &PeerDescriptor,
    d: &DaemonDescription,
    probe: Probe<'_>,
) -> Result<()> {
    let Some(tunnel) = descriptor
        .tunnel
        .as_ref()
        .filter(|t| t.peer_socket.is_some())
    else {
        return Ok(());
    };
    match probe(tunnel, d.token.as_deref()) {
        Ok(id) if Some(id.as_str()) == d.daemon_id.as_deref() => Ok(()),
        Ok(id) => bail!("another daemon answered: {id}"),
        Err(why) => Err(why),
    }
}

/// The port form is used only when this account's daemon answers on the port.
/// On a host with several accounts the port may belong to another account.
fn port_fallback(
    descriptor: &PeerDescriptor,
    d: &DaemonDescription,
    socket_why: &str,
    probe: Probe<'_>,
) -> Result<()> {
    let Some(tunnel) = descriptor.tunnel.as_ref() else {
        bail!("the descriptor of the host has no tunnel");
    };
    match probe(tunnel, d.token.as_deref()) {
        Ok(id) if Some(id.as_str()) == d.daemon_id.as_deref() => Ok(()),
        Ok(id) => bail!(
            "the host does not forward a connection to the daemon's socket ({socket_why}), \
             and its port {} belongs to another daemon ({id}): ask the host's administrator \
             to set `AllowStreamLocalForwarding yes` for sshd",
            d.port
        ),
        Err(why) => bail!(
            "the host does not forward a connection to the daemon's socket ({socket_why}), \
             and its port {} does not reach this account's daemon ({why:#}): ask the host's \
             administrator to set `AllowStreamLocalForwarding yes` for sshd",
            d.port
        ),
    }
}
