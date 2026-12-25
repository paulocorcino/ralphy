//! The runs of `ssh-keygen` that make the peer key. The passphrase goes through
//! askpass, never through `-N`, which every process of the computer can read.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use super::{exists, key_body, read_header, sealed, Passphrase};
use crate::peer::askpass::{self, Rule};
use crate::peer::tunnel::ssh_program;

/// How long `ralphy host add` waits for one `ssh-keygen`.
const FLOW_LIMIT: Duration = Duration::from_secs(60);

/// How long the start of the daemon waits for all its `ssh-keygen` together. It
/// answers nobody before that, and `ralphy daemon restart` gives it 10 s.
const START_LIMIT: Duration = Duration::from_secs(5);

/// The key that a generator makes: the file to write, and the passphrase that
/// must encrypt it.
#[derive(Debug, Clone, Copy)]
pub struct NewKey<'a> {
    pub path: &'a Path,
    pub passphrase: &'a Passphrase,
}

/// The `ssh-keygen` next to `ssh`, else the first one on `PATH`.
pub fn ssh_keygen(ssh: &Path) -> Option<PathBuf> {
    let name = match ssh.extension() {
        Some(ext) => format!("ssh-keygen.{}", ext.to_string_lossy()),
        None => "ssh-keygen".to_owned(),
    };
    Some(ssh.with_file_name(name))
        .filter(|p| p.is_file())
        .or_else(|| {
            ralphy_proc_util::find_program(
                "ssh-keygen",
                std::env::var_os("PATH"),
                std::env::var_os("PATHEXT"),
            )
        })
}

/// The arguments that make `ssh-keygen` write an ed25519 key at `path`. With no
/// `-N`, it asks for the passphrase.
fn keygen_args(comment: &str, path: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-q", "-t", "ed25519", "-C", comment, "-f"]
        .into_iter()
        .map(OsString::from)
        .collect();
    args.push(path.into());
    args
}

/// Make `key` with the `ssh-keygen` found next to `ssh`, and open it once. A file
/// that an earlier run made is only opened.
pub fn generate_peer_key(ssh: &Path, comment: &str, key: &NewKey<'_>) -> Result<()> {
    if !exists(key.path)? {
        let args = keygen_args(comment, key.path);
        let rule = Rule::new_key(key.path);
        keygen(ssh, &args, (rule, key), Instant::now() + FLOW_LIMIT)?;
    }
    prove_it_opens(ssh, key, Instant::now() + FLOW_LIMIT)
}

/// Encrypt the key file of `key`, which has no passphrase, with the `ssh-keygen`
/// of this computer, and open it once. It changes the file in place, so the file
/// is a copy.
pub(crate) fn add_passphrase(key: &NewKey<'_>) -> Result<()> {
    let until = Instant::now() + START_LIMIT;
    let ssh = ssh_program().context("no ssh program found: install OpenSSH")?;
    let mut args = ["-q", "-p", "-f"].map(OsString::from).to_vec();
    args.push(key.path.into());
    keygen(&ssh, &args, (Rule::first_passphrase(), key), until)?;
    prove_it_opens(&ssh, key, until)
}

/// Fails unless the passphrase of `key` opens its file: the pointer moves to it,
/// and then nothing else has this key.
fn prove_it_opens(ssh: &Path, key: &NewKey<'_>, until: Instant) -> Result<()> {
    let closed = "the new SSH key of Ralphy did not open with its passphrase";
    let mut args = ["-y", "-f"].map(OsString::from).to_vec();
    args.push(key.path.into());
    let out = keygen(ssh, &args, (Rule::open_key(key.path), key), until).context(closed)?;
    let header = read_header(&sealed::read_plain(key.path)?).context(closed)?;
    let line = String::from_utf8_lossy(&out.stdout);
    ensure!(
        key_body(&line) == Some(header.public_body.as_str()),
        "{closed}: ssh-keygen shows another public half"
    );
    Ok(())
}

