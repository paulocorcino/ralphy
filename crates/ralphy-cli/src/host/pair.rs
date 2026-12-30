//! Pairing: the `ralphy host add`, `check` and `remove` flows over a
//! [`HostShell`]. Nothing is written into the local store until every remote
//! step has succeeded, and nothing from the host is written except the one
//! descriptor.

use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ralphy_daemon::peer::key::{replacement, NewKey};
use ralphy_daemon::peer::tunnel::{by_name_options, first_label, saved_private_address};
use ralphy_daemon::peer::{self, DaemonDescription, PeerDescriptor};
use ralphy_release::Build;

use super::checks::{
    classify_describe, evaluate, local_name_check, local_name_configured, local_name_untested,
    parse_doctor, parse_facts, with_doctor, CheckStatus, HostCheck, HostFacts, RalphyOnHost,
};
use super::consent::Consoles;
use super::install::{offer_for, old_version, Offer};
use super::report::Report;
use super::shell::{render, HostOp, HostOs};
use super::ssh::{classify, ssh_error, HostOutput, HostShell};

mod connect;
mod descriptor;
mod keys_file;
mod new_line;
mod port;
mod reach;
mod refresh;
mod remove;
mod replace_key;
mod uninstall;
use connect::connect;
pub(crate) use connect::os_of;
pub(crate) use descriptor::Probe;
use descriptor::{paired, tunnel_descriptor, with_local_name};
use port::LAST_TUNNEL_PORT;
pub(crate) use port::{choose_local_port, FIRST_TUNNEL_PORT};
use reach::saved_by_name;
pub(super) use reach::saved_host;
pub(crate) use refresh::{refresh_token, HostKeepsToken, TokenUnchanged};
pub(crate) use remove::{remove, Also};
pub(crate) use replace_key::{replace_key, Run};

/// The checks, the host's Ralphy, what the probe found, the name to store
/// (see [`knock_by_name`]), and the install offer.
type Surveyed = (
    Vec<HostCheck>,
    RalphyOnHost,
    HostFacts,
    String,
    Option<Offer>,
);

/// This computer, as the add flow needs it.
pub(crate) struct Local<'a> {
    pub store: &'a Path,
    pub daemon_id: Option<String>,
    pub name: Option<String>,
    pub port: u16,
    pub build: Build,
    pub target: Option<&'static str>,
    /// The newest published release tag, read only for a development build.
    pub latest: Option<String>,
}

/// Where a host flow connects: the destination to pass to `ssh`, the key to
/// use (`None` = the operator's SSH config or agent), and how to create the
/// peer key when the host refuses the operator's keys.
pub(crate) struct Destination<'a, K: FnOnce(&NewKey<'_>) -> Result<()>> {
    pub dest: &'a str,
    pub key_file: Option<&'a Path>,
    pub keygen: K,
}

/// A signed-in session: the key to use (`None` = the operator's SSH config or
/// agent) and the host's OS.
pub(super) struct Session<'s, S: HostShell> {
    pub(super) shell: &'s mut S,
    pub(super) dest: &'s str,
    pub(super) identity: Option<PathBuf>,
    pub(super) os: HostOs,
}

impl<S: HostShell> Session<'_, S> {
    /// Run `op`. An `ssh` failure is an error; the remote command's own exit
    /// code is left to the caller.
    pub(super) fn run(&mut self, op: &HostOp, stdin: &[u8]) -> Result<HostOutput> {
        let command = render(Some(self.os), op)?;
        let out = self.shell.run(self.identity.as_deref(), &command, stdin)?;
        if let Some(kind) = classify(&out) {
            let why = format!(
                "the connection to {} failed: {}",
                self.dest,
                out.stderr.trim()
            );
            return Err(ssh_error(kind, why));
        }
        Ok(out)
    }

    /// Run `op` and fail when the remote command fails.
    pub(super) fn run_ok(&mut self, op: &HostOp, stdin: &[u8]) -> Result<HostOutput> {
        let out = self.run(op, stdin)?;
        if !out.ok() {
            bail!(
                "`{}` failed on {}: {}",
                render(Some(self.os), op)?,
                self.dest,
                out.stderr.trim()
            );
        }
        Ok(out)
    }
}

