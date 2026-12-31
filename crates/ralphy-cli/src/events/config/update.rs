//! The change of the events store under its lock.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result};
use ralphy_daemon::owner_only;
use ralphy_proc_util::shared_file::lock_beside;

use super::EventsStore;

impl EventsStore {
    /// Load the store, change it with `change`, and save it when it changed,
    /// while this process holds the lock file beside it, so two writers lose
    /// no change. Lock order: this lock first, then the lock of the sealed
    /// files, which the save takes.
    pub(crate) fn update(change: impl FnOnce(&mut EventsStore)) -> Result<()> {
        Self::update_with(lock_beside, change)
    }

    fn update_with(
        lock: impl FnOnce(&Path) -> Result<File>,
        change: impl FnOnce(&mut EventsStore),
    ) -> Result<()> {
        let path = Self::config_path()?;
        let folder = path.parent().context("the events store has a folder")?;
        owner_only::create_owner_only_dir(folder)?;
        let _held = lock(&path)?;
        let before = Self::load()?;
        let mut store = before.clone();
        change(&mut store);
        if store != before {
            store.save()?;
        }
        Ok(())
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
            other.set_url("o/other", "http://other/hook");
            other.save()?;
            lock_beside(path)
        };
        let updated = EventsStore::update_with(wait_for_the_other_writer, |store| {
            store.set_url("o/r", "http://a/hook");
        });
        let stored = EventsStore::load();
        std::env::remove_var(DIR_ENV);
        updated.expect("the update");
        let stored = stored.expect("the store");
        assert!(stored.entry("o/other").is_some(), "{stored:?}");
        assert!(stored.entry("o/r").is_some(), "{stored:?}");
    }
}
