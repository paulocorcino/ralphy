//! `ralphy host replace-key`: put a new peer key in the place of the one in use, on
//! every host (ADR-0110 D6). One run does what it can now, and says what waits. The
//! record of the store keeps each step, so the next run continues from it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use ralphy_daemon::peer::key::replacement::{self, HostLines, Replacement};
use ralphy_daemon::peer::key::{current_key_path, current_public_line, key_body, NewKey, PeerKey};
use ralphy_daemon::peer::tunnel::by_name_options;
use ralphy_daemon::peer::{self, PeerDescriptor, TunnelSpec};

use super::super::report::Report;
use super::super::shell::{render, HostOp};
use super::super::ssh::{classify, ssh_error, HostOutput, HostShell, SshFailure};
use super::connect::{changed_host, detect_os, os_of, unknown_host};
use super::keys_file::{self, remove_key, KeyLine};
use super::new_line::like_the_old_ones;
use super::remove::reach;
use super::Session;

/// How long one host can take, so one that hangs does not stop the ones after it.
const HOST_LIMIT: Duration = Duration::from_secs(60);

/// How long one run can take. It has its own limit, because the daemon that started it
/// can be gone. It is less than the limit that the daemon gives it.
const RUN_LIMIT: Duration = Duration::from_secs(480);

/// One run of [`replace_key`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Run {
    /// Do nothing when no replacement runs. Else such a run starts one.
    pub(crate) only_continue: bool,
    /// No host is asked after this.
    pub(crate) until: Instant,
}

impl Run {
    pub(crate) fn now(only_continue: bool) -> Run {
        Run {
            only_continue,
            until: Instant::now() + RUN_LIMIT,
        }
    }
}

/// A host that this run could not finish, and why.
type Waits = Vec<(String, anyhow::Error)>;

