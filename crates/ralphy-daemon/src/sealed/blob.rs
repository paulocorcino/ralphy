//! The sealed file, version 1: `RALPHY-SEALED 1\n`, the id of the store key (8 bytes), the
//! nonce (24 bytes), then the XChaCha20-Poly1305 ciphertext (ADR-0109 D1).

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use super::error::Reason;
use super::secret::Secret;
use super::store_key::{KeyId, StoreKey, KEY_LEN};

/// The start of a sealed file of any version.
const MAGIC: &[u8] = b"RALPHY-SEALED ";
const HEADER: &[u8] = b"RALPHY-SEALED 1\n";
const NONCE_LEN: usize = 24;

/// Whether `file` says that it is sealed, in any version.
pub(super) fn is_sealed(file: &[u8]) -> bool {
    file.starts_with(MAGIC)
}

/// Whether `file`, which is not sealed, can be the plain value of a secret. Every secret is
/// text, so a file that is not text, or that ends inside the start of a sealed file, is a
/// damaged sealed file.
pub(super) fn can_be_plain(file: &[u8]) -> bool {
    !MAGIC.starts_with(file) && std::str::from_utf8(file).is_ok()
}

/// What a sealed file is bound to: it opens with no other label.
pub(super) struct Label<'a> {
    pub(super) key_id: KeyId,
    pub(super) kind: &'a str,
    /// The id that tells two secrets of one kind apart, or nothing.
    pub(super) id: &'a str,
}

impl Label<'_> {
    fn of(key_id: KeyId, secret: &Secret) -> Label<'_> {
        Label {
            key_id,
            kind: secret.kind(),
            id: secret.id(),
        }
    }
}

/// The sealed file that keeps `plain` as the value of `secret`.
pub(super) fn seal(key: &StoreKey, secret: &Secret, plain: &[u8]) -> Result<Vec<u8>, Reason> {
    seal_as(key.bytes(), &Label::of(key.id(), secret), plain).map_err(Reason::Write)
}

/// The sealed file that keeps `plain` under `key`, for `label`.
pub(super) fn seal_as(
    key: &[u8; KEY_LEN],
    label: &Label<'_>,
    plain: &[u8],
) -> Result<Vec<u8>, String> {
    let mut nonce = [0u8; NONCE_LEN];
    super::fill_random(&mut nonce)?;
    let payload = Payload {
        msg: plain,
        aad: &associated_data(label),
    };
    let sealed = cipher(key)
        .encrypt(&XNonce::from(nonce), payload)
        .map_err(|e| format!("sealing the value: {e}"))?;
    Ok([HEADER, &label.key_id, &nonce, &sealed].concat())
}

/// The id of the store key that sealed `file`.
pub(super) fn key_id(file: &[u8]) -> Result<KeyId, Reason> {
    parts(file).map(|(id, _)| id)
}

fn parts(file: &[u8]) -> Result<(KeyId, &[u8]), Reason> {
    let body = file.strip_prefix(HEADER).ok_or(Reason::UnknownFormat)?;
    let (id, body) = body.split_first_chunk().ok_or(Reason::Damaged)?;
    Ok((*id, body))
}

/// The value of `secret` that `file` keeps.
pub(super) fn open(
    key: &StoreKey,
    secret: &Secret,
    file: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Reason> {
    open_as(key.bytes(), &Label::of(key.id(), secret), file)
}

/// What `file` keeps under `key`, for `label`.
pub(super) fn open_as(
    key: &[u8; KEY_LEN],
    label: &Label<'_>,
    file: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Reason> {
    let (id, body) = parts(file)?;
    if id != label.key_id {
        return Err(Reason::OtherStoreKey);
    }
    let (nonce, sealed) = body
        .split_first_chunk::<NONCE_LEN>()
        .ok_or(Reason::Damaged)?;
    let payload = Payload {
        msg: sealed,
        aad: &associated_data(label),
    };
    match cipher(key).decrypt(&XNonce::from(*nonce), payload) {
        Ok(plain) => Ok(Zeroizing::new(plain)),
        // The cipher gives no cause: a changed byte and another secret fail the same way.
        Err(chacha20poly1305::Error) => Err(Reason::Damaged),
    }
}

fn cipher(key: &[u8; KEY_LEN]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(<&Key>::from(key))
}

/// What the ciphertext is bound to.
fn associated_data(label: &Label<'_>) -> Vec<u8> {
    with_lengths(&[
        HEADER,
        &label.key_id,
        label.kind.as_bytes(),
        label.id.as_bytes(),
    ])
}

/// `fields`, each with its length before it (8 bytes, little-endian), so no two lists give the
/// same bytes. Files on disk depend on it: it never changes.
pub(super) fn with_lengths(fields: &[&[u8]]) -> Vec<u8> {
    let mut data = Vec::new();
    for field in fields {
        data.extend_from_slice(&length(field));
        data.extend_from_slice(field);
    }
    data
}

fn length(field: &[u8]) -> [u8; 8] {
    u64::try_from(field.len())
        .expect("a length in memory fits in 64 bits")
        .to_le_bytes()
}
