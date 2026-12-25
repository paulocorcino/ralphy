//! The login keychain of the Mac account (ADR-0109 D4 item 2): the store key is an item of it,
//! named by the id of the key, and the store key file holds only that id. An item is never
//! replaced: each key has its own id.

#[cfg(test)]
pub(in crate::sealed) mod fake;
#[cfg(target_os = "macos")]
mod login;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::sealed::store_key::KeyId;

/// The status codes of `SecBase.h` that say something a person can act on.
const NOT_ON_THIS_SYSTEM: i32 = -4;
const REFUSED: i32 = -25293;
const NO_SUCH_KEYCHAIN: i32 = -25294;
const EXISTS_ALREADY: i32 = -25299;
const NOT_FOUND: i32 = -25300;
const NO_DEFAULT_KEYCHAIN: i32 = -25307;
const NO_INTERACTION: i32 = -25308;

pub(super) fn protect(plain: &[u8], id: KeyId) -> Result<Zeroizing<Vec<u8>>, String> {
    add(&account_of(id), plain).map_err(reason_of)?;
    Ok(Zeroizing::default())
}

pub(super) fn unprotect(protected: &[u8], id: KeyId) -> Result<Zeroizing<Vec<u8>>, String> {
    if !protected.is_empty() {
        return Err("its file is damaged".to_owned());
    }
    read(&account_of(id)).map_err(reason_of)
}

/// Deletes the item of the key `id`. One that is gone is deleted already, and another system has
/// no item.
pub(super) fn forget(id: KeyId) -> Result<(), String> {
    match delete(&account_of(id)) {
        Ok(()) | Err(NOT_FOUND | NOT_ON_THIS_SYSTEM) => Ok(()),
        Err(status) => Err(reason_of(status)),
    }
}

/// The account of the item. It is in the keychain of each Mac: it never changes.
fn account_of(id: KeyId) -> String {
    data_encoding::HEXLOWER.encode(&id)
}

/// The status code in words. A locked keychain gives `REFUSED` too (macOS 12.7.6).
fn reason_of(status: i32) -> String {
    match status {
        NOT_ON_THIS_SYSTEM => "only the Mac account that made it opens it",
        REFUSED => {
            "the login keychain is locked, or it refuses Ralphy: unlock it before you start the \
             daemon again"
        }
        NO_INTERACTION => {
            "the login keychain is locked, or this session cannot use it, as a session over SSH: \
             unlock it on the Mac before you start the daemon again there"
        }
        NOT_FOUND => "the login keychain of this account has no item for it",
        NO_SUCH_KEYCHAIN | NO_DEFAULT_KEYCHAIN => "this account has no login keychain",
        EXISTS_ALREADY => "the login keychain has an item with its name already",
        other => return format!("the login keychain gave the error {other}"),
    }
    .to_owned()
}

/// Whether `store` is in a folder for temporary files. The system deletes such a store, and its
/// item would stay in the keychain for good.
pub(super) fn is_temporary(store: &Path) -> bool {
    let folders = [std::env::temp_dir(), PathBuf::from("/tmp")];
    let store = spellings(store);
    folders
        .iter()
        .filter(|folder| folder.has_root())
        .flat_map(|folder| spellings(folder))
        .any(|folder| store.iter().any(|store| store.starts_with(&folder)))
}

/// `path` as it is written, and with no link: `/tmp` is a link on a Mac. One that does not exist
/// has only the first.
fn spellings(path: &Path) -> Vec<PathBuf> {
    let written = std::iter::once(path.to_path_buf());
    written.chain(std::fs::canonicalize(path).ok()).collect()
}

fn add(account: &str, key: &[u8]) -> Result<(), i32> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake::add(&fake, account, key);
    }
    login::add(account, key)
}

fn read(account: &str) -> Result<Zeroizing<Vec<u8>>, i32> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake::read(&fake, account);
    }
    login::read(account)
}

fn delete(account: &str) -> Result<(), i32> {
    #[cfg(test)]
    if let Some(fake) = fake::current() {
        return fake::delete(&fake, account);
    }
    login::delete(account)
}

/// A store key that a Mac keeps, read on another system.
#[cfg(not(target_os = "macos"))]
mod login {
    use zeroize::Zeroizing;

    use super::NOT_ON_THIS_SYSTEM;

    pub(super) fn add(_account: &str, _key: &[u8]) -> Result<(), i32> {
        Err(NOT_ON_THIS_SYSTEM)
    }

    pub(super) fn read(_account: &str) -> Result<Zeroizing<Vec<u8>>, i32> {
        Err(NOT_ON_THIS_SYSTEM)
    }

    pub(super) fn delete(_account: &str) -> Result<(), i32> {
        Err(NOT_ON_THIS_SYSTEM)
    }
}
