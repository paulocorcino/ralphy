//! The port this account's daemon listens on, stored as the `port` key of
//! `daemon.toml` next to the identity keys (ADR-0032 amendment of 2026-11-30).

use std::path::Path;

use anyhow::{Context, Result};

/// The port stored in the `daemon.toml` at `path`, or `None` when the file or
/// its `port` key does not exist.
pub fn stored_port(path: &Path) -> Result<Option<u16>> {
    let Some(table) = crate::identity::load_table(path)? else {
        return Ok(None);
    };
    let Some(value) = table.get("port") else {
        return Ok(None);
    };
    let port = value
        .as_integer()
        .and_then(|n| u16::try_from(n).ok())
        .with_context(|| format!("the port in {} is not a port number", path.display()))?;
    Ok(Some(port))
}

/// Store `port` as the `port` key of the `daemon.toml` at `path`, owner-only.
/// Every other key of the file stays as it is.
pub fn store_port(path: &Path, port: u16) -> Result<()> {
    let mut table = crate::identity::load_table(path)?.unwrap_or_default();
    table.insert("port".to_owned(), toml::Value::Integer(i64::from(port)));
    if let Some(parent) = path.parent() {
        crate::owner_only::create_owner_only_dir(parent)?;
    }
    let text = toml::to_string_pretty(&table).context("serializing daemon.toml")?;
    crate::owner_only::write_owner_only(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity;

    #[test]
    fn store_port_keeps_the_identity_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        let before = identity::baptize(&path, "anvil".into(), "🐙".into()).unwrap();
        store_port(&path, 7261).unwrap();
        assert_eq!(stored_port(&path).unwrap(), Some(7261));
        assert_eq!(identity::load_from(&path).unwrap(), Some(before));
    }

    #[test]
    fn the_port_range_is_7257_to_7266() {
        assert_eq!(crate::PORT_RANGE, 7257..=7266);
        assert_eq!(crate::PORT_RANGE.count(), 10);
    }

    #[test]
    fn stored_port_is_none_without_a_file_or_a_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        assert_eq!(stored_port(&path).unwrap(), None);
        identity::baptize(&path, "anvil".into(), "🐙".into()).unwrap();
        assert_eq!(stored_port(&path).unwrap(), None);
        std::fs::write(&path, "port = 70000\n").unwrap();
        assert!(stored_port(&path).is_err());
    }
}
