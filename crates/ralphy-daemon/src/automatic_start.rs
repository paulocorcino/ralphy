//! The setting of the automatic start (ADR-0083 amendment 2026-12-28, D10):
//! whether the daemon starts again the agent consoles that were active.

use std::path::Path;

use anyhow::Result;

use crate::console_settings;

const KEY: &str = "start_active_consoles";

/// On, unless the store `store` says no.
pub(crate) fn is_on(store: &Path) -> bool {
    let kept = console_settings::read(store);
    kept.get(KEY).and_then(toml::Value::as_bool).unwrap_or(true)
}

pub(crate) fn turn(store: &Path, on: bool) -> Result<()> {
    console_settings::store(store, [(KEY, toml::Value::Boolean(on))])
}
