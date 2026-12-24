//! The relay grants a daemon makes for the checkouts it holds (ADR-0092 D10a): one is made when
//! a relayed verb gives the right password. The key store keeps only the SHA-256 of each grant,
//! owner-only, so a grant lasts across a restart, as an open vault does.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

use super::keystore::{read_list, KeyStore};
use crate::auth::ct_eq;
use crate::owner_only;

/// The request header that carries a grant from the daemon that relays to the peer.
pub(crate) const GRANT_HEADER: &str = "x-ralphy-vault-grant";

/// The reply field that carries a new grant from the peer to the daemon that relays.
pub(crate) const GRANT_FIELD: &str = "relay_grant";

/// The most grants kept for one checkout: a new grant drops the oldest.
const MOST_GRANTS: usize = 16;

/// Held across each read and write of a grants file, so two new grants do not lose one.
static WRITING: Mutex<()> = Mutex::new(());

/// A new grant for the checkout at `checkout`, kept in the daemon store `store_dir`.
pub(crate) fn make(store_dir: &Path, checkout: &Path) -> Result<String> {
    let keys = KeyStore::in_store(store_dir);
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("the OS CSPRNG must be available to mint a token");
    let token = data_encoding::HEXLOWER.encode(&bytes);
    let path = keys.grants_path(checkout)?;
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut hashes = read_list::<String>(&path)?;
    hashes.push(hash_of(token.as_bytes()));
    let dropped = hashes.len().saturating_sub(MOST_GRANTS);
    let kept: Vec<String> = hashes.into_iter().skip(dropped).collect();
    keys.make_dir()?;
    let json = serde_json::to_vec(&kept).context("serializing the relay grants")?;
    owner_only::write_owner_only(&path, &json)?;
    Ok(token)
}

/// Whether `token` is a grant this daemon made for the checkout at `checkout`, whose vault is
/// open here. A grants file that cannot be read is logged and holds no grant.
pub(crate) fn holds(store_dir: &Path, token: &[u8], checkout: &Path) -> bool {
    held(&KeyStore::in_store(store_dir), token, checkout).unwrap_or_else(|e| {
        tracing::warn!(error = format!("{e:#}"), "the relay grants are unreadable");
        false
    })
}

fn held(keys: &KeyStore, token: &[u8], checkout: &Path) -> Result<bool> {
    // A closed vault, or one whose identity a conflict set aside, asks for the password again.
    if !keys.identity_path(checkout)?.is_file() {
        return Ok(false);
    }
    let presented = hash_of(token);
    let hashes = read_list::<String>(&keys.grants_path(checkout)?)?;
    Ok(hashes
        .iter()
        .any(|hash| ct_eq(hash.as_bytes(), presented.as_bytes())))
}

/// Ends every grant of the checkout at `checkout`: its password changed, or a conflict pick
/// put another vault in its place.
pub(crate) fn end_checkout(keys: &KeyStore, checkout: &Path) -> Result<()> {
    end_at(keys, &keys.grants_path(checkout)?)
}

/// Ends every grant this daemon made, for every checkout. The files are listed, so a checkout
/// whose folder is not there now loses its grants too.
pub(crate) fn end_every_checkout(store_dir: &Path) -> Result<()> {
    let keys = KeyStore::in_store(store_dir);
    // The grants this daemon received are in the same folder, and are not its to end.
    let received = keys.peer_grants_path();
    let folder = received.parent().unwrap_or(store_dir);
    let listing = match std::fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("listing {}", folder.display())),
    };
    for item in listing {
        let path = item.context("listing the relay grants")?.path();
        if path != received && path.to_string_lossy().ends_with(".grants.json") {
            end_at(&keys, &path)?;
        }
    }
    Ok(())
}

/// Ends the grants in the file at `path`.
fn end_at(keys: &KeyStore, path: &Path) -> Result<()> {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    // An empty list replaces the file in one rename, which `write_owner_only` tries again
    // while a scanner holds the file open.
    keys.make_dir()?;
    owner_only::write_owner_only(path, b"[]")
}

fn hash_of(token: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(token))
}

#[cfg(test)]
mod tests;
