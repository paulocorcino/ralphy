//! The `.ralphy.vault` file (ADR-0092, amendment 2026-12-10).
//!
//! Layout: the line `RALPHY-VAULT 2 <vault id>\n` (version 1: `RALPHY-VAULT 1\n`, no id); a
//! 4-byte big-endian length; that many bytes of a binary age file to the password (scrypt) that
//! holds the vault's post-quantum identity; then, to the end, a binary age file to that identity
//! that holds the body JSON. The identity lets the daemon rewrite the body without the password;
//! only a password change rewrites the first file.
//! An error names what failed and never carries a password or a value of the body (D14).

use std::str::FromStr;

use age::pq;
use age::secrecy::{ExposeSecret, SecretString};
use age::DecryptError;

use super::body::{Body, BODY_VERSION};
use super::entries::VAULT_LIMIT;

/// The first line of a version 1 vault file: the format version and nothing else.
pub(crate) const HEADER_V1: &[u8] = b"RALPHY-VAULT 1\n";
/// The start of the first line of a version 2 vault file; the vault id and `\n` follow.
pub(crate) const HEADER_V2: &[u8] = b"RALPHY-VAULT 2 ";
/// The length of a hyphenated UUID.
const VAULT_ID_LEN: usize = 36;
/// The password rule of ADR-0092: a length, no composition rule.
const MIN_PASSWORD_CHARS: usize = 15;
// age calibrates its default scrypt work factor to the speed of the machine at that moment, so a
// vault written on a fast machine could refuse to open on a slow or busy one. These are the
// default and the limit of the reference age implementation (Go).
/// The scrypt work factor (`N = 2^18`) that locks the identity.
const WORK_FACTOR: u8 = 18;
/// The highest scrypt work factor a vault may ask for when it opens.
const MAX_WORK_FACTOR: u8 = 22;
/// The body JSON beyond its base64 content: paths, names, hashes, times and sizes.
const BODY_JSON_MARGIN: u64 = 1024 * 1024;
/// age seals the body in chunks of 64 KiB, each with a 16-byte tag.
const AGE_CHUNK: u64 = 64 * 1024;
const AGE_TAG: u64 = 16;
/// The vault header line, the locked identity and the age header of the body.
const FRAME_MARGIN: u64 = 64 * 1024;
/// The vault file a body whose content is at [`VAULT_LIMIT`], with a typical number of entries
/// and versions, seals to. Not a true bound: a larger file is refused by the caps that use it,
/// and its send fails with a warning in the log.
pub(crate) const SEALED_VAULT_LIMIT: u64 = sealed_size(VAULT_LIMIT);

/// The sealed size of a body with `content` bytes, when its other JSON fits [`BODY_JSON_MARGIN`].
const fn sealed_size(content: u64) -> u64 {
    let json = content.div_ceil(3) * 4 + BODY_JSON_MARGIN;
    json + json.div_ceil(AGE_CHUNK) * AGE_TAG + FRAME_MARGIN
}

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

// ADR-0103: Install and the Restore list read the id with no password.
/// The id of a vault, in its plain header: a lowercase hyphenated UUID v4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VaultId(uuid::Uuid);

impl VaultId {
    fn new() -> Self {
        Self(uuid::Uuid::new_v4())
    }

    /// Reads only the exact form this code writes.
    fn parse(text: &[u8]) -> Option<Self> {
        let id = uuid::Uuid::try_parse_ascii(text).ok()?;
        let exact = id.get_version_num() == 4 && id.to_string().as_bytes() == text;
        exact.then_some(Self(id))
    }
}

impl std::fmt::Display for VaultId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

/// The parts of a vault file.
struct Parts<'a> {
    id: Option<VaultId>,
    lock: &'a [u8],
    sealed: &'a [u8],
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
    let bytes = assemble(VaultId::new(), &lock, &seal_body(&identity, body)?);
    Ok(Created { bytes, identity })
}