/// Sign in to `destination` at the address that answers, when it is a paired host.
pub(super) fn sign_in<'s, S: HostShell>(
    shell: &'s mut S,
    local: &Local<'_>,
    destination: Destination<'s, impl FnOnce(&NewKey<'_>) -> Result<()>>,
    out: &mut Report<impl Write>,
) -> Result<Session<'s, S>> {
    let dest = destination.dest;
    let by_name = saved_by_name(local.store, dest);
    let (identity, os) = connect(shell, local.store, (destination, by_name), out)?;
    out.connected(os)?;
    Ok(Session {
        shell,
        dest,
        identity,
        os,
    })
}

/// Probe the host and read its Ralphy, then evaluate the checks and what
/// `ralphy host install` could send.
fn survey<S: HostShell>(
    s: &mut Session<'_, S>,
    local: &Local<'_>,
    wanted_name: Option<&str>,
) -> Result<Surveyed> {
    let probe = s.run(&HostOp::Probe, b"")?;
    let facts = parse_facts(s.os, &probe.stdout);
    let described = s.run(&HostOp::Describe { with_token: false }, b"")?;
    let ralphy = classify_describe(&described)?;
    let host_id = match &ralphy {
        RalphyOnHost::Described(d) => d.daemon_id.clone(),
        RalphyOnHost::Missing | RalphyOnHost::Old { .. } => None,
    };
    let names = fleet_names(local, host_id.as_deref());
    let mut checks = evaluate(&facts, &ralphy, &names, s.dest, wanted_name);
    let on_host = old_version(s, &ralphy, local)?;
    let doctor = match ralphy {
        RalphyOnHost::Missing => None,
        RalphyOnHost::Old { .. } | RalphyOnHost::Described(_) => {
            parse_doctor(&s.run(&HostOp::Doctor, b"")?)
        }
    };
    with_doctor(&mut checks, doctor.as_ref(), s.os);
    let (check, name) = knock_by_name(s, &facts);
    checks.extend(check);
    let offer = offer_for(&mut checks, &facts, &ralphy, on_host.as_deref(), local);
    Ok((checks, ralphy, facts, name, offer))
}

/// For a host saved at a private address, the check that this computer finds
/// it at `<name>.local` with its known key. Also the name to store: the first
/// label of the machine name, or empty when the probe could not read it or
/// `ssh` does not connect to the address and port the destination names.
/// The check never blocks, so it fails nothing.
fn knock_by_name<S: HostShell>(
    s: &mut Session<'_, S>,
    facts: &HostFacts,
) -> (Option<HostCheck>, String) {
    let label = facts.host.as_deref().map(first_label);
    let Some(saved) = saved_private_address(s.dest) else {
        return (None, label.unwrap_or_default().to_owned());
    };
    let Some(name) = label else {
        return (Some(local_name_check(s.os, None, None)), String::new());
    };
    if let Some(check) = not_as_typed(s, saved, name) {
        return (Some(check), String::new());
    }
    let check = match by_name_options(s.dest, Some(name)) {
        None => local_name_check(s.os, Some(name), None),
        Some(options) => match s.shell.knock(&options) {
            Ok(answer) => local_name_check(s.os, Some(name), Some(&answer)),
            Err(e) => local_name_untested(name, &format!("{e:#}")),
        },
    };
    (Some(check), name.to_owned())
}

/// `None` when `ssh` connects to `saved`, the address and port the
/// destination names. Else the check that says why the name is not stored:
/// the key of the saved address is not known for sure.
fn not_as_typed<S: HostShell>(
    s: &mut Session<'_, S>,
    (addr, port): (Ipv4Addr, u16),
    name: &str,
) -> Option<HostCheck> {
    match s.shell.resolve() {
        Ok((host, found)) if host == addr.to_string() && found == port => None,
        Ok(_) => Some(local_name_configured()),
        Err(e) => Some(local_name_untested(name, &format!("{e:#}"))),
    }
}

