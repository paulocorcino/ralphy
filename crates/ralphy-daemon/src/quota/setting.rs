//! The `plan_quota` key of `daemon.toml` (ADR-0098 D21): `false` turns the
//! plan quota off for this daemon; an absent or `true` key leaves it on. It is
//! read each time it is asked, so a change needs no restart.

use std::path::{Path, PathBuf};

const KEY: &str = "plan_quota";

#[derive(Debug)]
pub(super) struct Setting {
    path: PathBuf,
}

impl Setting {
    /// The setting of the daemon whose store is `store`.
    pub(super) fn beside(store: &Path) -> Self {
        Setting {
            path: store.join("daemon.toml"),
        }
    }

    /// Whether the plan quota is on. A file that cannot be read leaves it on;
    /// the log line holds no content of the file.
    pub(super) fn enabled(&self) -> bool {
        let Ok(table) = crate::identity::load_table(&self.path) else {
            tracing::warn!("daemon.toml could not be read: the plan quota stays on");
            return true;
        };
        table
            .and_then(|t| t.get(KEY).and_then(toml::Value::as_bool))
            .unwrap_or(true)
    }

    /// Store the setting, keeping every other key of the file.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the quota.enable verb calls it")
    )]
    pub(super) fn set(&self, on: bool) -> anyhow::Result<()> {
        crate::listen::store_key(&self.path, KEY, toml::Value::Boolean(on))
    }
}

#[cfg(test)]
mod tests;