/// Opens a vault file with its password.
pub(crate) fn open(bytes: &[u8], password: &str) -> Result<Opened, VaultError> {
    let parts = split(bytes)?;
    let identity = unlock_identity(parts.lock, password)?;
    let body = unseal_body(parts.sealed, &identity)?;
    Ok(Opened { identity, body })
}

/// Reads the body with the identity the key store keeps.
pub(crate) fn read_body(bytes: &[u8], identity: &pq::Identity) -> Result<Body, VaultError> {
    unseal_body(split(bytes)?.sealed, identity)
}

/// Reads the vault id with no password: `None` for a version 1 file.
pub(crate) fn vault_id(bytes: &[u8]) -> Result<Option<VaultId>, VaultError> {
    header(bytes).map(|(id, _)| id)
}

/// True when `bytes` start with a vault header this code reads.
pub(crate) fn has_header(bytes: &[u8]) -> bool {
    header(bytes).is_ok()
}

/// Replaces the body of a vault file; the locked identity and the vault id stay as they are,
/// and a version 1 file gets a new id.
pub(crate) fn write_body(
    bytes: &[u8],
    identity: &pq::Identity,
    body: &Body,
) -> Result<Vec<u8>, VaultError> {
    let parts = split(bytes)?;
    let id = parts.id.unwrap_or_else(VaultId::new);
    Ok(assemble(id, parts.lock, &seal_body(identity, body)?))
}

/// Locks the kept `identity` with `new`; the body bytes stay as they are. The identity has to
/// open the body first, so an identity that is not this vault's never gets the new password.
pub(crate) fn change_password(
    bytes: &[u8],
    identity: &pq::Identity,
    new: &str,
) -> Result<Vec<u8>, VaultError> {
    check_password(new)?;
    let parts = split(bytes)?;
    unseal_body(parts.sealed, identity)?;
    let id = parts.id.unwrap_or_else(VaultId::new);
    Ok(assemble(id, &lock_identity(identity, new)?, parts.sealed))
}

fn assemble(id: VaultId, lock: &[u8], sealed: &[u8]) -> Vec<u8> {
    let len = u32::try_from(lock.len()).expect("a locked identity is a few hundred bytes");
    let header_len = HEADER_V2.len() + VAULT_ID_LEN + 1;
    let mut bytes = Vec::with_capacity(header_len + 4 + lock.len() + sealed.len());
    bytes.extend_from_slice(HEADER_V2);
    bytes.extend_from_slice(id.to_string().as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(&len.to_be_bytes());
    bytes.extend_from_slice(lock);
    bytes.extend_from_slice(sealed);
    bytes
}

/// Reads the first line: the vault id (`None` for version 1) and the bytes after the line.
fn header(bytes: &[u8]) -> Result<(Option<VaultId>, &[u8]), VaultError> {
    if let Some(rest) = bytes.strip_prefix(HEADER_V1) {
        return Ok((None, rest));
    }
    let rest = bytes.strip_prefix(HEADER_V2).ok_or(VaultError::NotAVault)?;
    let (id, rest) = rest
        .split_at_checked(VAULT_ID_LEN)
        .ok_or(VaultError::NotAVault)?;
    let rest = rest.strip_prefix(b"\n").ok_or(VaultError::NotAVault)?;
    let id = VaultId::parse(id).ok_or(VaultError::NotAVault)?;
    Ok((Some(id), rest))
}

fn split(bytes: &[u8]) -> Result<Parts<'_>, VaultError> {
    let (id, rest) = header(bytes)?;
    let (len, rest) = rest
        .split_first_chunk::<4>()
        .ok_or(VaultError::Damaged("the identity length is missing"))?;
    let (lock, sealed) = usize::try_from(u32::from_be_bytes(*len))
        .ok()
        .and_then(|len| rest.split_at_checked(len))
        .ok_or(VaultError::Damaged(
            "the identity is shorter than its length",
        ))?;
    Ok(Parts { id, lock, sealed })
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
