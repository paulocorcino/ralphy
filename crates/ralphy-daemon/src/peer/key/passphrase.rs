//! The passphrase of one generation of the peer key: a sealed secret that the
//! operator never sees (ADR-0110 D1).

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use data_encoding::BASE64URL_NOPAD;
use zeroize::Zeroizing;

use super::Generation;
use crate::sealed::{self, SealedError, StoreLock};

/// The passphrase of a peer key, erased when it is dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase(Zeroizing<String>);

impl Passphrase {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Passphrase(<hidden>)")
    }
}

/// The passphrase of `generation`; `None` only when its file does not exist.
pub(super) fn open(store: &Path, generation: &Generation) -> Result<Option<Passphrase>> {
    sealed::open_sealed(store, &generation.passphrase())
        .map_err(|closed| not_open(&closed))?
        .map(|value| from_bytes(&value))
        .transpose()
}

/// The passphrase of `generation`, made when there is none: 32 random bytes in
/// base64url. One that exists is never replaced.
pub(super) fn open_or_mint(store: &Path, generation: &Generation) -> Result<Passphrase> {
    let new = random()?;
    let (value, _minted) = sealed::open_or_mint(store, &generation.passphrase(), || new)
        .map_err(|closed| not_open(&closed))?;
    from_bytes(&value)
}

/// The passphrase of the new `generation`, for a caller that holds the store lock.
pub(super) fn mint(lock: &StoreLock<'_>, generation: &Generation) -> Result<Passphrase> {
    let value = random()?;
    lock.seal(&generation.passphrase(), &value)?;
    from_bytes(&value)
}

fn random() -> Result<Zeroizing<Vec<u8>>> {
    let mut random = Zeroizing::new([0u8; 32]);
    getrandom::fill(random.as_mut()).context("the system gave no random bytes")?;
    let text = BASE64URL_NOPAD.encode(random.as_ref());
    Ok(Zeroizing::new(text.into_bytes()))
}

fn from_bytes(value: &[u8]) -> Result<Passphrase> {
    let text = std::str::from_utf8(value).context("the passphrase of the peer key is not text")?;
    Ok(Passphrase(Zeroizing::new(text.trim().to_owned())))
}

/// The text a person reads: the reason and the one action.
fn not_open(closed: &SealedError) -> anyhow::Error {
    anyhow!(closed.advice())
}
