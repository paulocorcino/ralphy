//! The port and the address this account's daemon listens on, stored as the
//! `port` and `bind` keys of `daemon.toml` next to the identity keys (ADR-0032
//! amendment of 2026-11-30), and the public names of its proxy, stored as
//! `allowed_hosts` (amendment of 2026-12-26).

use std::fs::File;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::pidfile;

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
    store_key(path, "port", toml::Value::Integer(i64::from(port)))
}

/// The address stored in the `daemon.toml` at `path`, or `None` when the file
/// or its `bind` key does not exist.
pub fn stored_bind(path: &Path) -> Result<Option<IpAddr>> {
    let Some(table) = crate::identity::load_table(path)? else {
        return Ok(None);
    };
    let Some(value) = table.get("bind") else {
        return Ok(None);
    };
    let bind = value
        .as_str()
        .and_then(|text| text.parse().ok())
        .with_context(|| format!("the bind in {} is not an IP address", path.display()))?;
    Ok(Some(bind))
}

/// The address that the daemon of `store` listens on: the `--bind` it was started with, else the
/// stored one, else 127.0.0.1.
pub fn recorded_bind(store: &Path) -> Result<IpAddr> {
    let args = pidfile::read_args_in(store);
    if let Some(bind) = pidfile::flag_value(&args, "--bind").and_then(|b| b.parse().ok()) {
        return Ok(bind);
    }
    let stored = stored_bind(&store.join("daemon.toml"))?;
    Ok(stored.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)))
}

/// Store `bind` as the `bind` key of the `daemon.toml` at `path`, owner-only.
/// Every other key of the file stays as it is.
pub fn store_bind(path: &Path, bind: IpAddr) -> Result<()> {
    store_key(path, "bind", toml::Value::String(bind.to_string()))
}

/// The public names stored in the `daemon.toml` at `path`; empty when none is.
pub fn stored_public_names(path: &Path) -> Result<Vec<String>> {
    let Some(table) = crate::identity::load_table(path)? else {
        return Ok(Vec::new());
    };
    let Some(value) = table.get("allowed_hosts") else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .and_then(|names| {
            let names = names.iter().map(|name| name.as_str().map(str::to_owned));
            names.collect::<Option<Vec<String>>>()
        })
        .with_context(|| format!("the allowed_hosts in {} is not a list", path.display()))
}

/// Store `names` as the public names of the `daemon.toml` at `path`, in place of
/// the stored ones; an empty list removes them.
pub fn store_public_names(path: &Path, names: &[String]) -> Result<()> {
    let names = names
        .iter()
        .map(|name| public_name(name).map(toml::Value::String))
        .collect::<Result<Vec<_>>>()?;
    store_key(path, "allowed_hosts", toml::Value::Array(names))
}

/// The host of `raw`, which may be a whole URL. A wildcard is refused: it would
/// accept the names of other people.
fn public_name(raw: &str) -> Result<String> {
    let name = crate::auth::normalize_declared(raw);
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':');
    if name.is_empty() || !name.chars().all(valid) {
        bail!("{raw:?} is not a host name: give the exact name, for example ralphy.example.com");
    }
    Ok(name)
}

/// Store `value` as the `key` of the `daemon.toml` at `path`, owner-only.
/// Every other key of the file stays as it is.
pub(crate) fn store_key(path: &Path, key: &str, value: toml::Value) -> Result<()> {
    change_key(path, key, |_| value)
}

/// [`store_key`] with the value that `change` makes from the stored one.
pub(crate) fn change_key(
    path: &Path,
    key: &str,
    change: impl FnOnce(Option<toml::Value>) -> toml::Value,
) -> Result<()> {
    change_key_with(path, crate::identity::lock_table, key, change)
}

fn change_key_with(
    path: &Path,
    lock: impl FnOnce(&Path) -> Result<File>,
    key: &str,
    change: impl FnOnce(Option<toml::Value>) -> toml::Value,
) -> Result<()> {
    let _held = lock(path)?;
    let mut table = crate::identity::load_table(path)?.unwrap_or_default();
    let value = change(table.remove(key));
    table.insert(key.to_owned(), value);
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

    /// The file is read once the lock is held, so the key that the writer
    /// before this one saved is kept.
    #[test]
    fn a_changed_key_keeps_what_the_writer_before_it_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        let wait_for_the_other_writer = |path: &Path| {
            store_bind(path, "0.0.0.0".parse()?)?;
            identity::lock_table(path)
        };
        let port = |_| toml::Value::Integer(7261);
        change_key_with(&path, wait_for_the_other_writer, "port", port).unwrap();
        assert_eq!(stored_port(&path).unwrap(), Some(7261));
        let bind = stored_bind(&path).unwrap();
        assert_eq!(bind, Some("0.0.0.0".parse().unwrap()));
    }

    /// Each writer of `daemon.toml` waits for the one that holds the lock.
    #[test]
    fn every_writer_of_the_file_takes_its_lock() {
        type Write = fn(&Path) -> Result<()>;
        let writers: [(&str, Write); 4] = [
            ("store_port", |path| store_port(path, 7261)),
            ("console settings", |path| {
                let store = path.parent().expect("the store");
                crate::console_settings::store(store, [("survey", toml::Value::Boolean(true))])
            }),
            ("baptize", |path| {
                identity::baptize(path, "anvil".into(), "🐙".into()).map(drop)
            }),
            ("save_to", |path| {
                let id = identity::load_from(path)?.context("an identity")?;
                identity::save_to(&id, path)
            }),
        ];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        identity::baptize(&path, "forge".into(), "🐙".into()).unwrap();
        for (name, write) in writers {
            let before = std::fs::read_to_string(&path).unwrap();
            let held = identity::lock_table(&path).unwrap();
            assert!(write(&path).is_err(), "{name} waits for the lock");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "{name}");
            drop(held);
        }
    }

    #[test]
    fn public_names_are_stored_as_hosts_and_replaced_as_a_list() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        assert_eq!(stored_public_names(&path).unwrap(), [""; 0]);
        let given = ["https://Ralphy.Example.com/".to_owned(), "b.example".into()];
        store_public_names(&path, &given).unwrap();
        assert_eq!(
            stored_public_names(&path).unwrap(),
            ["ralphy.example.com", "b.example"]
        );
        for bad in ["*.example.com", "", "https://"] {
            assert!(
                store_public_names(&path, &[bad.to_owned()]).is_err(),
                "{bad}"
            );
        }
        store_public_names(&path, &["c.example".to_owned()]).unwrap();
        assert_eq!(stored_public_names(&path).unwrap(), ["c.example"]);
        store_public_names(&path, &[]).unwrap();
        assert_eq!(stored_public_names(&path).unwrap(), [""; 0]);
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

    #[test]
    fn store_bind_keeps_the_port_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        assert_eq!(stored_bind(&path).unwrap(), None);
        store_port(&path, 7258).unwrap();
        store_bind(&path, "0.0.0.0".parse().unwrap()).unwrap();
        assert_eq!(
            stored_bind(&path).unwrap(),
            Some("0.0.0.0".parse().unwrap())
        );
        assert_eq!(stored_port(&path).unwrap(), Some(7258));
        std::fs::write(&path, "bind = \"nowhere\"\n").unwrap();
        assert!(stored_bind(&path).is_err());
    }
}
