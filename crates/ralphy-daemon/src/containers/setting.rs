//! The `containers` key of `daemon.toml` (ADR-0105 D22): `false` turns the
//! containers view off for this daemon; an absent or `true` key leaves it on. It
//! is read each time it is asked, so a change needs no restart.

use std::path::{Path, PathBuf};

const KEY: &str = "containers";

#[derive(Debug)]
pub(super) struct Setting {
    file: PathBuf,
}

impl Setting {
    /// The setting of the daemon whose store is `store`.
    pub(super) fn beside(store: &Path) -> Self {
        let file = store.join("daemon.toml");
        Self { file }
    }

    /// Whether the view is on. A file that cannot be read leaves it on; the log
    /// line holds no content of the file.
    pub(super) fn enabled(&self) -> bool {
        match crate::identity::load_table(&self.file) {
            Ok(None) => true,
            Ok(Some(table)) => table.get(KEY).and_then(toml::Value::as_bool) != Some(false),
            Err(_unread) => {
                tracing::warn!("daemon.toml could not be read: the containers view stays on");
                true
            }
        }
    }
}

/// Store the switch of the daemon whose store is `store`, keeping every other
/// key of the file.
pub(crate) fn set_enabled(store: &Path, on: bool) -> anyhow::Result<()> {
    let setting = Setting::beside(store);
    crate::listen::store_key(&setting.file, KEY, toml::Value::Boolean(on))
}
