//! The `ssh` of a tunnel: which program it is, its arguments and its start.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Child;

use anyhow::{Context, Result};

use super::by_name::{spec_by_name, Attempt};
use super::peer_key::{SignIn, Ticket};
use super::TunnelSpec;
use crate::peer::askpass::sign_in_options;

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
    ];
    argv.extend(sign_in_options(spec.uses_peer_key));
    argv.extend(
        [
            "-o",
            "ConnectTimeout=15",
            "-o",
            "ExitOnForwardFailure=yes",
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=3",
        ]
        .map(str::to_owned),
    );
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
/// is why the tunnel closed, see `watch_stderr`), a hidden console on
/// Windows, its own process group on Unix (so a Ctrl+C to a foreground daemon
/// does not reach it), and `env` over its own environment. The `Child` is kept
/// only for `try_wait`; dropping it never kills.
fn spawn_detached(argv: &[String], env: &[(String, String)]) -> Result<Child> {
    use std::process::{Command, Stdio};

    let Some((program, rest)) = argv.split_first() else {
        anyhow::bail!("cannot spawn an empty tunnel argv");
    };
    let mut cmd = Command::new(program);
    cmd.args(rest)
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    ralphy_proc_util::no_window(&mut cmd);
    ralphy_proc_util::own_process_group(&mut cmd);
    crate::child_env::remove_secrets(&mut cmd);
    cmd.spawn()
        .with_context(|| format!("starting the tunnel `{}`", argv.join(" ")))
}

/// An `ssh` that was started, and the ticket it signs in with.
pub(super) struct Spawned {
    pub(super) child: Child,
    pub(super) ticket: Option<Ticket>,
}

/// Start the `ssh` that signs in as `sign_in` says, to the address of `attempt`.
pub(super) fn spawn_ssh(sign_in: SignIn, attempt: Attempt) -> Result<Spawned> {
    let ssh = ssh_program().context("no ssh program found: install OpenSSH")?;
    let argv = attempt_argv(&ssh, &sign_in.spec, attempt);
    Ok(Spawned {
        child: spawn_detached(&argv, &sign_in.env)?,
        ticket: sign_in.ticket,
    })
}
