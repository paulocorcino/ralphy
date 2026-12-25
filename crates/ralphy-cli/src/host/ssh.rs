//! The SSH seam: every host command goes through [`HostShell`], so tests replace
//! the real `ssh` with a fake and no automatic test signs in anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{Context, Result};
use ralphy_daemon::peer::askpass::{
    serve_peer_key, sign_in_options, spawn_waited, Asked, KeyRefused,
};
use ralphy_daemon::peer::key::{current_key, current_key_path, is_peer_key, PeerKey};

use super::password::Password;

/// What one host command returned. `code` is `None` when `ssh` was killed by a
/// signal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct HostOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl HostOutput {
    pub(crate) fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

pub(crate) trait HostShell {
    /// Run `command` on the host, feeding it `stdin`. `identity` is a key file
    /// to sign in with instead of the operator's SSH config or agent.
    fn run(&mut self, identity: Option<&Path>, command: &str, stdin: &[u8]) -> Result<HostOutput>;

    /// Run `command` signed in with `key`, a generation of the peer key that can be
    /// another one than the key in use. It proves that the host accepts this key.
    fn run_with_key(&mut self, key: &PeerKey, command: &str) -> Result<HostOutput>;

    /// Whether the host accepts the key of `public_line`. It needs no private half, and
    /// signs in with nothing of this key.
    fn accepts(&mut self, public_line: &str) -> Result<bool>;

    /// Whether the operator gave a password for this flow.
    fn has_password(&self) -> bool;

    /// Run `command` signed in with the operator's password instead of a key.
    /// A prompt other than the password's is an [`SshFailure::Prompt`] error.
    fn run_with_password(&mut self, command: &str, stdin: &[u8]) -> Result<HostOutput>;

    /// Give every later `ssh` these `-o` options: the options of the attempt
    /// by name, or none for the saved destination.
    fn set_options(&mut self, options: Vec<String>);

    /// Connect with `options`, offer no sign-in method and run nothing. The
    /// answer says whether the host key matched.
    fn knock(&mut self, options: &[String]) -> Result<HostOutput>;

    /// The address and port `ssh` connects to for the destination, after its
    /// config. Nothing connects.
    fn resolve(&mut self) -> Result<(String, u16)>;
}

