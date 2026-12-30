//! The two addresses of a paired host: the saved one, then its name on the local network
//! (ADR-0067 A7).

use std::path::Path;

use anyhow::Result;
use ralphy_daemon::peer::{self, tunnel::by_name_options, PeerDescriptor};

use super::super::shell::{render, HostOp};
use super::super::ssh::{classify, HostOutput, HostShell, SshFailure};

/// The options of the attempt by name for the paired host that is saved at `dest`; `None` when
/// no such host has a name on the local network.
pub(in crate::host) fn saved_by_name(store: &Path, dest: &str) -> Option<Vec<String>> {
    let tunnel = saved_host(store, dest)?.tunnel_spec()?;
    by_name_options(dest, tunnel.local_name.as_deref())
}

/// The paired host that is saved at `dest`.
pub(in crate::host) fn saved_host(store: &Path, dest: &str) -> Option<PeerDescriptor> {
    let saved_at = |host: &PeerDescriptor| {
        let tunnel = host.tunnel.as_ref();
        tunnel.is_some_and(|tunnel| tunnel.destination == dest)
    };
    peer::known_in(&store.join("peers"))
        .into_iter()
        .find(saved_at)
}

/// `uname -s` as `identity`, at the address that [`reach_with`] finds.
pub(super) fn reach(
    shell: &mut impl HostShell,
    identity: Option<&Path>,
    by_name: Option<Vec<String>>,
) -> Result<HostOutput> {
    let uname = render(None, &HostOp::Uname)?;
    reach_with(shell, by_name, |shell| shell.run(identity, &uname, b""))
}

/// `attempt` at the saved destination, then by name when the saved address
/// does not reach the paired host. The shell keeps the options of the attempt
/// that answered, also with a refusal; when neither did, the answer of the saved
/// one is kept.
pub(super) fn reach_with<S: HostShell>(
    shell: &mut S,
    by_name: Option<Vec<String>>,
    mut attempt: impl FnMut(&mut S) -> Result<HostOutput>,
) -> Result<HostOutput> {
    let saved = attempt(shell)?;
    let Some(options) = by_name.filter(|_| is_lost(&saved)) else {
        return Ok(saved);
    };
    shell.set_options(options);
    let named = attempt(shell)?;
    if !is_lost(&named) {
        return Ok(named);
    }
    shell.set_options(Vec::new());
    Ok(saved)
}

/// Whether the attempt did not reach the paired host.
fn is_lost(said: &HostOutput) -> bool {
    matches!(
        classify(said),
        Some(
            SshFailure::Unreachable
                | SshFailure::HostKeyUnknown
                | SshFailure::HostKeyChanged
                | SshFailure::Other
        )
    )
}
