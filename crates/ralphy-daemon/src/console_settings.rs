//! The `[consoles]` table of `daemon.toml`: the settings of this daemon's
//! consoles. A write keeps every other key of the file and of the table.

use std::path::Path;

use anyhow::Result;

const TABLE: &str = "consoles";

/// The table in the store `store`; empty when the file has none. A file that
/// cannot be read is empty too; the log line holds no content of the file.
pub(crate) fn read(store: &Path) -> toml::Table {
    let Ok(table) = crate::identity::load_table(&store.join("daemon.toml")) else {
        tracing::warn!("daemon.toml could not be read: the console settings are the defaults");
        return toml::Table::new();
    };
    match table.and_then(|mut t| t.remove(TABLE)) {
        Some(toml::Value::Table(consoles)) => consoles,
        _ => toml::Table::new(),
    }
}

/// Store `values` in the table.
pub(crate) fn store<const N: usize>(store: &Path, values: [(&str, toml::Value); N]) -> Result<()> {
    crate::listen::change_key(&store.join("daemon.toml"), TABLE, |stored| {
        let mut consoles = match stored {
            Some(toml::Value::Table(table)) => table,
            _ => toml::Table::new(),
        };
        for (key, value) in values {
            consoles.insert(key.to_owned(), value);
        }
        toml::Value::Table(consoles)
    })
}
