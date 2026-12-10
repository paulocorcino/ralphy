//! The password check of an open vault (ADR-0092 D7): every 14 days the attention list asks
//! for the password as a memory check. The answer, right or wrong, never closes the vault.

use std::path::{Path, PathBuf};

use super::format::{self, VaultError};
use super::keystore::KeyStore;
use super::FILE_NAME;

/// How long after the last right answer the check is due again.
const CHECK_EVERY: jiff::SignedDuration = jiff::SignedDuration::from_hours(14 * 24);

/// An open vault whose password check is due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DueCheck {
    /// The vault id of the key store.
    pub(crate) id: String,
    /// The canonical path of the checkout.
    pub(crate) checkout: PathBuf,
    /// When the check became due.
    pub(crate) since: jiff::Timestamp,
}

/// The vaults open in the daemon store `store_dir` whose password check is due at `now`. A
/// vault whose file is gone from its checkout is left out; an unreadable key store is logged.
pub(crate) fn due_checks(store_dir: &Path, now: jiff::Timestamp) -> Vec<DueCheck> {
    let open = match KeyStore::in_store(store_dir).open_vaults() {
        Ok(open) => open,
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the vault key store is unreadable"
            );
            return Vec::new();
        }
    };
    open.into_iter()
        .filter_map(|vault| {
            let since = vault.last_check.checked_add(CHECK_EVERY).ok()?;
            let due = since <= now && vault.checkout.join(FILE_NAME).is_file();
            due.then_some(DueCheck {
                id: vault.id,
                checkout: vault.checkout,
                since,
            })
        })
        .collect()
}

/// Whether `password` opens the vault in `bytes`. A wrong password is an answer, not an error.
pub(crate) fn is_right(bytes: &[u8], password: &str) -> Result<bool, VaultError> {
    match format::open(bytes, password) {
        Ok(_) => Ok(true),
        Err(VaultError::WrongPassword) => Ok(false),
        Err(e) => Err(e),
    }
}