/// The key file an `ssh` signs in with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyFile<'a> {
    /// One that the operator chose. `ssh` asks nothing.
    Operator(&'a Path),
    /// The peer key. `ssh` asks for its passphrase.
    Peer(&'a Path),
}

/// The `ssh` argv for one command. It has the sign-in options of the tunnel, so
/// a sign-in that works here also works there with no person present;
/// `StrictHostKeyChecking=yes` refuses a host whose key is not known yet.
pub(crate) fn ssh_argv(
    ssh: &Path,
    destination: &str,
    key: Option<KeyFile<'_>>,
    command: &str,
) -> Vec<String> {
    let mut argv = vec![ssh.display().to_string()];
    let with_peer_key = matches!(key, Some(KeyFile::Peer(_)));
    argv.extend(sign_in_options(ssh, with_peer_key));
    for opt in [
        "ConnectTimeout=15",
        "ServerAliveInterval=15",
        "ServerAliveCountMax=3",
    ] {
        argv.push("-o".to_owned());
        argv.push(opt.to_owned());
    }
    if let Some(KeyFile::Operator(path) | KeyFile::Peer(path)) = key {
        argv.push("-i".to_owned());
        argv.push(path.display().to_string());
    }
    if let Some(KeyFile::Operator(_)) = key {
        argv.push("-o".to_owned());
        argv.push("IdentitiesOnly=yes".to_owned());
    }
    argv.push("--".to_owned());
    argv.push(destination.to_owned());
    argv.push(command.to_owned());
    argv
}

fn peer_key_argv(ssh: &Path, destination: &str, key: &Path, command: &str) -> Vec<String> {
    ssh_argv(ssh, destination, Some(KeyFile::Peer(key)), command)
}

/// The options of an `ssh` that signs in by itself. A shared connection of the operator's
/// config can be open with another key, and `ssh` would use it with no sign-in; the agent
/// gives a key with no question.
const ALONE: [&str; 6] = [
    "-o",
    "ControlMaster=no",
    "-o",
    "ControlPath=none",
    "-o",
    "IdentityAgent=none",
];

/// The `ssh` argv that proves that the host accepts the peer key `key`.
pub(crate) fn proof_argv(ssh: &Path, destination: &str, key: &Path, command: &str) -> Vec<String> {
    with_options(
        peer_key_argv(ssh, destination, key, command),
        &ALONE.map(str::to_owned),
    )
}

/// The `ssh` argv that offers the public half `public` and says what the host answers.
fn offer_argv(ssh: &Path, destination: &str, public: &Path) -> Vec<String> {
    let says = [
        "-o",
        "PreferredAuthentications=publickey",
        "-o",
        "LogLevel=DEBUG1",
    ];
    let options: Vec<_> = ALONE.iter().chain(&says).map(|&o| o.to_owned()).collect();
    let key = Some(KeyFile::Operator(public));
    with_options(ssh_argv(ssh, destination, key, "exit"), &options)
}

/// The name of the file that [`offer_argv`] offers. Its log shows a path with each `\` of
/// Windows twice, so only the name says which key a line is about.
const OFFERED: &str = "ralphy-replaced-key.pub";

/// What the host answered in `said`, the log of an [`offer_argv`]; `None` with no answer.
/// `ssh` offers the keys of the operator's config after ours (measured 2026-12-25 with
/// OpenSSH 8.9 and `OpenSSH_for_Windows_9.5p2`).
fn answer_to_offer(said: &str) -> Option<bool> {
    said.lines()
        .skip_while(|line| !(line.contains("Offering public key: ") && line.contains(OFFERED)))
        .skip(1)
        .take_while(|line| !line.contains("Offering public key: "))
        .find_map(|line| {
            let accepts = line.contains("Server accepts key");
            let answers = accepts || line.contains("Authentications that can continue");
            answers.then_some(accepts)
        })
}

/// Fails unless `ssh` signed in with the peer key that `asked` is about. `ssh` can sign in
/// with a key of the operator's config when the host refuses this one. It asks for the
/// passphrase only after the host accepted the public half.
fn ensure_the_key_signed_in(dest: &str, asked: &Asked, out: &HostOutput) -> Result<()> {
    if classify(out).is_some() || asked.answered {
        return Ok(());
    }
    let why = format!(
        "{dest} does not accept the new SSH key: another key signed in. The host can read its \
         keys from another file"
    );
    Err(ssh_error(SshFailure::AuthRefused, why))
}

/// `argv` with `options` before its `--`.
fn with_options(mut argv: Vec<String>, options: &[String]) -> Vec<String> {
    let at = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
    argv.splice(at..at, options.iter().cloned());
    argv
}

/// The `ssh` argv that tests the host key with `options` and signs in to
/// nothing: the server refuses the empty sign-in after the key matched.
pub(crate) fn knock_argv(ssh: &Path, destination: &str, options: &[String]) -> Vec<String> {
    let mut options = options.to_vec();
    options.extend(["-o".to_owned(), "PreferredAuthentications=none".to_owned()]);
    with_options(ssh_argv(ssh, destination, None, "exit"), &options)
}

/// The `ssh` argv for one command signed in with a password. `BatchMode` is
/// off, because it also turns off askpass; keys are off, so the password is
/// what signs in; one prompt only, so a wrong password costs one attempt.
pub(crate) fn ssh_password_argv(ssh: &Path, destination: &str, command: &str) -> Vec<String> {
    let mut argv = vec![ssh.display().to_string()];
    for opt in [
        "StrictHostKeyChecking=yes",
        "ConnectTimeout=15",
        "ServerAliveInterval=15",
        "ServerAliveCountMax=3",
        "PubkeyAuthentication=no",
        "GSSAPIAuthentication=no",
        "PreferredAuthentications=keyboard-interactive,password",
        "NumberOfPasswordPrompts=1",
    ] {
        argv.push("-o".to_owned());
        argv.push(opt.to_owned());
    }
    argv.push("--".to_owned());
    argv.push(destination.to_owned());
    argv.push(command.to_owned());
    argv
}

/// The system `ssh`.
pub(crate) struct Ssh {
    program: PathBuf,
    destination: String,
    password: Option<Password>,
    options: Vec<String>,
    /// When an `ssh` that still runs is ended.
    until: Option<Instant>,
    /// The peer key, opened at its first use: a flow runs many commands.
    peer_key: Option<PeerKey>,
}

impl Ssh {
    pub(crate) fn new(destination: &str) -> Result<Ssh> {
        let program = ralphy_daemon::peer::tunnel::ssh_program()
            .context("no ssh program found: install OpenSSH")?;
        Ok(Ssh {
            program,
            destination: destination.to_owned(),
            password: None,
            options: Vec::new(),
            until: None,
            peer_key: None,
        })
    }

    pub(crate) fn until(mut self, until: Instant) -> Ssh {
        self.until = Some(until);
        self
    }

    pub(crate) fn with_password(mut self, password: Option<Password>) -> Ssh {
        self.password = password;
        self
    }

    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    /// Run `command` signed in with the peer key of `store`. A start of the daemon
    /// can replace the key file between two commands of a flow.
    fn run_with_peer_key(
        &mut self,
        store: &Path,
        command: &str,
        stdin: &[u8],
    ) -> Result<HostOutput> {
        let in_use = current_key_path(store)?;
        let key = match self.peer_key.take() {
            Some(key) if in_use.as_ref() == Some(&key.path) => key,
            _ => open_peer_key(store)?,
        };
        let argv = peer_key_argv(&self.program, &self.destination, &key.path, command);
        let done = self.sign_in(&key, &with_options(argv, &self.options), stdin);
        self.peer_key = Some(key);
        Ok(done?.0)
    }

    /// Run `argv`, an `ssh` that asks for the passphrase of `key`.
    fn sign_in(&self, key: &PeerKey, argv: &[String], stdin: &[u8]) -> Result<(HostOutput, Asked)> {
        let (out, asked) = serve_peer_key(key, |env| self.spawn(argv, env, stdin))?;
        if let Some(why) = refused_key(&key.path, &asked, &out) {
            let why = format!("could not sign in to {}: {why}", self.destination);
            return Err(ssh_error(SshFailure::Other, why));
        }
        Ok((out, asked))
    }
}

/// The peer key in use of `store`, open.
pub(crate) fn open_peer_key(store: &Path) -> Result<PeerKey> {
    current_key(store)?.context("this computer has no SSH key of Ralphy: add the host again")
}

/// Why `ssh` could not use the peer key, when `ssh` itself failed.
fn refused_key(path: &Path, asked: &Asked, out: &HostOutput) -> Option<KeyRefused> {
    classify(out)?;
    KeyRefused::find(path, asked, &out.stderr)
}

impl HostShell for Ssh {
    fn run(&mut self, identity: Option<&Path>, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        if let Some(path) = identity {
            let store = ralphy_daemon::auth::store_dir()?;
            // The file of any generation means the key in use.
            if is_peer_key(&store, path) {
                return self.run_with_peer_key(&store, command, stdin);
            }
        }
        let key = identity.map(KeyFile::Operator);
        let argv = ssh_argv(&self.program, &self.destination, key, command);
        self.spawn(&with_options(argv, &self.options), &[], stdin)
    }

    fn run_with_key(&mut self, key: &PeerKey, command: &str) -> Result<HostOutput> {
        let argv = proof_argv(&self.program, &self.destination, &key.path, command);
        let (out, asked) = self.sign_in(key, &with_options(argv, &self.options), b"")?;
        ensure_the_key_signed_in(&self.destination, &asked, &out)?;
        Ok(out)
    }

    fn accepts(&mut self, public_line: &str) -> Result<bool> {
        let folder = tempfile::tempdir().context("making a folder for a public key")?;
        let public = folder.path().join(OFFERED);
        std::fs::write(&public, format!("{public_line}\n")).context("writing a public key")?;
        let argv = offer_argv(&self.program, &self.destination, &public);
        let out = self.spawn(&with_options(argv, &self.options), &[], b"")?;
        answer_to_offer(&out.stderr).with_context(|| {
            format!(
                "{} did not say whether it accepts the old SSH key",
                self.destination
            )
        })
    }

    fn has_password(&self) -> bool {
        self.password.is_some()
    }

    fn run_with_password(&mut self, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        let pw = self.password.as_ref().context("no password was given")?;
        let argv = ssh_password_argv(&self.program, &self.destination, command);
        let argv = with_options(argv, &self.options);
        let (out, unhandled) =
            ralphy_daemon::peer::askpass::serve(pw.expose(), |env| self.spawn(&argv, env, stdin))?;
        if let Some(prompt) = unhandled {
            return Err(ssh_error(
                SshFailure::Prompt,
                format!(
                    "the host {} asked {prompt:?}, and the password is the only answer \
                     Ralphy gives",
                    self.destination
                ),
            ));
        }
        Ok(out)
    }

    fn set_options(&mut self, options: Vec<String>) {
        self.options = options;
    }

    fn knock(&mut self, options: &[String]) -> Result<HostOutput> {
        self.spawn(
            &knock_argv(&self.program, &self.destination, options),
            &[],
            b"",
        )
    }

    fn resolve(&mut self) -> Result<(String, u16)> {
        let found = super::aliases::resolve(&self.program, &self.destination)?;
        Ok((found.hostname, found.port))
    }
}

impl Ssh {
    /// Run `ssh` with `argv` and the askpass environment `env`, feeding it `stdin`.
    fn spawn(&self, argv: &[String], env: &[(String, String)], stdin: &[u8]) -> Result<HostOutput> {
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        ralphy_proc_util::no_window(&mut cmd);
        let (mut child, _session) = spawn_waited(&mut cmd, env)
            .with_context(|| format!("starting {}", self.program.display()))?;
        let mut input = child.stdin.take().context("ssh has no stdin pipe")?;
        let bytes = stdin.to_vec();
        // A separate writer, so a host that answers before it reads all of its
        // input cannot fill the output pipe and block both sides.
        let writer = std::thread::spawn(move || input.write_all(&bytes));
        let out = ralphy_proc_util::output_until(child, self.until)
            .with_context(|| format!("waiting for ssh {}", self.destination))?
            .with_context(|| format!("{} took too long", self.destination))?;
        match writer.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
            Ok(Err(e)) => return Err(e).context("sending input to the host"),
            Err(_) => anyhow::bail!("the thread sending input to the host panicked"),
        }
        Ok(HostOutput {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// Why `ssh` itself failed, as opposed to the remote command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SshFailure {
    HostKeyUnknown,
    HostKeyChanged,
    AuthRefused,
    /// The host refused the operator's password.
    PasswordRefused,
    /// The host asked something other than the password.
    Prompt,
    Unreachable,
    Other,
}

impl SshFailure {
    /// The `kind` of a `failed` progress event.
    pub(crate) fn key(self) -> &'static str {
        match self {
            SshFailure::HostKeyUnknown => "host_key_unknown",
            SshFailure::HostKeyChanged => "host_key_changed",
            SshFailure::AuthRefused => "auth_refused",
            SshFailure::PasswordRefused => "password_refused",
            SshFailure::Prompt => "prompt",
            SshFailure::Unreachable => "unreachable",
            SshFailure::Other => "other",
        }
    }
}

/// A classified connection failure, so a caller can tell an unreachable host
/// from a refused key without reading the message.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub(crate) struct SshError {
    pub kind: SshFailure,
    pub message: String,
    /// The peer key's public line, when the fix is to add it on the host.
    pub key_line: Option<String>,
}

pub(crate) fn ssh_error(kind: SshFailure, message: String) -> anyhow::Error {
    SshError {
        kind,
        message,
        key_line: None,
    }
    .into()
}

/// `ssh` exits 255 on its own errors; any other code is the remote command's,
/// so its stderr says nothing about the connection.
pub(crate) fn classify(out: &HostOutput) -> Option<SshFailure> {
    if out.code != Some(255) {
        return None;
    }
    let err = &out.stderr;
    let has = |needle: &str| err.contains(needle);
    Some(if has("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        SshFailure::HostKeyChanged
    } else if has("Host key verification failed") || has("host key is known") {
        SshFailure::HostKeyUnknown
    } else if has("Permission denied") {
        SshFailure::AuthRefused
    } else if has("Connection refused")
        || has("timed out")
        || has("Could not resolve hostname")
        || has("No route to host")
    {
        SshFailure::Unreachable
    } else {
        SshFailure::Other
    })
}

#[cfg(test)]
pub(crate) mod tests;