/// Run `ssh-keygen` with `args`, until `until`; it gets the passphrase of `key`
/// for the prompts of `rule`.
fn keygen(
    ssh: &Path,
    args: &[OsString],
    (rule, key): (Rule, &NewKey<'_>),
    until: Instant,
) -> Result<Output> {
    let program = ssh_keygen(ssh).context("no ssh-keygen program found: install OpenSSH")?;
    let (out, unanswered) = askpass::serve_with(key.passphrase.expose(), rule, |env| {
        run(&program, args, env, until)
    })?;
    match unanswered {
        Some(prompt) if prompt.starts_with("Enter old passphrase") => {
            bail!("the key already has a passphrase, which Ralphy does not know")
        }
        Some(prompt) => bail!("ssh-keygen asked a question that Ralphy does not answer: {prompt}"),
        None => {}
    }
    if !out.status.success() {
        bail!(
            "ssh-keygen failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out)
}

fn run(
    program: &Path,
    args: &[OsString],
    env: &[(String, String)],
    until: Instant,
) -> Result<Output> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    ralphy_proc_util::no_window(&mut cmd);
    crate::child_env::remove_secrets(&mut cmd);
    output_within(cmd, env, until.saturating_duration_since(Instant::now()))
}

/// How `cmd`, started with the askpass environment `env`, ended, and what it
/// said. It is stopped after `limit`.
fn output_within(mut cmd: Command, env: &[(String, String)], limit: Duration) -> Result<Output> {
    let until = Instant::now() + limit;
    let program = PathBuf::from(cmd.get_program());
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, _session) = askpass::spawn_waited(&mut cmd, env)
        .with_context(|| format!("starting {}", program.display()))?;
    let stdout = read_on_a_thread(child.stdout.take().context("the child has no stdout")?);
    let stderr = read_on_a_thread(child.stderr.take().context("the child has no stderr")?);
    let left = || until.saturating_duration_since(Instant::now());
    let (Ok(stdout), Ok(stderr)) = (stdout.recv_timeout(left()), stderr.recv_timeout(left()))
    else {
        ralphy_proc_util::kill_tree(&mut child);
        bail!("{} did not end in {limit:?}", program.display());
    };
    Ok(Output {
        status: child.wait().context("waiting for a program")?,
        stdout: stdout.context("reading the output of a program")?,
        stderr: stderr.context("reading what a program said")?,
    })
}

/// All that `pipe` gives until its end.
fn read_on_a_thread(mut pipe: impl Read + Send + 'static) -> Receiver<std::io::Result<Vec<u8>>> {
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let read = pipe.read_to_end(&mut text).map(|_| text);
        if said.send(read).is_err() {
            tracing::debug!("the output came after the limit");
        }
    });
    heard
}

/// The peer key generator for a flow that signs in with `ssh`.
pub fn peer_keygen(ssh: PathBuf, comment: String) -> impl FnOnce(&NewKey<'_>) -> Result<()> {
    move |key| generate_peer_key(&ssh, &comment, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keygen_argv_is_ed25519_with_no_passphrase_option() {
        let args = keygen_args("ralphy-peer@anvil", Path::new("k"));
        let args: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
        assert_eq!(
            args,
            ["-q", "-t", "ed25519", "-C", "ralphy-peer@anvil", "-f", "k"]
        );
    }

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let list = || {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.arg("--list");
            cmd
        };
        let why = output_within(list(), &[], Duration::ZERO).unwrap_err();
        assert!(why.to_string().contains("did not end in"), "{why}");
        assert!(output_within(list(), &[], FLOW_LIMIT)
            .unwrap()
            .status
            .success());
    }

    #[test]
    fn the_keygen_beside_ssh_wins() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let ssh = dir.path().join("ssh");
        let beside = dir.path().join("ssh-keygen");
        std::fs::write(&beside, "").expect("a fake keygen");
        assert_eq!(ssh_keygen(&ssh), Some(beside));
    }
}
