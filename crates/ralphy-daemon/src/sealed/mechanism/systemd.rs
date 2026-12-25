//! `systemd-creds --user` (ADR-0109 D4 item 4): the store key goes to the program on stdin and
//! comes back on stdout, never in an argument, a variable or a file.

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use zeroize::Zeroizing;

use super::child;

const LIMIT: Duration = Duration::from_secs(10);
const CAP: u64 = 64 * 1024;
/// Names the credential, so a credential of another name does not open here. It is part of every
/// store key on disk: it never changes.
const NAME: &str = "--name=ralphy-store-key";
/// Where the program is. A folder of the `PATH` can be one that the user writes.
const PROGRAMS: [&str; 2] = ["/usr/bin/systemd-creds", "/bin/systemd-creds"];

pub(super) fn protect(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    ask("encrypt", plain)
}

/// [`protect`], on a computer where the credential is tied to a TPM.
pub(super) fn protect_with_tpm(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    if !has_tpm() {
        return Err("this computer has no TPM that the system can use".to_owned());
    }
    protect(plain)
}

pub(super) fn unprotect(protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    ask("decrypt", protected)
}

fn ask(verb: &str, input: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let (mut command, limit) = program()?;
    command.args(["--user", NAME, verb, "-", "-"]);
    let said = child::run(command, Some(input), limit, CAP)?;
    if said.is_empty() {
        return Err("systemd-creds returned no bytes".to_owned());
    }
    Ok(said)
}

/// Whether the system has a TPM for credentials. It is read once, when the store key is made.
fn has_tpm() -> bool {
    let (mut command, limit) = match program() {
        Ok(found) => found,
        Err(reason) => {
            tracing::debug!("asking for a TPM: {reason}");
            return false;
        }
    };
    command.arg("has-tpm2");
    match child::output_of(command, limit, CAP) {
        Ok(said) => tpm_in(&said),
        Err(reason) => {
            tracing::debug!("no TPM for credentials: {reason}");
            false
        }
    }
}

/// The answer of `systemd-creds has-tpm2`: its first line is `yes` for a TPM that works fully.
fn tpm_in(said: &[u8]) -> bool {
    said.split(|byte| *byte == b'\n')
        .next()
        .is_some_and(|line| line.trim_ascii() == b"yes")
}

/// The command to run and its time limit.
fn program() -> Result<(Command, Duration), String> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake.command().map(|command| (command, fake.limit));
    }
    PROGRAMS
        .iter()
        .map(Path::new)
        .find(|path| path.is_file())
        .map(|path| (Command::new(path), LIMIT))
        .ok_or_else(|| "systemd-creds is not on this system".to_owned())
}
