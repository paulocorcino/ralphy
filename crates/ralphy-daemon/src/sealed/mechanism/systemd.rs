//! `systemd-creds --user` (ADR-0109 D4 item 4): the store key goes to the program on stdin and
//! comes back on stdout, never in an argument, a variable or a file.

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

use std::process::Command;
use std::time::Duration;

use zeroize::Zeroizing;

use super::child;

const LIMIT: Duration = Duration::from_secs(10);
const CAP: u64 = 64 * 1024;
/// Names the credential, so a credential of another name does not open here. It is part of every
/// store key on disk: it never changes.
const NAME: &str = "--name=ralphy-store-key";
/// The first bytes of a credential of one user that needs the key of the host and a TPM, with no
/// policy and with a signed one: `CRED_AES256_GCM_BY_HOST_AND_TPM2_HMAC_SCOPED` and
/// `..._WITH_PK_SCOPED` of `src/shared/creds-util.h` (read in systemd 256 and 258).
const WITH_A_TPM: [u128; 2] = [
    0xef4a_c136_79a9_480e_a7db_6889_7f9f_165d,
    0xadbc_4ca3_efb6_4201_ba88_1b6f_2e40_95ea,
];

pub(super) fn protect(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    ask("encrypt", plain)
}

/// Whether `credential`, which [`protect`] made, opens only with a TPM. Its text is base64, and
/// 24 letters of it hold the 16 bytes that name its keys. One that is not known has no TPM here:
/// the level then says less, and never more.
pub(super) fn used_a_tpm(credential: &[u8]) -> bool {
    let start = credential
        .get(..24)
        .and_then(|start| data_encoding::BASE64.decode(start).ok());
    let keys = start.as_deref().and_then(|start| start.first_chunk());
    keys.is_some_and(|keys| WITH_A_TPM.contains(&u128::from_be_bytes(*keys)))
}

pub(super) fn unprotect(protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    ask("decrypt", protected)
}

fn ask(verb: &str, input: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let (mut command, limit) = program()?;
    command.args([verb, "--user", NAME, "-", "-"]);
    let said = child::run(command, Some(input), limit, CAP)?;
    if said.is_empty() {
        return Err("systemd-creds returned no bytes".to_owned());
    }
    Ok(said)
}

/// The command to run and its time limit.
fn program() -> Result<(Command, Duration), String> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake.command().map(|command| (command, fake.limit));
    }
    child::system_program("systemd-creds").map(|path| (Command::new(path), LIMIT))
}
