//! The removal of the file of a secret.

use std::path::Path;

use super::error::{Reason, SealedError};
use super::kept::KEPT;
use super::lock::StoreLock;
use super::secret::Secret;

/// Deletes the file of `secret` in `store`; a file that does not exist is deleted already. The
/// store lock keeps a first sealing from reading the file half way.
pub fn remove_sealed(store: &Path, secret: &Secret) -> Result<(), SealedError> {
    StoreLock::take(store)
        .map_err(|e| SealedError::new(secret, Reason::Write(e)))?
        .remove(secret)
}

impl StoreLock<'_> {
    /// [`remove_sealed`] for a caller that holds the lock.
    pub(crate) fn remove(&self, secret: &Secret) -> Result<(), SealedError> {
        let path = secret.path_in(self.store());
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                let why = format!("deleting {}: {e}", path.display());
                Err(SealedError::new(secret, Reason::Write(why)))
            }
            Ok(()) | Err(_) => {
                KEPT.opened(self.store(), secret);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests;
