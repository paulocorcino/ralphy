//! The daemon identity while the daemon runs: one value every route area
//! reads when it answers, so a rename applies with no restart (ADR-0102 D9).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Result;
use tokio::sync::watch;

use super::Identity;

/// The daemon identity as it stands now, and the `daemon.toml` a rename writes.
/// Clones share one value.
#[derive(Clone)]
pub(crate) struct LiveIdentity {
    value: Arc<watch::Sender<Option<Identity>>>,
    path: Arc<Path>,
    /// Held from the write to the send, so readers see what the file holds.
    renaming: Arc<Mutex<()>>,
}

impl LiveIdentity {
    /// `identity` as read at start; a rename writes `path`.
    pub(crate) fn new(identity: Option<Identity>, path: PathBuf) -> LiveIdentity {
        LiveIdentity {
            value: Arc::new(watch::Sender::new(identity)),
            path: path.into(),
            renaming: Arc::default(),
        }
    }

    /// The identity now; `None` while the daemon has no name.
    pub(crate) fn current(&self) -> Option<Identity> {
        self.value.borrow().clone()
    }

    /// Write `name` and `avatar` to `daemon.toml`, keeping the daemon id, and
    /// give every reader the new identity. The caller validates the name.
    pub(crate) fn rename(&self, name: String, avatar: String) -> Result<Identity> {
        let _renaming = self.renaming.lock().unwrap_or_else(PoisonError::into_inner);
        let renamed = super::baptize(&self.path, name, avatar)?;
        self.value.send_replace(Some(renamed.clone()));
        Ok(renamed)
    }

    /// A receiver that sees each later change of the identity.
    pub(crate) fn subscribe(&self) -> watch::Receiver<Option<Identity>> {
        self.value.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rename_keeps_the_daemon_id_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        let before = super::super::baptize(&path, "anvil".into(), "🐙".into()).unwrap();
        let live = LiveIdentity::new(Some(before.clone()), path.clone());

        live.rename("forge".into(), "🐺".into()).unwrap();

        let on_disk = super::super::load_from(&path)
            .unwrap()
            .expect("a saved identity");
        assert_eq!(on_disk.name, "forge");
        assert_eq!(on_disk.avatar, "🐺");
        assert_eq!(on_disk.id, before.id, "a rename keeps the daemon id");
        assert_eq!(
            live.current(),
            Some(on_disk),
            "readers see what the file holds"
        );
    }
}
