//! The public names `daemon install` stores for a daemon behind a proxy
//! (ADR-0032 amendment of 2026-12-26).

use std::path::Path;

use anyhow::{bail, Context, Result};
use ralphy_daemon::{auth, listen};

use super::super::shared_host;

/// What the flags of `daemon install` ask for.
pub(super) enum Change<'a> {
    Keep,
    Replace(&'a [String]),
    Remove,
}

impl<'a> Change<'a> {
    pub(super) fn from_flags(names: &'a [String], remove: bool) -> Change<'a> {
        match (names, remove) {
            (_, true) => Change::Remove,
            ([], false) => Change::Keep,
            (names, false) => Change::Replace(names),
        }
    }
}

/// Apply `change` to `store`, and return whether the stored names are others
/// now. The login is turned on first, so a name is never stored without it,
/// and it stays on when the names go: a proxy may still forward.
pub(super) fn settle(store: &Path, change: &Change<'_>) -> Result<bool> {
    let toml = store.join("daemon.toml");
    let before = listen::stored_public_names(&toml)?;
    match change {
        Change::Keep => return Ok(false),
        Change::Remove if before.is_empty() => return Ok(false),
        Change::Remove => listen::store_public_names(&toml, &[]),
        Change::Replace(names) => {
            if !shared_host::can_require_login(store)? {
                bail!(
                    "a daemon with a public name requires a login, but no authenticator is set \
                     up: run `ralphy daemon setup` first"
                );
            }
            auth::set_require_login_in(store, true).context("turning on the required login")?;
            listen::store_public_names(&toml, names)
        }
    }
    .context("storing the public names of the daemon")?;
    Ok(listen::stored_public_names(&toml)? != before)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> [String; 1] {
        ["ralphy.example.com".to_owned()]
    }

    fn stored(store: &Path) -> Vec<String> {
        listen::stored_public_names(&store.join("daemon.toml")).unwrap()
    }

    #[test]
    fn a_public_name_on_a_new_store_turns_the_login_on_and_keeps_the_setup_pending() {
        let store = tempfile::tempdir().unwrap();
        assert!(settle(store.path(), &Change::Replace(&names())).unwrap());
        assert!(!settle(store.path(), &Change::Replace(&names())).unwrap());
        assert!(!settle(store.path(), &Change::Keep).unwrap());
        ralphy_daemon::setup::first_start(store.path(), "host").unwrap();
        assert_eq!(stored(store.path()), names(), "the first start keeps it");
        assert!(shared_host::login_ready(store.path()).unwrap());

        assert!(settle(store.path(), &Change::Remove).unwrap());
        assert_eq!(stored(store.path()), [""; 0]);
        assert!(auth::require_login_enabled_in(store.path()));
    }

    #[test]
    fn a_public_name_is_refused_when_nobody_could_log_in() {
        let store = tempfile::tempdir().unwrap();
        ralphy_daemon::setup::first_start(store.path(), "host").unwrap();
        ralphy_daemon::setup::finish(store.path()).unwrap();
        let refused = settle(store.path(), &Change::Replace(&names())).unwrap_err();
        assert!(refused.to_string().contains("ralphy daemon setup"));
        assert_eq!(stored(store.path()), [""; 0]);
        assert!(!auth::require_login_enabled_in(store.path()));
    }
}
