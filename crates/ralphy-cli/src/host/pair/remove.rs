//! `ralphy host remove`: delete this computer's key line on the host and forget the descriptor.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use ralphy_daemon::peer::key::{current_public_line, key_body, replacement};
use ralphy_daemon::peer::tunnel::by_name_options;
use ralphy_daemon::peer::{remove_descriptor, PeerDescriptor};

use super::super::checks::classify_describe;
use super::super::consent::Consoles;
use super::super::report::Report;
use super::super::shell::HostOp;
use super::super::ssh::{classify, ssh_error, HostShell, SshFailure};
use super::connect::{changed_host, detect_os, unknown_host};
use super::keys_file::{remove_key, KeyLine};
use super::reach::reach;
use super::replace_key::identity_of;
use super::uninstall::{other_computers, uninstall};
use super::Session;

/// What else the operator wants on the host, after its access is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Also {
    Nothing,
    /// Change the access token, which disconnects every other computer.
    RotateToken,
    /// Uninstall Ralphy (ADR-0067, amendment of 2026-12-30).
    Uninstall,
}

impl Also {
    /// Why nothing changed for a host that did not answer; `None` when the host is forgotten.
    fn not_done(self, name: &str) -> Option<String> {
        match self {
            Also::Nothing => None,
            Also::RotateToken => Some(format!(
                "Its access token was not changed, and Ralphy still knows {name}"
            )),
            Also::Uninstall => Some(format!(
                "Ralphy was not uninstalled from {name}. {name} is still in your list"
            )),
        }
    }
}

/// What a host can hold of a replacement of the peer key.
struct OtherKeys {
    /// The key lines other than the one of the key in use.
    lines: Vec<String>,
    /// Whether the record of the replacement reads. One that does not stays as it is.
    reads: bool,
}

impl OtherKeys {
    /// A record that does not read does not keep a person from removing a host.
    fn of(store: &Path, name: &str, out: &mut Report<impl Write>) -> Result<OtherKeys> {
        match replacement::other_lines(store) {
            Ok(lines) => Ok(OtherKeys { lines, reads: true }),
            Err(why) => {
                out.note(&format!(
                    "Ralphy cannot read which other SSH keys of this computer {name} has, so it \
                     removes only the one in use: {why:#}"
                ))?;
                let lines = Vec::new();
                Ok(OtherKeys {
                    lines,
                    reads: false,
                })
            }
        }
    }

    /// Forgets `host`. `has_lines` says that this computer's lines stay on it.
    fn forget(&self, store: &Path, host: &PeerDescriptor, has_lines: bool) -> Result<()> {
        let forgotten = match (self.reads, has_lines) {
            (false, _) => remove_descriptor(store, &host.daemon_id),
            (true, false) => replacement::remove_host(store, host),
            (true, true) => replacement::forget_host(store, host),
        };
        forgotten.with_context(|| format!("forgetting {}", host.name))
    }
}

/// `ralphy host remove`: delete this computer's key line on the host and
/// forget the descriptor. The host daemon keeps running, unless `also` says that
/// Ralphy goes too. The access to the host goes last.
pub(crate) fn remove(
    shell: &mut impl HostShell,
    store: &Path,
    host: &PeerDescriptor,
    also: Also,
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
    let others = OtherKeys::of(store, name, out)?;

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
            public_line,
            others,
        };
        return remove_unreached(store, host, also, unreached, out);
    }
    let os = detect_os(shell, dest, identity.as_deref(), &uname)?;
    let mut s = Session {
        shell,
        dest,
        identity,
        os,
    };

    // Before the key line goes: the peer key may be what signs in.
    match also {
        Also::Nothing => {}
        Also::RotateToken => rotate(&mut s, name, out)?,
        Also::Uninstall => {
            let ours = public_line.iter().chain(&others.lines);
            let ours: Vec<&str> = ours.filter_map(|line| key_body(line)).collect();
            let others = other_computers(&mut s, &ours)?;
            uninstall(&mut s, name, &others, out)?;
        }
    }

    // The line of the key in use goes last: it may be what signs in.
    for body in others.lines.iter().filter_map(|line| key_body(line)) {
        if let KeyLine::NotIn(path) = remove_key(&mut s, body)? {
            out.note(&format!(
                "The file {path} on {name} has no line of another SSH key of Ralphy."
            ))?;
        }
    }
    match public_line.as_deref().and_then(key_body) {
        None => out.note(&format!("This computer has no key of its own on {name}."))?,
        Some(body) => remove_key_line(&mut s, name, body, out)?,
    }

    others.forget(store, host, false)?;
    out.note(&format!("Forgot {name} on this computer."))?;
    out.note("The open tunnel closes when the daemon restarts.")?;
    Ok(())
}

fn rotate<S: HostShell>(
    s: &mut Session<'_, S>,
    name: &str,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let ralphy = classify_describe(&s.run(&HostOp::Describe { with_token: false }, b"")?)?;
    out.agree_to_restart(name, Consoles::of(&ralphy))?;
    s.run_ok(&HostOp::RotateToken, b"")?;
    s.run_ok(&HostOp::Restart, b"")?;
    out.note(&format!(
        "Changed the access token of {name}. \
         Every other computer connected to {name} is now disconnected."
    ))
}

/// A host that `ralphy host remove` could not reach: the SSH failure, the
/// message that says so, and this computer's keys that may remain there.
struct Unreached {
    kind: SshFailure,
    silent: String,
    public_line: Option<String>,
    others: OtherKeys,
}

/// `ralphy host remove` for a host that did not answer: when more was to change
/// there, it fails and Ralphy keeps the host; otherwise the descriptor is forgotten
/// and the operator is told which key line to remove by hand.
fn remove_unreached(
    store: &Path,
    host: &PeerDescriptor,
    also: Also,
    unreached: Unreached,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let name = host.name.as_str();
    let Unreached {
        kind,
        silent,
        public_line,
        others,
    } = unreached;
    if let Some(kept) = also.not_done(name) {
        return Err(ssh_error(kind, format!("{silent}. {kept}")));
    }
    others.forget(store, host, true)?;
    let lines: Vec<String> = public_line.into_iter().chain(others.lines).collect();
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
fn remove_key_line<S: HostShell>(
    s: &mut Session<'_, S>,
    name: &str,
    body: &str,
    out: &mut Report<impl Write>,
) -> Result<()> {
    out.note(&match remove_key(s, body)? {
        KeyLine::Removed => format!("Removed this computer's key line on {name}."),
        KeyLine::NotIn(path) => {
            format!("This computer's key line is not in the file {path} on {name}.")
        }
    })
}
