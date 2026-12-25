//! The runs of `ssh-keygen` that make the peer key. The passphrase goes through
//! askpass, never through `-N`, which every process of the computer can read.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{bail, Context, Result};

use super::Passphrase;
use crate::peer::askpass::{self, Rule};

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

/// Make `key` with the `ssh-keygen` found next to `ssh`.
pub fn generate_peer_key(ssh: &Path, comment: &str, key: &NewKey<'_>) -> Result<()> {
    let program = ssh_keygen(ssh).context("no ssh-keygen program found: install OpenSSH")?;
    let args = keygen_args(comment, key.path);
    let (out, unanswered) =
        askpass::serve_with(key.passphrase.expose(), Rule::new_key(key.path), |env| {
            run(&program, &args, env)
        })?;
    if !out.status.success() {
        bail!(
            "ssh-keygen failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    if let Some(prompt) = unanswered {
        bail!("ssh-keygen asked a question that Ralphy does not answer: {prompt}");
    }
    Ok(())
}

fn run(program: &Path, args: &[OsString], env: &[(String, String)]) -> Result<Output> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null());
    cmd.envs(env.iter().map(|(name, value)| (name, value)));
    ralphy_proc_util::no_window(&mut cmd);
    crate::child_env::remove_secrets(&mut cmd);
    cmd.output()
        .with_context(|| format!("starting {}", program.display()))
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
    fn the_keygen_beside_ssh_wins() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let ssh = dir.path().join("ssh");
        let beside = dir.path().join("ssh-keygen");
        std::fs::write(&beside, "").expect("a fake keygen");
        assert_eq!(ssh_keygen(&ssh), Some(beside));
    }
}
