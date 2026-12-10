//! The `.ralphy.vault` file (ADR-0092, amendment 2026-12-10).
//!
//! Layout: the line `RALPHY-VAULT 1\n`; a 4-byte big-endian length; that many bytes of a binary
//! age file to the password (scrypt) that holds the vault's post-quantum identity; then, to the
//! end, a binary age file to that identity that holds the body JSON. The identity lets the
//! daemon rewrite the body without the password; only a password change rewrites the first file.
//! An error names what failed and never carries a password or a value of the body (D14).

use std::str::FromStr;

use age::pq;
use age::secrecy::{ExposeSecret, SecretString};
use age::DecryptError;

use super::body::{Body, BODY_VERSION};

/// The first line of every vault file: the format version and nothing else.
pub(crate) const HEADER: &[u8] = b"RALPHY-VAULT 1\n";
/// The password rule of ADR-0092: a length, no composition rule.
const MIN_PASSWORD_CHARS: usize = 15;
// age calibrates its default scrypt work factor to the speed of the machine at that moment, so a
// vault written on a fast machine could refuse to open on a slow or busy one. These are the
// default and the limit of the reference age implementation (Go).
/// The scrypt work factor (`N = 2^18`) that locks the identity.
const WORK_FACTOR: u8 = 18;
/// The highest scrypt work factor a vault may ask for when it opens.
const MAX_WORK_FACTOR: u8 = 22;

/// Why a vault could not be created, opened or written.
#[derive(Debug, thiserror::Error)]
pub(crate) enum VaultError {
    #[error("the password has fewer than 15 characters")]
    PasswordTooShort,
    #[error("wrong password")]
    WrongPassword,
    #[error("the file is not a vault this version of Ralphy can read")]
    NotAVault,
    #[error("the vault file is damaged: {0}")]
    Damaged(&'static str),
    #[error("the vault file is damaged: {part} cannot be decrypted")]
    Undecryptable {
        part: &'static str,
        #[source]
        source: DecryptError,
    },
    #[error("the vault body is not valid at line {line}, column {column}")]
    BodyNotValid { line: usize, column: usize },
    #[error("the vault was written by a newer version of Ralphy (body version {0})")]
    NewerBody(u32),
    #[error("could not encrypt the vault")]
    Encrypt(#[source] age::EncryptError),
}

/// A new vault: the file bytes, and the identity the key store keeps while it is open.
pub(crate) struct Created {
    pub(crate) bytes: Vec<u8>,
    pub(crate) identity: pq::Identity,
}

/// A vault opened with its password.
pub(crate) struct Opened {
    pub(crate) identity: pq::Identity,
    pub(crate) body: Body,
}

impl std::fmt::Debug for Created {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Created")
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Opened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opened").finish_non_exhaustive()
    }
}

/// Refuses a password shorter than the rule.
pub(crate) fn check_password(password: &str) -> Result<(), VaultError> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(VaultError::PasswordTooShort);
    }
    Ok(())
}

/// Makes a new vault file with a new identity, locked by `password`, holding `body`.
pub(crate) fn create(password: &str, body: &Body) -> Result<Created, VaultError> {
    check_password(password)?;
    let identity = pq::Identity::generate();
    let lock = lock_identity(&identity, password)?;
    let bytes = assemble(&lock, &seal_body(&identity, body)?);
    Ok(Created { bytes, identity })
}

/// Opens a vault file with its password.
pub(crate) fn open(bytes: &[u8], password: &str) -> Result<Opened, VaultError> {
    let (lock, sealed) = split(bytes)?;
    let identity = unlock_identity(lock, password)?;
    let body = unseal_body(sealed, &identity)?;
    Ok(Opened { identity, body })
}

/// Reads the body with the identity the key store keeps.
pub(crate) fn read_body(bytes: &[u8], identity: &pq::Identity) -> Result<Body, VaultError> {
    let (_, sealed) = split(bytes)?;
    unseal_body(sealed, identity)
}