/// Replaces the peer key of `store`, as far as the hosts answer. `shell_for` opens a
/// shell to a destination, which ends what still runs at the time it gets, and
/// `generate` makes the new key.
pub(crate) fn replace_key<S: HostShell>(
    store: &Path,
    run: Run,
    mut shell_for: impl FnMut(&str, Instant) -> Result<S>,
    generate: impl FnOnce(&NewKey<'_>) -> Result<()>,
    out: &mut Report<impl Write>,
) -> Result<()> {
    if run.only_continue && Replacement::read(store)?.is_none() {
        return out.note("No replacement of the SSH key of Ralphy is running.");
    }
    let Some(record) = replacement::begin(store)? else {
        return out.note("This computer has no SSH key of Ralphy.");
    };
    if !record.new_key_in_use(store)? {
        let Some(new) = replacement::make_new_key(store, generate)? else {
            return out.note("Another run of this command replaced the SSH key of Ralphy.");
        };
        let waits = add_new_lines(store, &record, &new, run.until, &mut shell_for)?;
        name_the_waits(&waits, "does not have the new SSH key yet", out)?;
    }
    let switch = replacement::use_new_key(store)?;
    for why in &switch.undeleted {
        out.note(&format!(
            "A file of the old SSH key is still there: {why:#}"
        ))?;
    }
    if !switch.in_use {
        return out.note(
            "The old SSH key stays in use until every host has the new one. \
             Ralphy tries again when its daemon starts, and when the daemon connects to a \
             host that waits.",
        );
    }
    out.note("The new SSH key of Ralphy is in use.")?;
    let waits = remove_old_lines(store, run.until, &mut shell_for)?;
    name_the_waits(&waits, "can still have the old key line", out)?;
    name_the_forgotten(store, out)
}

fn name_the_waits(waits: &Waits, what: &str, out: &mut Report<impl Write>) -> Result<()> {
    for (name, why) in waits {
        out.note(&format!("{name} {what}: {why:#}"))?;
    }
    Ok(())
}

fn name_the_forgotten(store: &Path, out: &mut Report<impl Write>) -> Result<()> {
    let Some(record) = Replacement::read(store)? else {
        return Ok(());
    };
    for host in record.forgotten() {
        out.note(&format!(
            "{} was removed while it did not answer, and it can still have the old key line. \
             Add the host again, and Ralphy removes the line.",
            host.name
        ))?;
    }
    Ok(())
}

/// Adds the line of `new` on each host that waits for it.
fn add_new_lines<S: HostShell>(
    store: &Path,
    record: &Replacement,
    new: &PeerKey,
    until: Instant,
    shell_for: &mut impl FnMut(&str, Instant) -> Result<S>,
) -> Result<Waits> {
    let mut waits = Waits::new();
    for (host, tunnel) in known_hosts(store) {
        let lines = record.hosts.get(&host.daemon_id);
        if !tunnel.uses_peer_key || lines.is_some_and(|lines| lines.new_line) {
            continue;
        }
        let added = on_host(store, &tunnel, until, shell_for, |s| {
            add_new_line(s, store, new)
        });
        match added {
            Ok(()) => replacement::new_line_is_there(store, &host.daemon_id)?,
            Err(why) => waits.push((host.name, why)),
        }
    }
    Ok(waits)
}

/// Removes the old lines on each host that can still have one.
fn remove_old_lines<S: HostShell>(
    store: &Path,
    until: Instant,
    shell_for: &mut impl FnMut(&str, Instant) -> Result<S>,
) -> Result<Waits> {
    let mut waits = Waits::new();
    let Some(record) = Replacement::read(store)? else {
        return Ok(waits);
    };
    for (host, tunnel) in known_hosts(store) {
        let lines = record.hosts.get(&host.daemon_id);
        if lines.is_none_or(|lines| lines.old_line_removed) {
            continue;
        }
        let removed = on_host(store, &tunnel, until, shell_for, |s| {
            remove_old_bodies(s, &record)
        });
        match removed {
            Ok(()) => replacement::old_line_is_gone(store, &host.daemon_id)?,
            Err(why) => waits.push((host.name, why)),
        }
    }
    Ok(waits)
}

fn known_hosts(store: &Path) -> impl Iterator<Item = (PeerDescriptor, TunnelSpec)> {
    let known = peer::known_in(&store.join("peers"));
    known
        .into_iter()
        .filter_map(|host| host.tunnel_spec().map(|tunnel| (host, tunnel)))
}

/// Runs `work` signed in to the host of `tunnel`, as its tunnel signs in, for
/// [`HOST_LIMIT`] at most.
fn on_host<S: HostShell>(
    store: &Path,
    tunnel: &TunnelSpec,
    until: Instant,
    shell_for: &mut impl FnMut(&str, Instant) -> Result<S>,
    work: impl FnOnce(&mut Session<'_, S>) -> Result<()>,
) -> Result<()> {
    let dest = tunnel.destination.as_str();
    let now = Instant::now();
    ensure!(now < until, "this run had no time left for it");
    let mut shell = shell_for(dest, until.min(now + HOST_LIMIT))?;
    let identity = identity_of(store, tunnel)?;
    let by_name = by_name_options(dest, tunnel.local_name.as_deref());
    let uname = reach(&mut shell, identity.as_deref(), by_name)?;
    if let Some(kind) = classify(&uname) {
        let why = match kind {
            SshFailure::HostKeyUnknown => unknown_host(dest),
            SshFailure::HostKeyChanged => changed_host(dest),
            SshFailure::AuthRefused
            | SshFailure::PasswordRefused
            | SshFailure::Prompt
            | SshFailure::Unreachable
            | SshFailure::Other => uname.stderr.trim().to_owned(),
        };
        return Err(ssh_error(kind, why));
    }
    let os = detect_os(&mut shell, dest, identity.as_deref(), &uname)?;
    work(&mut Session {
        shell: &mut shell,
        dest,
        identity,
        os,
    })
}

/// The key file that signs in to the host of `tunnel`; `None` for the operator's SSH
/// config or agent.
pub(super) fn identity_of(store: &Path, tunnel: &TunnelSpec) -> Result<Option<PathBuf>> {
    if tunnel.uses_peer_key {
        return current_key_path(store);
    }
    Ok(tunnel.identity_file.as_ref().map(PathBuf::from))
}

/// Adds the line of `new` on the host, with the options of the line of the key in
/// use, and proves it with a sign-in. With no line of the key in use, `sshd` reads
/// another file, or another key signed in: then nothing changes.
fn add_new_line<S: HostShell>(s: &mut Session<'_, S>, store: &Path, new: &PeerKey) -> Result<()> {
    let body = key_body(&new.public_line).context("the new SSH key has no public half")?;
    let old = current_public_line(store)?;
    let old = old
        .as_deref()
        .and_then(key_body)
        .context("this computer has no SSH key in use")?;
    // Its options would not be found under the new body.
    ensure!(
        old != body,
        "another run of this command put the new SSH key in use"
    );
    let file = keys_file::read(s)?;
    let lines = like_the_old_ones(&file.text, old, &new.public_line);
    ensure!(
        !lines.is_empty(),
        "the line of the old SSH key is not in the file {} on {}, so Ralphy changed nothing there",
        file.path,
        s.dest
    );
    keys_file::add_lines(s, &file, &lines)?;
    // The answer of the host, and not only the end of `ssh`, is the proof.
    let uname = run_with_new_key(s, new, &HostOp::Uname)?;
    os_of(s.dest, &uname, || {
        run_with_new_key(s, new, &HostOp::WindowsVer)
    })
    .map(|_| ())
}

fn run_with_new_key<S: HostShell>(
    s: &mut Session<'_, S>,
    new: &PeerKey,
    op: &HostOp,
) -> Result<HostOutput> {
    let out = s.shell.run_with_key(new, &render(None, op)?)?;
    let Some(kind) = classify(&out) else {
        return Ok(out);
    };
    let said = out.stderr.trim();
    let why = format!("{} does not accept the new SSH key: {said}", s.dest);
    Err(ssh_error(kind, why))
}

/// Removes the line of each old key of `record`. The session does not sign in with
/// one of them. A line that is not there can be in another file that `sshd` reads, so
/// then the host itself has to refuse the key.
fn remove_old_bodies<S: HostShell>(s: &mut Session<'_, S>, record: &Replacement) -> Result<()> {
    for old in &record.old_bodies {
        let KeyLine::NotIn(path) = remove_key(s, &old.body)? else {
            continue;
        };
        ensure!(
            !s.shell.accepts(&old.public_line())?,
            "{} still accepts the old SSH key, and its line is not in the file {path} there",
            s.dest
        );
    }
    Ok(())
}

/// Writes the descriptor of the host that `ralphy host add` signed in to. While a
/// replacement runs, the host first gets the line of the new key, or loses the old
/// ones. A step that fails waits for the next run.
pub(super) fn save_added_host<S: HostShell>(
    s: &mut Session<'_, S>,
    store: &Path,
    host: &PeerDescriptor,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let lines = match Replacement::read(store)? {
        Some(record) => lines_of_added(s, store, &record, host, out)?,
        None => None,
    };
    replacement::write_host(store, host, s.identity.as_deref(), lines)
}

/// What the added host has of the replacement `record`; `None` when no old line is
/// left there.
fn lines_of_added<S: HostShell>(
    s: &mut Session<'_, S>,
    store: &Path,
    record: &Replacement,
    host: &PeerDescriptor,
    out: &mut Report<impl Write>,
) -> Result<Option<HostLines>> {
    let with_peer_key = host.tunnel.as_ref().is_some_and(|t| t.uses_peer_key);
    let in_use = record.new_key_in_use(store)?;
    if with_peer_key && !in_use {
        let added = match replacement::new_key(store, record) {
            Ok(Some(new)) => add_new_line(s, store, &new),
            Err(why) => Err(why),
            Ok(None) => return Ok(Some(HostLines::of(host, false))),
        };
        if let Err(why) = &added {
            out.note(&format!("Ralphy adds its new SSH key there later: {why:#}"))?;
        }
        return Ok(Some(HostLines::of(host, added.is_ok())));
    }
    // The operator's own key signs in there, and no old line is known.
    if !with_peer_key && !record.knows(&host.daemon_id) {
        return Ok(None);
    }
    let Err(why) = remove_old_bodies(s, record) else {
        return Ok(None);
    };
    out.note(&format!(
        "Ralphy removes its old key line there later: {why:#}"
    ))?;
    Ok(Some(HostLines::of(host, in_use)))
}

#[cfg(test)]
mod tests;
