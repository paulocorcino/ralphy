//! The lock that every write of a sealed file, of the store key and of the record holds.

use std::fs::{File, OpenOptions};
use std::path::Path;

use crate::owner_only;

/// The write lock of one store, held against other processes and threads until it is dropped.
/// It is not reentrant: a second take in the same thread waits forever.
pub(crate) struct StoreLock<'a> {
    store: &'a Path,
    _file: File,
}

impl<'a> StoreLock<'a> {
    /// Waits for the lock of `store`, and makes the folder when there is none.
    pub(crate) fn take(store: &'a Path) -> Result<StoreLock<'a>, String> {
        owner_only::create_owner_only_dir(store).map_err(|e| format!("{e:#}"))?;
        let path = store.join("sealed.lock");
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| format!("opening {}: {e}", path.display()))?;
        file.lock()
            .map_err(|e| format!("locking {}: {e}", path.display()))?;
        Ok(StoreLock { store, _file: file })
    }

    pub(crate) fn store(&self) -> &'a Path {
        self.store
    }
}
