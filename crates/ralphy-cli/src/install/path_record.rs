//! The folder `ralphy install` added to the user `Path` on Windows, kept in the
//! store, so `ralphy uninstall` takes out only that entry. A folder another tool
//! put there stays: `~/.cargo/bin` is rustup's, and Ralphy installs into it.

use std::path::Path;

use anyhow::{Context, Result};

/// The file in the store that names the folder.
const FILE: &str = "path-entry";

/// A folder as Windows compares it: without case or a final separator.
fn key(dir: &str) -> String {
    dir.trim().trim_end_matches(['\\', '/']).to_lowercase()
}

/// Write down that `ralphy install` added `dir` to the user `Path`.
pub(crate) fn remember(store: &Path, dir: &Path) -> Result<()> {
    std::fs::create_dir_all(store).with_context(|| format!("creating {}", store.display()))?;
    let file = store.join(FILE);
    std::fs::write(&file, dir.to_string_lossy().as_bytes())
        .with_context(|| format!("writing {}", file.display()))
}

/// Whether `ralphy install` added `dir` to the user `Path`.
pub(crate) fn added_by_install(store: &Path, dir: &Path) -> bool {
    std::fs::read_to_string(store.join(FILE))
        .is_ok_and(|text| key(&text) == key(&dir.to_string_lossy()))
}

/// Delete the record once the entry is out. A record that is already gone is
/// not an error.
pub(crate) fn forget(store: &Path) -> Result<()> {
    let file = store.join(FILE);
    match std::fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("deleting {}", file.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_folder_install_added_is_its_own() {
        let store = tempfile::tempdir().expect("scratch");
        let cargo_bin = Path::new(r"C:\Users\me\.cargo\bin");
        assert!(!added_by_install(store.path(), cargo_bin), "no record");

        remember(store.path(), Path::new(r"C:\Users\Me\.local\bin\")).expect("remember");
        assert!(added_by_install(
            store.path(),
            Path::new(r"c:\users\me\.local\bin")
        ));
        assert!(!added_by_install(store.path(), cargo_bin), "another folder");

        forget(store.path()).expect("forget");
        forget(store.path()).expect("a second forget finds nothing to delete");
        assert!(!added_by_install(
            store.path(),
            Path::new(r"C:\Users\Me\.local\bin")
        ));
    }
}
