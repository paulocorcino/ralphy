//! The setting of the automatic start (ADR-0083 amendment 2026-12-28, D10):
//! whether the daemon starts again the agent consoles that were active.

use std::path::Path;

use anyhow::Result;

use crate::{console_settings, desk, identity, session};

const KEY: &str = "start_active_consoles";

/// On, unless the store `store` says no.
pub(crate) fn is_on(store: &Path) -> bool {
    let kept = console_settings::read(store);
    kept.get(KEY).and_then(toml::Value::as_bool).unwrap_or(true)
}

/// Every console of the store `store` becomes inactive and none is Always on, so
/// the next daemon starts nothing by itself (ADR-0067 U8). The conversations
/// stay. Only while no daemon runs: it would write its own state again.
pub fn turn_off_every_console(store: &Path) -> Result<()> {
    session::end_every_kept_console(store)?;
    let path = store.join("desk.toml");
    let mut own = match desk::load_from(&path) {
        Ok(own) => own,
        // No daemon reads it either, so it starts nothing.
        Err(e) if desk::is_parse_error(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    let me = identity::load_from(&store.join("daemon.toml"))?.map(|i| i.id.to_string());
    let is_here = |id: &Option<String>| id.is_none() || *id == me;
    for window in own.windows.iter_mut().filter(|w| is_here(&w.daemon_id)) {
        window.always_on = false;
    }
    desk::save_to(&own, &path)
}

pub(crate) fn turn(store: &Path, on: bool) -> Result<()> {
    console_settings::store(store, [(KEY, toml::Value::Boolean(on))])
}

#[cfg(test)]
mod tests;
