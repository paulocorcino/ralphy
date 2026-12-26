//! `systemd-creds --user` (ADR-0109 D4 item 4): the store key goes to the program on stdin and
//! comes back on stdout, never in an argument, a variable or a file.

#[cfg(test)]
pub(super) mod fake;
#[cfg(test)]
mod tests;

use std::process::Command;
use std::time::Duration;

use zeroize::Zeroizing;

use super::{bound, child};

const LIMIT: Duration = Duration::from_secs(10);
const CAP: u64 = 64 * 1024;
/// Names the credential, so a credential of another name does not open here. It is part of every
/// store key on disk: it never changes.
const NAME: &str = "--name=ralphy-store-key";
/// The first 16 bytes of a credential name the keys that it needs. These are the three kinds for
/// one user (`src/shared/creds-util.h` of systemd 256 to 259): the key of the host,
const HOST: u128 = 0x55b9_ed1d_3859_4d43_a831_9d2e_bb33_2ac6;
/// that key and a TPM,
const HOST_AND_TPM: u128 = 0xef4a_c136_79a9_480e_a7db_6889_7f9f_165d;
/// and both with a policy that the maker of the kernel image signs.
const HOST_AND_TPM_SIGNED: u128 = 0xadbc_4ca3_efb6_4201_ba88_1b6f_2e40_95ea;

/// Refuses a credential that a later state of this computer does not open.
pub(super) fn protect(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    machine_stays()?;
    let credential = ask("encrypt", plain)?;
    opens_later(&credential)?;
    Ok(credential)
}

/// systemd 256 and 257 tie a credential with a TPM to PCR 7, the Secure Boot state: a firmware
/// update changes it, and nothing opens the credential after that.
fn opens_later(credential: &[u8]) -> Result<(), String> {
    let credential = decoded(credential);
    match kind_of(&credential) {
        Some(HOST) => Ok(()),
        Some(HOST_AND_TPM) => match pcr_mask_of(&credential) {
            Some(0) => Ok(()),
            Some(mask) => Err(format!(
                "its credential opens only while the TPM measures the same start of this computer \
                 (PCR mask {mask:#x}), and a firmware update changes that"
            )),
            None => Err("the TPM policy of its credential cannot be read".to_owned()),
        },
        Some(HOST_AND_TPM_SIGNED) => {
            Err("its credential opens only with a signed kernel image".to_owned())
        }
        Some(_) | None => Err("it made a credential of a kind that is not known".to_owned()),
    }
}

/// Whether `credential`, which [`protect`] made, opens only with a TPM.
pub(super) fn used_a_tpm(credential: &[u8]) -> bool {
    kind_of(&decoded(credential)) == Some(HOST_AND_TPM)
}

/// The bytes of a credential, which is base64 in lines; empty when it is not base64.
fn decoded(credential: &[u8]) -> Vec<u8> {
    let mut text = credential.to_vec();
    text.retain(|byte| !byte.is_ascii_whitespace());
    data_encoding::BASE64.decode(&text).unwrap_or_default()
}

fn kind_of(credential: &[u8]) -> Option<u128> {
    credential.first_chunk().copied().map(u128::from_be_bytes)
}

/// The PCRs that a credential with a TPM is tied to, one bit for each. The header is the kind, 4
/// sizes of 4 bytes (the third is the one of the IV) and the IV, filled to 8 bytes; the header of
/// the TPM starts with the mask. Numbers are little-endian (`encrypted_credential_header` and
/// `tpm2_credential_header` of `src/shared/creds-util.c`, the same in systemd 256 to 259).
fn pcr_mask_of(credential: &[u8]) -> Option<u64> {
    const IV_SIZE: usize = 16 + 4 + 4;
    const IV: usize = 16 + 4 * 4;
    let iv_size = u32::from_le_bytes(*credential.get(IV_SIZE..)?.first_chunk()?);
    let end = IV.checked_add(usize::try_from(iv_size).ok()?)?;
    let mask = credential.get(end.checked_next_multiple_of(8)?..)?;
    mask.first_chunk().copied().map(u64::from_le_bytes)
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

/// systemd puts the machine id into the key of a credential for one user
/// (`mangle_uid_into_key` of `src/shared/creds-util.c`), so another id closes it.
fn machine_stays() -> Result<(), String> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake.machine;
    }
    bound::machine_stays()
}

/// The command to run and its time limit.
fn program() -> Result<(Command, Duration), String> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake.command().map(|command| (command, fake.limit));
    }
    child::system_program("systemd-creds").map(|path| (Command::new(path), LIMIT))
}
