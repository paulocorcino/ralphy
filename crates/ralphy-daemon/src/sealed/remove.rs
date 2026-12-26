//! The removal of the file of a secret.

use std::path::Path;

use super::error::{Reason, SealedError};
use super::kept::KEPT;
use super::lock::StoreLock;
use super::secret::Secret;

/// Deletes the file of `secret` in `store`; a file that does not exist is deleted already. The
/// store lock keeps a first sealing from reading the file half way.
pub fn remove_sealed(store: &Path, secret: &Secret) -> Result<(), SealedError> {
    remove_sealed_at(&secret.path_in(store), secret)
}

/// [`remove_sealed`] for a caller that has the path of the file.
pub(crate) fn remove_sealed_at(path: &Path, secret: &Secret) -> Result<(), SealedError> {
    let lock = StoreLock::take(secret.store_of(path))
        .map_err(|e| SealedError::new(secret, Reason::Write(e)))?;
    delete(&lock, path, secret)
}

impl StoreLock<'_> {
    /// [`remove_sealed`] for a caller that holds the lock.
    pub(crate) fn remove(&self, secret: &Secret) -> Result<(), SealedError> {
        delete(self, &secret.path_in(self.store()), secret)
    }
}

fn delete(lock: &StoreLock<'_>, path: &Path, secret: &Secret) -> Result<(), SealedError> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            let why = format!("deleting {}: {e}", path.display());
            Err(SealedError::new(secret, Reason::Write(why)))
        }
        Ok(()) | Err(_) => {
            KEPT.opened(lock.store(), secret);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