/// The names of this computer's daemon and of every peer that is not
/// `host_id`, which may keep its own name.
fn fleet_names(local: &Local<'_>, host_id: Option<&str>) -> Vec<String> {
    let peers = peer::known_in(&local.store.join("peers"));
    local
        .name
        .iter()
        .cloned()
        .chain(
            peers
                .into_iter()
                .filter(|p| Some(p.daemon_id.as_str()) != host_id)
                .map(|p| p.name),
        )
        .collect()
}

fn is_self(local: &Local<'_>, host_id: Option<&str>) -> bool {
    host_id.is_some() && host_id == local.daemon_id.as_deref()
}

/// `ralphy host add`: check the host, apply the fixes, read its token, and
/// write the local descriptor with its tunnel section. Writing the descriptor
/// is the last side effect, so a failure anywhere before it leaves the local
/// store as it was.
#[expect(
    clippy::too_many_arguments,
    reason = "each input of the add flow is a separate thing that the tests replace"
)]
pub(crate) fn add(
    shell: &mut impl HostShell,
    local: &Local<'_>,
    dest: &str,
    key_file: Option<&Path>,
    wanted_name: Option<&str>,
    keygen: impl FnOnce(&NewKey<'_>) -> Result<()>,
    is_free: impl Fn(u16) -> bool,
    probe: Probe<'_>,
    out: &mut Report<impl Write>,
) -> Result<PeerDescriptor> {
    let destination = Destination {
        dest,
        key_file,
        keygen,
    };
    // The last step needs the record, and `connect` can already add a key on the host.
    replacement::ensure_it_reads(local.store)?;
    // Its address is saved when the host is added.
    let (identity, os) = connect(shell, local.store, (destination, None), out)?;
    out.connected(os)?;
    let mut s = Session {
        shell,
        dest,
        identity,
        os,
    };
    let (checks, ralphy, facts, local_name, offer) = survey(&mut s, local, wanted_name)?;
    out.checks(dest, os, &checks, offer.as_ref())?;
    refuse_unpairable(local, dest, &ralphy, &checks)?;
    let restarts = needs_restart(&ralphy, os) || checks.iter().any(is_fixed_by_a_restart);
    if restarts {
        out.agree_to_restart(dest, Consoles::of(&ralphy))?;
    }
    apply_fixes(&mut s, &checks, facts.user.as_deref(), out)?;
    if restarts {
        s.run_ok(&HostOp::Restart, b"")?;
        out.note(&format!("Restarted the daemon on {dest}."))?;
    }

    let described = s.run(&HostOp::Describe { with_token: true }, b"")?;
    let RalphyOnHost::Described(d) = classify_describe(&described)? else {
        bail!("the Ralphy on {dest} stopped answering `ralphy daemon describe`");
    };
    if is_self(local, d.daemon_id.as_deref()) {
        bail!("the host {dest} is this computer's own daemon");
    }
    let existing = peer::known_in(&local.store.join("peers"));
    let same = |p: &&PeerDescriptor| Some(p.daemon_id.as_str()) == d.daemon_id.as_deref();
    let keep = existing.iter().find(same).map(|p| p.port);
    let taken: Vec<u16> = existing
        .iter()
        .filter(|p| !same(p))
        .map(|p| p.port)
        .collect();
    let port = choose_local_port(local.port, &taken, keep, is_free).with_context(|| {
        format!("no free local port between {FIRST_TUNNEL_PORT} and {LAST_TUNNEL_PORT}")
    })?;
    let paired = |d: &DaemonDescription| paired(d, &s, local.store, port);
    let descriptor = with_local_name(tunnel_descriptor(&d, paired, probe, out)?, local_name);
    replace_key::save_added_host(&mut s, local.store, &descriptor, out)?;
    out.added(&descriptor, dest, port)?;
    Ok(descriptor)
}

/// The host cannot be paired: it is this computer's own daemon, or a check
/// blocks.
fn refuse_unpairable(
    local: &Local<'_>,
    dest: &str,
    ralphy: &RalphyOnHost,
    checks: &[HostCheck],
) -> Result<()> {
    if let RalphyOnHost::Described(d) = ralphy {
        if is_self(local, d.daemon_id.as_deref()) {
            bail!("the host {dest} is this computer's own daemon");
        }
    }
    if checks.iter().any(HostCheck::is_blocking) {
        bail!(
            "the host {dest} is not ready: do what the checks above say, \
             then run this command again"
        );
    }
    Ok(())
}

/// Must the daemon restart whatever the fixes are? A daemon that is not
/// running, or that runs without a socket on a Unix host, is an older daemon:
/// the restart brings up the socket that the descriptor should name
/// (ADR-0067 amendment M3).
fn needs_restart(ralphy: &RalphyOnHost, os: HostOs) -> bool {
    let restart_needed =
        |d: &DaemonDescription| !d.running || (os != HostOs::Windows && d.socket.is_none());
    !matches!(ralphy, RalphyOnHost::Described(d) if !restart_needed(d))
}

/// Whether the fix of `check` takes effect only when the daemon starts again.
fn is_fixed_by_a_restart(check: &HostCheck) -> bool {
    matches!(
        check.status,
        CheckStatus::Fix(HostOp::RequireTokenOn | HostOp::SetName { .. })
    )
}

/// Run every fix of `checks`, in order. A linger fix that fails is not fatal: the report names
/// the command to run with `sudo`.
fn apply_fixes<S: HostShell>(
    s: &mut Session<'_, S>,
    checks: &[HostCheck],
    user: Option<&str>,
    out: &mut Report<impl Write>,
) -> Result<()> {
    for check in checks {
        let CheckStatus::Fix(op) = &check.status else {
            continue;
        };
        let answer = s.run(op, b"")?;
        if !answer.ok() {
            if *op == HostOp::EnableLinger {
                out.linger_needs_sudo(user.unwrap_or("<user>"))?;
                continue;
            }
            bail!(
                "`{}` failed on {}: {}",
                render(Some(s.os), op)?,
                s.dest,
                answer.stderr.trim()
            );
        }
        out.fixed(check, &render(Some(s.os), op)?)?;
    }
    Ok(())
}

/// `ralphy host check`: the same checks as `add`, printed. Changes nothing on
/// the host. When the host refuses the SSH config, it creates this computer's
/// peer key like `add` does, so the failure can show the line to add on the
/// host; the ADE dialog has no other way to get that line.
pub(crate) fn check(
    shell: &mut impl HostShell,
    local: &Local<'_>,
    destination: Destination<'_, impl FnOnce(&NewKey<'_>) -> Result<()>>,
    wanted_name: Option<&str>,
    out: &mut Report<impl Write>,
) -> Result<Vec<HostCheck>> {
    let mut s = sign_in(shell, local, destination, out)?;
    let (dest, os) = (s.dest, s.os);
    let (checks, _, _, _, offer) = survey(&mut s, local, wanted_name)?;
    out.checks(dest, os, &checks, offer.as_ref())?;
    Ok(checks)
}

