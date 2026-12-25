//! The removal of the file of a secret.

use std::path::Path;

use super::error::{Reason, SealedError};
use super::kept::KEPT;
use super::lock::StoreLock;
use super::secret::Secret;

/// Deletes the file of `secret` in `store`; a file that does not exist is deleted already. The
/// store lock keeps a first sealing from reading the file half way.
pub fn remove_sealed(store: &Path, secret: &Secret) -> Result<(), SealedError> {
    let path = secret.path_in(store);
    let removed = StoreLock::take(store)
        .map_err(Reason::Write)
        .and_then(|_lock| match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(Reason::Write(format!("deleting {}: {e}", path.display())))
            }
            Ok(()) | Err(_) => Ok(()),
        });
    removed
        .map(|()| KEPT.opened(store, secret))
        .map_err(|reason| SealedError::new(secret, reason))
}

#[cfg(test)]
mod tests;
