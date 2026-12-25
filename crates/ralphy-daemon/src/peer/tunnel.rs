//! The peer tunnel (docs/adr/0067 §2): one `ssh -N -L` local forward per peer on
//! another machine, so that peer's daemon answers on this machine's loopback and
//! the loopback gate of `peer::client` passes unchanged.
//!
//! Held the way `peer::nudge` holds a keepalive: started detached, never waited
//! on, and replaced when it has exited. It is signalled only when its host was
//! edited, because the spec it runs is then out of date. Holding a handle is not
//! supervision — the daemon on the other machine belongs to that machine's own
//! service manager. Unlike the keepalive, it runs on every OS.
//!
//! An `ssh` that keeps exiting before its peer answers is replaced later each
//! time (`WAITS`), so an unreachable host does not cost an `ssh` per probe
//! (ADR-0067 amendment 2026-10-12). A host saved at a private address is also
//! dialled by its name when that address fails (amendment 2026-12-20).
//!
//! The ssh is the system OpenSSH, so the operator's `~/.ssh/config` (aliases,
//! jump hosts) applies with no code here. On Windows the OpenSSH that ships with
//! Windows wins over Git for Windows' `ssh`, even when Git's comes first on
//! `PATH`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::client::{classify_self_dial, SelfRef};
use super::{PeerDescriptor, TunnelSpec};
use backoff::{backoff_gate, record_exit, Failing};
pub use by_name::{by_name_options, first_label, saved_private_address};
use by_name::{dialled, spec_by_name, Attempt};
pub use found::Lost;
use said::{watch_stderr, Said};

mod backoff;
mod by_name;
mod found;
mod said;

#[cfg(test)]
mod tests;

/// Environment override naming the program to run in place of `ssh`. A test-only
/// seam, like `RALPHY_DAEMON_AGENT_OVERRIDE`: an integration test's helper binary
/// is not reachable from a `#[cfg(test)]` path in the compiled lib.
const SSH_OVERRIDE_ENV: &str = "RALPHY_DAEMON_SSH_OVERRIDE";

/// The exact argv of the tunnel, vector form, no shell. `ServerAlive*` make a
/// forward that a VPN drop broke exit in about 45 s instead of hours; `--` keeps
/// a destination that starts with `-` from being read as an option.
/// `StrictHostKeyChecking=yes` refuses a changed or unknown host key, also when
/// the operator's SSH config is less strict. `ConnectTimeout` ends an attempt
/// at an address nobody holds before the OS does (21 s on Windows, about
/// 2 minutes on Linux), so the attempt by name starts sooner.
/// `ExitOnForwardFailure` does not cover a socket that refuses a connection:
/// the forward is set up and the failure shows only when a client connects
/// (measured 2026-10-02, `OpenSSH_for_Windows_9.5p2` to `OpenSSH_8.2p1`).
pub fn tunnel_argv(ssh: &Path, spec: &TunnelSpec) -> Vec<String> {
    attempt_argv(ssh, spec, Attempt::Saved)
}

/// [`tunnel_argv`] for `attempt`: the attempt by name adds the options of
/// [`by_name_options`]; a host that has none is always dialled as saved.
fn attempt_argv(ssh: &Path, spec: &TunnelSpec, attempt: Attempt) -> Vec<String> {
    let target = match &spec.peer_socket {
        Some(socket) => socket.clone(),
        None => format!("127.0.0.1:{}", spec.peer_port),
    };
    let mut argv = vec![
        ssh.display().to_string(),
        "-N".to_owned(),
        "-L".to_owned(),
        format!("127.0.0.1:{}:{}", spec.local_port, target),
        "-o".to_owned(),
        "BatchMode=yes".to_owned(),
        "-o".to_owned(),
        "StrictHostKeyChecking=yes".to_owned(),
        "-o".to_owned(),
        "ConnectTimeout=15".to_owned(),
        "-o".to_owned(),
        "ExitOnForwardFailure=yes".to_owned(),
        "-o".to_owned(),
        "ServerAliveInterval=15".to_owned(),
        "-o".to_owned(),
        "ServerAliveCountMax=3".to_owned(),
    ];
    if let Some(identity) = &spec.identity_file {
        argv.push("-i".to_owned());
        argv.push(identity.clone());
    }
    if attempt == Attempt::ByName {
        argv.extend(spec_by_name(spec).unwrap_or_default());
    }
    argv.push("--".to_owned());
    argv.push(spec.destination.clone());
    argv
}

