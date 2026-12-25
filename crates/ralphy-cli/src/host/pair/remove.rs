//! `ralphy host remove`: delete this computer's key line on the host and forget the descriptor.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use ralphy_daemon::peer::key::{current_public_line, key_body, replacement};
use ralphy_daemon::peer::tunnel::by_name_options;
use ralphy_daemon::peer::{remove_descriptor, PeerDescriptor};

use super::super::report::Report;
use super::super::shell::{render, HostOp, HostOs};
use super::super::ssh::{classify, ssh_error, HostOutput, HostShell, SshFailure};
use super::connect::{changed_host, detect_os, unknown_host};
use super::replace_key::{identity_of, remove_quietly};
use super::Session;

fn forget(store: &Path, host: &PeerDescriptor) -> Result<()> {
    remove_descriptor(store, &host.daemon_id).with_context(|| format!("forgetting {}", host.name))
}

/// `ralphy host remove`: delete this computer's key line on the host and
/// forget the descriptor. The host daemon keeps running; with `rotate_token`
/// its token changes, which disconnects every other computer that uses it.
pub(crate) fn remove(
    shell: &mut impl HostShell,
    store: &Path,
    host: &PeerDescriptor,
    rotate_token: bool,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let name = host.name.as_str();
    let tunnel = host
        .tunnel
        .as_ref()
        .with_context(|| format!("{name} is not reached through a tunnel"))?;
    let dest = tunnel.destination.as_str();
    let identity = identity_of(store, tunnel)?;
    let public_line = current_public_line(store)?;
    let other_lines = replacement::other_lines(store)?;

    let by_name = host
        .tunnel_spec()
        .and_then(|t| by_name_options(&t.destination, t.local_name.as_deref()));
    let uname = reach(shell, identity.as_deref(), by_name)?;
    match classify(&uname) {
        Some(k @ SshFailure::HostKeyUnknown) => return Err(ssh_error(k, unknown_host(dest))),
        Some(k @ SshFailure::HostKeyChanged) => return Err(ssh_error(k, changed_host(dest))),
        _ => {}
    }
    if let Some(kind) = classify(&uname) {
        let silent = format!("{name} did not answer: {}", uname.stderr.trim());
        let unreached = Unreached {
            kind,
            silent,
            lines: public_line.into_iter().chain(other_lines).collect(),
        };
        return remove_unreached(store, host, rotate_token, unreached, out);
    }
    let os = detect_os(shell, dest, identity.as_deref(), &uname)?;
    let mut s = Session {
        shell,
        dest,
        identity,
        os,
    };

    // Rotate before the key line goes: the peer key may be what signs in.
    if rotate_token {
        s.run_ok(&HostOp::RotateToken, b"")?;
        s.run_ok(&HostOp::Restart, b"")?;
        out.note(&format!(
            "Changed the access token of {name}. \
             Every other computer connected to {name} is now disconnected."
        ))?;
    }

    // The line of the key in use goes last: it may be what signs in.
    for body in other_lines.iter().filter_map(|line| key_body(line)) {
        remove_quietly(&mut s, name, body)?;
    }
    match public_line.as_deref().and_then(key_body) {
        None => out.note(&format!("This computer has no key of its own on {name}."))?,
        Some(body) => remove_key_line(&mut s, name, body, out)?,
    }

    replacement::host_is_removed(store, &host.daemon_id)?;
    forget(store, host)?;
    out.note(&format!("Forgot {name} on this computer."))?;
    out.note("The open tunnel closes when the daemon restarts.")?;
    Ok(())
}

