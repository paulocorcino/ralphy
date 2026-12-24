//! What a failed dial of a peer was: a sleeping distro, a stopped daemon, or a closed or
//! silent ssh tunnel (ADR-0067 §2), in the sentence the operator reads.

use super::super::tunnel::{Ensured, Lost};
use super::super::PeerDescriptor;
use super::PeerStatus;

/// Which "unreachable" a failed dial actually was, given what the host knows
/// about the peer's own distro.
///
/// One state covered two opposite situations, and they want opposite sentences:
/// the environment is not running at all (normal — WSL idles a distro out, and a
/// nudge pays a cold start), or the environment is running and its daemon is not
/// (a fault — the unit died, and a nudge fixes it at once). `running` is `None`
/// when the host could not be asked, and an unasked host must not be made to
/// invent either verdict: the answer degrades to the diagnosis that assumes
/// nothing.
///
/// Pure on purpose — the process that produces `running` lives in `peer::nudge`,
/// the one seam allowed to invoke `wsl.exe`.
pub fn classify_unreachable(
    distro: Option<&str>,
    running: Option<bool>,
    why: String,
) -> PeerStatus {
    match (distro, running) {
        (Some(distro), Some(false)) => PeerStatus::Asleep {
            distro: distro.to_owned(),
        },
        (Some(distro), Some(true)) => PeerStatus::Unreachable {
            why: format!("the distro {distro} is running, but its daemon is not: {why}"),
        },
        _ => PeerStatus::Unreachable { why },
    }
}

/// Which tunnel state a failed dial was, from the answer of the ensure that
/// followed it: a new `ssh` started, or none runs while the next one waits,
/// means the tunnel was closed; the held `ssh` still running means the tunnel
/// is open and the daemon behind it is silent. `said` is the last stderr line
/// of the `ssh` that exited. Pure: the ensure lives in `peer::tunnel`.
pub fn classify_tunnel(
    host: &str,
    ensured: Result<Ensured, String>,
    why: String,
    said: Option<String>,
) -> PeerStatus {
    let host = host.to_owned();
    match ensured {
        Ok(Ensured::Started) => PeerStatus::TunnelClosed {
            host,
            cause: None,
            said,
            retry_in: None,
        },
        Ok(Ensured::Waiting { retry_in }) => PeerStatus::TunnelClosed {
            host,
            cause: None,
            said,
            retry_in: Some(retry_in),
        },
        Ok(Ensured::Running) => PeerStatus::TunnelSilent { host, why },
        Err(cause) => PeerStatus::TunnelClosed {
            host,
            cause: Some(cause),
            said,
            retry_in: None,
        },
    }
}

/// A closed tunnel to a host found by name whose two addresses both failed
/// says why they failed, in place of the last line of one `ssh`.
pub fn with_lost(status: PeerStatus, lost: Option<Lost>) -> PeerStatus {
    match (status, lost) {
        (
            PeerStatus::TunnelClosed {
                host,
                cause: None,
                retry_in,
                ..
            },
            Some(lost),
        ) => PeerStatus::TunnelLost {
            host,
            lost,
            retry_in,
        },
        (status, _) => status,
    }
}

/// The failed-dial path: ask the host about the peer's distro, then classify.
///
/// The question is asked ONLY here — after a dial has already failed and only for
/// a peer that announced a distro — so a fleet whose peers all answer never
/// spawns a process to find that out.
pub(super) async fn diagnose_failed_dial(d: &PeerDescriptor, why: String) -> PeerStatus {
    // A tunnel peer is ensured here too (ADR-0067 §2: "after a probe fails"),
    // and the ensure's answer is what separates its two states.
    if let Some(spec) = d.tunnel_spec() {
        let host = if d.name.is_empty() {
            &d.environment
        } else {
            &d.name
        };
        let (ensured, said, lost) =
            match super::super::tunnel::hold_open(d.daemon_id.clone(), spec).await {
                Ok((ensured, said, lost)) => (Ok(ensured), said, lost),
                Err(e) => (Err(format!("{e:#}")), None, None),
            };
        return with_lost(classify_tunnel(host, ensured, why, said), lost);
    }
    let Some(distro) = d.nudge.as_ref().map(|spec| spec.distro.clone()) else {
        return PeerStatus::Unreachable { why };
    };
    let asked = {
        let distro = distro.clone();
        tokio::task::spawn_blocking(move || super::super::nudge::is_distro_running(&distro)).await
    };
    let running = match asked {
        Ok(Ok(running)) => Some(running),
        // Both arms degrade to "unknown" rather than to a verdict: a host that
        // could not be asked is not a host that said "stopped". Logged, never
        // swallowed — this runs behind an already-failing probe, so a wrong
        // answer here would be invisible without it.
        Ok(Err(e)) => {
            tracing::debug!(%distro, error = %format!("{e:#}"), "could not read distro liveness");
            None
        }
        Err(e) => {
            tracing::debug!(%distro, error = %e, "the distro liveness query did not complete");
            None
        }
    };
    classify_unreachable(Some(&distro), running, why)
}

/// The sentence for a request to `d` that failed before the peer answered.
/// It is the diagnosis a failed handshake gets, so a tunnel whose daemon is
/// silent or a distro that sleeps is named as such, the same way `/api/fleet`
/// names it.
pub(crate) async fn transport_failed(d: &PeerDescriptor, why: String) -> String {
    diagnose_failed_dial(d, why).await.diagnosis(&d.environment)
}
