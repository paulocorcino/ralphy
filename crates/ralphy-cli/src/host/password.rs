//! Password sign-in (ADR-0067 §3): the operator's password is used once, to add
//! this computer's peer key on a host that refuses every key, then dropped.
//! `ssh` gets the password through askpass (`ralphy_daemon::peer::askpass`), so
//! it never appears in an argv, an environment variable or a file.

use std::io::Read;

use anyhow::{bail, Context, Result};
use ralphy_daemon::peer::key::key_body;
use zeroize::Zeroizing;

use super::pair::os_of;
use super::shell::{render, HostOp, HostOs};
use super::ssh::{classify, ssh_error, HostOutput, HostShell, SshFailure};

/// The operator's password. It is erased from memory when dropped and is never
/// printed by `Debug`.
pub(crate) struct Password(Zeroizing<String>);

impl Password {
    /// Read the password from `input` to its end. One final line break is not
    /// part of it.
    pub(crate) fn read(mut input: impl Read) -> Result<Password> {
        let mut text = Zeroizing::new(String::new());
        input
            .read_to_string(&mut text)
            .context("reading the password from standard input")?;
        let len = text
            .strip_suffix("\r\n")
            .or_else(|| text.strip_suffix('\n'))
            .map_or(text.len(), str::len);
        text.truncate(len);
        if text.is_empty() {
            bail!("the password on standard input is empty");
        }
        Ok(Password(text))
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(<hidden>)")
    }
}

/// Sign in to `dest` with the operator's password and add `public_line`, this
/// computer's peer key, to the host's keys file. Every command is its own
/// sign-in, and the host key must already be known, as for a key.
pub(crate) fn add_peer_key(
    shell: &mut impl HostShell,
    dest: &str,
    public_line: &str,
) -> Result<()> {
    let body = key_body(public_line)
        .with_context(|| format!("the peer key line {public_line:?} has no key"))?;
    let mut run = |command: &str, stdin: &[u8]| -> Result<HostOutput> {
        let out = shell.run_with_password(command, stdin)?;
        match classify(&out) {
            None => Ok(out),
            Some(SshFailure::AuthRefused) => Err(ssh_error(
                SshFailure::PasswordRefused,
                format!("the host {dest} refused the password"),
            )),
            Some(kind) => Err(ssh_error(
                kind,
                format!("the connection to {dest} failed: {}", out.stderr.trim()),
            )),
        }
    };
    let uname = run(&render(None, &HostOp::Uname)?, b"")?;
    let os = os_of(dest, &uname, || {
        run(&render(None, &HostOp::WindowsVer)?, b"")
    })?;
    let admin = os == HostOs::Windows
        && run(&render(Some(os), &HostOp::Probe)?, b"")?
            .stdout
            .contains("S-1-5-32-544");
    let line = format!("{}\n", public_line.trim());
    let op = HostOp::AppendKey {
        admin,
        bytes: line.len(),
        unless: Some(body.to_owned()),
    };
    let added = run(&render(Some(os), &op)?, line.as_bytes())?;
    if !added.ok() {
        bail!(
            "adding this computer's key on {dest} failed: {}",
            added.stderr.trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