/// `uname -s` at the saved destination, then by name when the saved address
/// does not reach the paired host. The shell keeps the options of the attempt
/// that answered; when neither did, the answer of the saved one is kept.
pub(super) fn reach(
    shell: &mut impl HostShell,
    identity: Option<&Path>,
    by_name: Option<Vec<String>>,
) -> Result<HostOutput> {
    let uname = render(None, &HostOp::Uname)?;
    let saved = shell.run(identity, &uname, b"")?;
    let lost = matches!(
        classify(&saved),
        Some(
            SshFailure::Unreachable
                | SshFailure::HostKeyUnknown
                | SshFailure::HostKeyChanged
                | SshFailure::Other
        )
    );
    let Some(options) = by_name.filter(|_| lost) else {
        return Ok(saved);
    };
    shell.set_options(options);
    let named = shell.run(identity, &uname, b"")?;
    if classify(&named).is_none() {
        return Ok(named);
    }
    shell.set_options(Vec::new());
    Ok(saved)
}

/// A host that `ralphy host remove` could not reach: the SSH failure, the
/// message that says so, and this computer's key lines that may remain there.
struct Unreached {
    kind: SshFailure,
    silent: String,
    lines: Vec<String>,
}

/// `ralphy host remove` for a host that did not answer: with a token rotation
/// it fails and Ralphy keeps the host; otherwise the descriptor is forgotten
/// and the operator is told which key line to remove by hand.
fn remove_unreached(
    store: &Path,
    host: &PeerDescriptor,
    rotate_token: bool,
    unreached: Unreached,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let name = host.name.as_str();
    let Unreached {
        kind,
        silent,
        lines,
    } = unreached;
    if rotate_token {
        let why =
            format!("{silent}. Its access token was not changed, and Ralphy still knows {name}");
        return Err(ssh_error(kind, why));
    }
    replacement::host_is_forgotten(store, host)?;
    forget(store, host)?;
    out.note(&format!("Forgot {name} on this computer."))?;
    let remains = match lines.len() {
        0 => {
            return out.note(&format!(
                "{silent}. This computer has no key of its own there."
            ))
        }
        1 => format!("The key line remains on {name}: remove this line from its"),
        _ => format!("These key lines can remain on {name}: remove them from its"),
    };
    Err(ssh_error(
        kind,
        format!(
            "{silent}. {remains} authorized keys file:\n{}",
            lines.join("\n")
        ),
    ))
}

/// Delete every line of the host's authorized keys file that holds `body`.
/// An administrator on Windows has its keys in another file.
pub(super) fn remove_key_line<S: HostShell>(
    s: &mut Session<'_, S>,
    name: &str,
    body: &str,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let admin = is_admin(s)?;
    let keys = s.run_ok(&HostOp::ReadKeys { admin }, b"")?;
    match without_key_line(&keys.stdout, body) {
        None => out.note(&format!("This computer's key line is not on {name}."))?,
        Some(rest) if rest.trim().is_empty() => {
            s.run_ok(&HostOp::ClearKeys { admin }, b"")?;
            out.note(&format!("Removed this computer's key line on {name}."))?;
        }
        Some(rest) => {
            let bytes = rest.len();
            s.run_ok(&HostOp::WriteKeys { admin, bytes }, rest.as_bytes())?;
            out.note(&format!("Removed this computer's key line on {name}."))?;
        }
    }
    Ok(())
}

/// Whether the account is an administrator on Windows, which has another keys file.
pub(super) fn is_admin<S: HostShell>(s: &mut Session<'_, S>) -> Result<bool> {
    if s.os != HostOs::Windows {
        return Ok(false);
    }
    let probe = s.run(&HostOp::Probe, b"")?;
    Ok(probe.stdout.contains("S-1-5-32-544"))
}

/// `text` without every line that holds `body` as one whole field. A key line
/// may start with options (`restrict,port-forwarding ssh-ed25519 …`), so the
/// body is not always the second field; a longer key that only contains the
/// body is kept. Line endings are kept byte for byte. `None` when no line
/// matched.
pub(crate) fn without_key_line(text: &str, body: &str) -> Option<String> {
    let mut kept = String::with_capacity(text.len());
    let mut dropped = false;
    for line in text.split_inclusive('\n') {
        if line.split_whitespace().any(|field| field == body) {
            dropped = true;
        } else {
            kept.push_str(line);
        }
    }
    dropped.then_some(kept)
}