/// Which `ssh` to run: `<system_root>\System32\OpenSSH\ssh.exe` when it is a
/// file, else the first `ssh` on `path_var`. Pure over its inputs; the caller
/// passes `system_root` only on Windows.
pub fn choose_ssh(
    system_root: Option<&Path>,
    path_var: Option<OsString>,
    pathext: Option<OsString>,
) -> Option<PathBuf> {
    system_root
        .map(|root| root.join("System32").join("OpenSSH").join("ssh.exe"))
        .filter(|p| p.is_file())
        .or_else(|| ralphy_proc_util::find_program("ssh", path_var, pathext))
}

/// The `ssh` this process runs, `None` when the host has none.
pub fn ssh_program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(SSH_OVERRIDE_ENV).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let system_root = cfg!(windows)
        .then(|| std::env::var_os("SystemRoot"))
        .flatten()
        .map(PathBuf::from);
    choose_ssh(
        system_root.as_deref(),
        std::env::var_os("PATH"),
        std::env::var_os("PATHEXT"),
    )
}

/// Spawn `argv` detached: null stdin and stdout, a piped stderr (its last line
/// is why the tunnel closed, see [`watch_stderr`]), a hidden console on
/// Windows, its own process group on Unix (so a Ctrl+C to a foreground daemon
/// does not reach it). The `Child` is kept only for `try_wait`; dropping it
/// never kills.
fn spawn_detached(argv: &[String]) -> Result<Child> {
    use std::process::{Command, Stdio};

    let Some((program, rest)) = argv.split_first() else {
        anyhow::bail!("cannot spawn an empty tunnel argv");
    };
    let mut cmd = Command::new(program);
    cmd.args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    ralphy_proc_util::no_window(&mut cmd);
    ralphy_proc_util::own_process_group(&mut cmd);
    crate::child_env::remove_secrets(&mut cmd);
    cmd.spawn()
        .with_context(|| format!("starting the tunnel `{}`", argv.join(" ")))
}

/// What an ensure did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ensured {
    /// It started a new `ssh`.
    Started,
    /// The `ssh` it holds is still running.
    Running,
    /// No `ssh` runs: the ones before kept exiting, and the next one starts
    /// after `retry_in`.
    Waiting { retry_in: Duration },
}

/// One held `ssh`: the process, when it started, the spec it runs, the
/// address it dials, what it says, and whether its peer answered through it.
struct Held {
    child: Child,
    started: Instant,
    spec: TunnelSpec,
    attempt: Attempt,
    said: Said,
    answered: bool,
}

/// Behind the one [`Tunnels`] lock: the held `ssh` per peer, the last line
/// of the one that exited before it, the exits since the peer answered, the
/// address that answered last, and why the last pair of attempts failed.
/// `failing` outlives `held`, which an exit removes.
#[derive(Default)]
struct State {
    held: HashMap<String, Held>,
    last_said: HashMap<String, String>,
    failing: HashMap<String, Failing>,
    in_use: HashMap<String, Attempt>,
    lost: HashMap<String, Lost>,
}

/// The tunnels this process holds, one per peer `daemon_id`, each with the spec
/// it was opened with. Process-wide for the same reason as
/// `nudge::Keepalives`: the handles live as long as this daemon does, and the
/// next daemon acquires its own.
///
/// A `std::sync::Mutex`, never held across an `.await`: `ensure` spawns a
/// process, so every caller on the reactor hands it to `spawn_blocking`.
pub struct Tunnels(Mutex<State>);

impl std::fmt::Debug for Tunnels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tunnels").finish_non_exhaustive()
    }
}

impl Default for Tunnels {
    fn default() -> Self {
        Self::new()
    }
}

static TUNNELS: LazyLock<Tunnels> = LazyLock::new(Tunnels::new);

