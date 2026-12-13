//! The reader seam of the tests: a read of a held path waits until its hold ends.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};

static HELD: Mutex<Option<HashMap<PathBuf, mpsc::Receiver<()>>>> = Mutex::new(None);
static COST: Mutex<Option<HashMap<PathBuf, std::time::Duration>>> = Mutex::new(None);

/// Every read of `path` counts as taking `took`, whatever the machine's load.
pub(crate) fn fix_cost(path: &Path, took: std::time::Duration) {
    let mut cost = COST.lock().unwrap_or_else(PoisonError::into_inner);
    cost.get_or_insert_with(HashMap::new)
        .insert(path.to_path_buf(), took);
}

pub(super) fn fixed_cost(path: &Path) -> Option<std::time::Duration> {
    let cost = COST.lock().unwrap_or_else(PoisonError::into_inner);
    cost.as_ref().and_then(|c| c.get(path).copied())
}

/// Holds the next read of `path` until the returned sender sends or drops.
pub(crate) fn hold(path: &Path) -> mpsc::Sender<()> {
    let (release, wait) = mpsc::channel();
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    held.get_or_insert_with(HashMap::new)
        .insert(path.to_path_buf(), wait);
    release
}

pub(super) fn wait_if_held(path: &Path) {
    let wait = HELD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
        .and_then(|held| held.remove(path));
    if let Some(wait) = wait {
        // A dropped sender ends the hold as a sent one does.
        if wait.recv().is_err() {}
    }
}