/// Replaces the body of a vault file; the locked identity stays as it is.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the entry verbs of the next slice write the body")
)]
pub(crate) fn write_body(
    bytes: &[u8],
    identity: &pq::Identity,
    body: &Body,
) -> Result<Vec<u8>, VaultError> {
    let (lock, _) = split(bytes)?;
    Ok(assemble(lock, &seal_body(identity, body)?))
}

/// Locks the identity with `new` instead of `old`; the body bytes stay as they are.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the password change verb of a later slice calls it"
    )
)]
pub(crate) fn change_password(bytes: &[u8], old: &str, new: &str) -> Result<Vec<u8>, VaultError> {
    check_password(new)?;
    let (lock, sealed) = split(bytes)?;
    let identity = unlock_identity(lock, old)?;
    Ok(assemble(&lock_identity(&identity, new)?, sealed))
}

fn assemble(lock: &[u8], sealed: &[u8]) -> Vec<u8> {
    let len = u32::try_from(lock.len()).expect("a locked identity is a few hundred bytes");
    let mut bytes = Vec::with_capacity(HEADER.len() + 4 + lock.len() + sealed.len());
    bytes.extend_from_slice(HEADER);
    bytes.extend_from_slice(&len.to_be_bytes());
    bytes.extend_from_slice(lock);
    bytes.extend_from_slice(sealed);
    bytes
}

fn split(bytes: &[u8]) -> Result<(&[u8], &[u8]), VaultError> {
    let rest = bytes.strip_prefix(HEADER).ok_or(VaultError::NotAVault)?;
    let (len, rest) = rest
        .split_first_chunk::<4>()
        .ok_or(VaultError::Damaged("the identity length is missing"))?;
    usize::try_from(u32::from_be_bytes(*len))
        .ok()
        .and_then(|len| rest.split_at_checked(len))
        .ok_or(VaultError::Damaged(
            "the identity is shorter than its length",
        ))
}

fn secret(password: &str) -> SecretString {
    SecretString::from(password)
}

fn lock_identity(identity: &pq::Identity, password: &str) -> Result<Vec<u8>, VaultError> {
    let mut recipient = age::scrypt::Recipient::new(secret(password));
    recipient.set_work_factor(WORK_FACTOR);
    age::encrypt(&recipient, identity.to_string().expose_secret().as_bytes())
        .map_err(VaultError::Encrypt)
}

fn unlock_identity(lock: &[u8], password: &str) -> Result<pq::Identity, VaultError> {
    let mut scrypt = age::scrypt::Identity::new(secret(password));
    scrypt.set_max_work_factor(MAX_WORK_FACTOR);
    let plain = age::decrypt(&scrypt, lock).map_err(identity_error)?;
    std::str::from_utf8(&plain)
        .ok()
        .and_then(|text| pq::Identity::from_str(text).ok())
        .ok_or(VaultError::Damaged("the identity is not an age identity"))
}

/// A wrong password fails the scrypt stanza's authentication; anything else is damage.
fn identity_error(source: DecryptError) -> VaultError {
    if matches!(
        source,
        DecryptError::DecryptionFailed | DecryptError::KeyDecryptionFailed
    ) {
        VaultError::WrongPassword
    } else {
        VaultError::Undecryptable {
            part: "the identity",
            source,
        }
    }
}

fn seal_body(identity: &pq::Identity, body: &Body) -> Result<Vec<u8>, VaultError> {
    let json = serde_json::to_vec(body).expect("a body has only strings, numbers and lists");
    age::encrypt(&identity.to_public(), &json).map_err(VaultError::Encrypt)
}

fn unseal_body(sealed: &[u8], identity: &pq::Identity) -> Result<Body, VaultError> {
    let plain = age::decrypt(identity, sealed).map_err(|source| VaultError::Undecryptable {
        part: "the body",
        source,
    })?;
    // The serde message can quote a value of the body, so only its position is kept.
    let body: Body = serde_json::from_slice(&plain).map_err(|e| VaultError::BodyNotValid {
        line: e.line(),
        column: e.column(),
    })?;
    if body.version > BODY_VERSION {
        return Err(VaultError::NewerBody(body.version));
    }
    Ok(body)
}