/// This process's tunnel registry.
pub fn tunnels() -> &'static Tunnels {
    &TUNNELS
}

impl Tunnels {
    pub fn new() -> Self {
        Tunnels(Mutex::new(State::default()))
    }

    /// Hold the tunnel to `daemon_id` open: start its `ssh` unless the one this
    /// process already started is still running with the same spec. Returns
    /// whether a new one was started. A running `ssh` whose spec differs (the
    /// host was edited) is stopped first, so the edit applies now (ADR-0067,
    /// amendment "the Hosts dialog", H4).
    pub fn ensure(&self, daemon_id: &str, spec: &TunnelSpec) -> Result<bool> {
        Ok(self.ensure_or_wait(daemon_id, spec)? == Ensured::Started)
    }

    /// [`Tunnels::ensure`], and say when no `ssh` runs because the next one
    /// waits.
    pub fn ensure_or_wait(&self, daemon_id: &str, spec: &TunnelSpec) -> Result<Ensured> {
        self.ensure_with(daemon_id, spec, (Instant::now(), false), |attempt| {
            spawn_ssh(spec, attempt)
        })
    }

    /// [`Tunnels::ensure_or_wait`] for an operator who asked to wake the peer:
    /// the exit is counted, but the next `ssh` does not wait for it.
    pub fn wake(&self, daemon_id: &str, spec: &TunnelSpec) -> Result<Ensured> {
        self.ensure_with(daemon_id, spec, (Instant::now(), true), |attempt| {
            spawn_ssh(spec, attempt)
        })
    }

    /// The peer `daemon_id` answered a dial through its tunnel made at
    /// `dialled_at`: the next exit of its `ssh` is replaced at once, and the
    /// address it dials is tried first.
    pub fn answered(&self, daemon_id: &str, dialled_at: Instant) {
        self.lock().answered(daemon_id, dialled_at);
    }

    /// `<name>.local` when the peer last answered there and not at the
    /// address of its `spec`.
    pub fn address_in_use(&self, daemon_id: &str, spec: &TunnelSpec) -> Option<String> {
        let state = self.lock();
        (state.in_use.get(daemon_id) == Some(&Attempt::ByName))
            .then(|| dialled(spec, Attempt::ByName))
    }

    /// Why the last pair of attempts to `daemon_id` failed, when a pair did.
    pub fn lost(&self, daemon_id: &str) -> Option<Lost> {
        self.lock().lost.get(daemon_id).cloned()
    }

    // A poisoned lock means a panic mid-insert; the map is still a map, and
    // refusing every future tunnel over it would be the worse failure.
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Ensure the tunnel of every descriptor that has one, skipping this
    /// daemon's own descriptor and any tunnel whose local end is this daemon's
    /// port (the self-dial gate, logged with its usual text). A failure is
    /// logged per peer and never stops the others.
    pub fn ensure_all(&self, descriptors: &[PeerDescriptor], me: SelfRef<'_>) {
        for d in descriptors {
            if d.daemon_id == me.daemon_id {
                continue;
            }
            let Some(spec) = d.tunnel_spec() else {
                continue;
            };
            if let Some(refused) = classify_self_dial(&d.address, spec.local_port, me) {
                tracing::warn!(peer = %d.environment, "{}", refused.diagnosis(&d.environment));
                continue;
            }
            if let Err(e) = self.ensure(&d.daemon_id, &spec) {
                tracing::warn!(
                    peer = %d.environment,
                    error = %format!("{e:#}"),
                    "could not open the tunnel to a peer"
                );
            }
        }
    }

    /// Whether the `ssh` this process holds for `daemon_id` is still running.
    pub fn is_alive(&self, daemon_id: &str) -> bool {
        let mut state = self.lock();
        state
            .held
            .get_mut(daemon_id)
            .is_some_and(|h| matches!(h.child.try_wait(), Ok(None)))
    }

    /// The last line the previous `ssh` to `daemon_id` wrote on its stderr
    /// before it exited, when it wrote one.
    pub fn last_said(&self, daemon_id: &str) -> Option<String> {
        let state = self.lock();
        state.last_said.get(daemon_id).cloned()
    }

