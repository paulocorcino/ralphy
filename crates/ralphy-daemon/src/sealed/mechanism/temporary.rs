//! Whether a store is in a folder for temporary files, as the one of a test.

use std::path::{Path, PathBuf};

pub(super) fn holds(store: &Path) -> bool {
    let folders = [std::env::temp_dir(), PathBuf::from("/tmp")];
    let store = spellings(store);
    folders
        .iter()
        .filter(|folder| folder.has_root())
        .flat_map(|folder| spellings(folder))
        .any(|folder| store.iter().any(|store| store.starts_with(&folder)))
}

/// `path` as it is written, and with no link. One that does not exist has only the first.
fn spellings(path: &Path) -> Vec<PathBuf> {
    let written = std::iter::once(path.to_path_buf());
    written.chain(std::fs::canonicalize(path).ok()).collect()
}
