//! The change of the events store under its lock.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result};
use ralphy_daemon::owner_only;
use ralphy_proc_util::shared_file::lock_beside;

use super::EventsStore;

impl EventsStore {
    /// Load the store, change it with `change` and save it, while this process
    /// holds the lock file beside it, so two writers lose no change. Lock
    /// order: this lock first, then the lock of the sealed files, which the
    /// save takes.
    /// An error of `change` saves nothing.
    pub(crate) fn update<T>(change: impl FnOnce(&mut EventsStore) -> Result<T>) -> Result<T> {
        Self::update_with(lock_beside, |store| Ok((change(store)?, true)))
    }

    /// [`EventsStore::update`], which saves only when `change` returns `true`.
    pub(crate) fn update_when(change: impl FnOnce(&mut EventsStore) -> bool) -> Result<()> {
        Self::update_with(lock_beside, |store| Ok(((), change(store))))
    }

    /// `change` gives its answer, and whether to save.
    fn update_with<T>(
        lock: impl FnOnce(&Path) -> Result<File>,
        change: impl FnOnce(&mut EventsStore) -> Result<(T, bool)>,
    ) -> Result<T> {
        let path = Self::config_path()?;
        let folder = path.parent().context("the events store has a folder")?;
        owner_only::create_owner_only_dir(folder)?;
        let _held = lock(&path)?;
        let mut store = Self::load()?;
        let (answer, saves) = change(&mut store)?;
        if saves {
            store.save()?;
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::config::{DIR_ENV, ENV_LOCK};

    #[test]
    fn an_update_keeps_what_the_writer_before_it_saved() {
        let _g = ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().expect("a temp folder");
        std::env::set_var(DIR_ENV, dir.path());
        let wait_for_the_other_writer = |path: &Path| {
            let mut other = EventsStore::default();
            other.set_url("o/other", "http://other/hook")?;
            other.save()?;
            lock_beside(path)
        };
        let updated = EventsStore::update_with(wait_for_the_other_writer, |store| {
            store.set_url("o/r", "http://a/hook")?;
            Ok(((), true))
        });
        let stored = EventsStore::load();
        std::env::remove_var(DIR_ENV);
        updated.expect("the update");
        let stored = stored.expect("the store");
        assert!(stored.entry("o/other").is_some(), "{stored:?}");
        assert!(stored.entry("o/r").is_some(), "{stored:?}");
    }

    /// The save also moves a plain token of an older version, so a value that
    /// is given again is saved again.
    #[test]
    fn an_update_saves_a_store_that_did_not_change() {
        let _g = ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().expect("a temp folder");
        std::env::set_var(DIR_ENV, dir.path());
        let file = dir.path().join("events.toml");
        let skipped = EventsStore::update_when(|_| false).map(|()| file.exists());
        let saved = EventsStore::update(|_| Ok(())).map(|()| file.exists());
        std::env::remove_var(DIR_ENV);
        assert!(!skipped.expect("the refused change"), "nothing to save");
        assert!(saved.expect("the update"));
    }
}