    fn ensure_with(
        &self,
        daemon_id: &str,
        spec: &TunnelSpec,
        (now, wake): (Instant, bool),
        spawn: impl FnOnce(Attempt) -> Result<Child>,
    ) -> Result<Ensured> {
        let mut state = self.lock();
        if let Some(running) = reap_held(&mut state, daemon_id, spec, now) {
            return Ok(running);
        }
        if let Some(waiting) = backoff_gate(&mut state, daemon_id, spec, now, wake) {
            return Ok(waiting);
        }
        let attempt = state.next_attempt(daemon_id);
        let mut child = spawn(attempt)?;
        let said = watch_stderr(&mut child);
        state.held.insert(
            daemon_id.to_owned(),
            Held {
                child,
                started: Instant::now(),
                spec: spec.clone(),
                attempt,
                said,
                answered: false,
            },
        );
        Ok(Ensured::Started)
    }
}

/// Look at the `ssh` held for `daemon_id`: `Running` when it still runs
/// `spec`. Else it is stopped (an edited host) or its exit is recorded, and
/// `None` lets a new one start.
fn reap_held(
    state: &mut State,
    daemon_id: &str,
    spec: &TunnelSpec,
    now: Instant,
) -> Option<Ensured> {
    let held = state.held.get_mut(daemon_id)?;
    // `try_wait` is a read: it neither blocks nor signals. `Err` means
    // the handle itself is unusable, which is as good as exited.
    if matches!(held.child.try_wait(), Ok(None)) {
        if held.spec == *spec {
            return Some(Ensured::Running);
        }
        // The local port may be the same, so the old `ssh` must be gone
        // before the new one binds it: kill, then reap.
        let child = &mut held.child;
        if let Err(e) = child.kill().and_then(|()| child.wait().map(drop)) {
            tracing::warn!(
                peer = %daemon_id,
                error = %e,
                "could not stop the tunnel of an edited host"
            );
        }
        // What the old ssh said was about the old host.
        state.last_said.remove(daemon_id);
        state.edited(daemon_id);
    } else if let Some(exited) = state.held.remove(daemon_id) {
        record_exit(state, daemon_id, spec, now, exited);
    }
    None
}

/// Start the `ssh` that runs `spec` to the address of `attempt`.
fn spawn_ssh(spec: &TunnelSpec, attempt: Attempt) -> Result<Child> {
    let ssh = ssh_program().context("no ssh program found: install OpenSSH")?;
    let spec = spec.with_key_path(&crate::auth::store_dir()?)?;
    spawn_detached(&attempt_argv(&ssh, &spec, attempt))
}

/// What an ensure found: its answer, [`Tunnels::last_said`] and
/// [`Tunnels::lost`], read after it.
pub(crate) type Ensuring = (Ensured, Option<String>, Option<Lost>);

/// [`Tunnels::ensure_or_wait`] on the process registry, off the reactor.
pub(crate) async fn hold_open(daemon_id: String, spec: TunnelSpec) -> Result<Ensuring> {
    hold(daemon_id, spec, false).await
}

/// [`hold_open`] for an operator who asked to wake the peer
/// ([`Tunnels::wake`]).
pub(crate) async fn wake_open(daemon_id: String, spec: TunnelSpec) -> Result<Ensured> {
    Ok(hold(daemon_id, spec, true).await?.0)
}

async fn hold(daemon_id: String, spec: TunnelSpec, wake: bool) -> Result<Ensuring> {
    let found = tokio::task::spawn_blocking({
        let daemon_id = daemon_id.clone();
        move || {
            let ensured = if wake {
                tunnels().wake(&daemon_id, &spec)?
            } else {
                tunnels().ensure_or_wait(&daemon_id, &spec)?
            };
            let (said, lost) = (tunnels().last_said(&daemon_id), tunnels().lost(&daemon_id));
            anyhow::Ok((ensured, said, lost))
        }
    })
    .await
    .context("the tunnel task did not complete")??;
    if found.0 == Ensured::Started {
        tracing::info!(peer = %daemon_id, "started the tunnel to a peer");
    }
    Ok(found)
}
