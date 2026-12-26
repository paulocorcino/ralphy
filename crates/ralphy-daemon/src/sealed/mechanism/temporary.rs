//! Whether a store is in a folder for temporary files, as the one of most tests. Such a store
//! does not last. A store in the home folder of a person is never one: its protection would go
//! down.

use std::path::{Path, PathBuf};

/// With no known home folder the answer is no.
pub(super) fn holds(store: &Path) -> bool {
    let folders = [std::env::temp_dir(), PathBuf::from("/tmp")];
    directories::BaseDirs::new().is_some_and(|dirs| one_holds(&folders, store, dirs.home_dir()))
}

/// Whether one of `folders` holds `store`. A folder that is a root, or that holds `home`, does not
/// count.
fn one_holds(folders: &[PathBuf], store: &Path, home: &Path) -> bool {
    let home = spellings(home);
    let holds_a_person = |folder: &PathBuf| {
        folder.parent().is_none() || home.iter().any(|home| home.starts_with(folder))
    };
    // A link in a temporary folder can lead to a store that lasts.
    let store = std::fs::canonicalize(store).unwrap_or_else(|_| store.to_path_buf());
    folders
        .iter()
        .filter(|folder| folder.has_root())
        .map(|folder| spellings(folder))
        .filter(|folder| !folder.iter().any(holds_a_person))
        .flatten()
        .any(|folder| store.starts_with(folder))
}

/// `path` as it is written, and with no link. One that does not exist has only the first.
fn spellings(path: &Path) -> Vec<PathBuf> {
    let written = std::iter::once(path.to_path_buf());
    written.chain(std::fs::canonicalize(path).ok()).collect()
}

#[cfg(test)]
mod tests;