/// The tunnel peer whose name or daemon id is `name_or_id`, also when its token does not open.
pub(crate) fn find_host(store: &Path, name_or_id: &str) -> Result<PeerDescriptor> {
    let peers = peer::known_in(&store.join("peers"));
    let hosts: Vec<PeerDescriptor> = peers.into_iter().filter(|p| p.tunnel.is_some()).collect();
    if let Some(found) = hosts
        .iter()
        .find(|p| p.name == name_or_id || p.daemon_id == name_or_id)
    {
        return Ok(found.clone());
    }
    let names: Vec<&str> = hosts.iter().map(|p| p.name.as_str()).collect();
    if names.is_empty() {
        bail!("no host is named {name_or_id}: this computer has no hosts")
    }
    bail!(
        "no host is named {name_or_id}. The hosts are: {}",
        names.join(", ")
    )
}

/// The tunnel peer whose daemon id is `id`. A name is no key: a host can name itself as it
/// likes.
pub(crate) fn find_host_by_id(store: &Path, id: &str) -> Result<PeerDescriptor> {
    let peers = peer::known_in(&store.join("peers"));
    let found = peers
        .into_iter()
        .find(|p| p.tunnel.is_some() && p.daemon_id == id);
    found.with_context(|| format!("no host has the daemon id {id}"))
}

#[cfg(test)]
pub(super) mod tests;

#[cfg(test)]
mod doctor_tests;
