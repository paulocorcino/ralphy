//! The sealed file, version 1: `RALPHY-SEALED 1\n`, the id of the store key (8 bytes), the
//! nonce (24 bytes), then the XChaCha20-Poly1305 ciphertext (ADR-0109 D1).

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use super::error::Reason;
use super::secret::Secret;
use super::store_key::{KeyId, StoreKey};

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

/// The sealed file that keeps `plain` as the value of `secret`.
pub(super) fn seal(key: &StoreKey, secret: &Secret, plain: &[u8]) -> Result<Vec<u8>, Reason> {
    let mut nonce = [0u8; NONCE_LEN];
    super::fill_random(&mut nonce).map_err(Reason::Write)?;
    let payload = Payload {
        msg: plain,
        aad: &associated_data(key.id(), secret),
    };
    let sealed = cipher(key)
        .encrypt(&XNonce::from(nonce), payload)
        .map_err(|e| Reason::Write(format!("sealing the value: {e}")))?;
    Ok([HEADER, &key.id(), &nonce, &sealed].concat())
}

/// The value of `secret` that `file` keeps.
pub(super) fn open(
    key: &StoreKey,
    secret: &Secret,
    file: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Reason> {
    let body = file.strip_prefix(HEADER).ok_or(Reason::UnknownFormat)?;
    let (id, body) = body.split_first_chunk().ok_or(Reason::Damaged)?;
    if *id != key.id() {
        return Err(Reason::OtherStoreKey);
    }
    let (nonce, sealed) = body
        .split_first_chunk::<NONCE_LEN>()
        .ok_or(Reason::Damaged)?;
    let payload = Payload {
        msg: sealed,
        aad: &associated_data(*id, secret),
    };
    match cipher(key).decrypt(&XNonce::from(*nonce), payload) {
        Ok(plain) => Ok(Zeroizing::new(plain)),
        // The cipher gives no cause: a changed byte and another secret fail the same way.
        Err(chacha20poly1305::Error) => Err(Reason::Damaged),
    }
}

fn cipher(key: &StoreKey) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(<&Key>::from(key.bytes()))
}

/// What the ciphertext is bound to. Each field has its length before it (8 bytes,
/// little-endian), so no two secrets give the same bytes.
fn associated_data(key_id: KeyId, secret: &Secret) -> Vec<u8> {
    let fields = [
        HEADER,
        &key_id,
        secret.kind().as_bytes(),
        secret.id().as_bytes(),
    ];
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
