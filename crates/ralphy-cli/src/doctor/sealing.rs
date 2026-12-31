//! The lines of `doctor` about the secrets of the daemon store (ADR-0109 D5, D7): the
//! protection level, always, and each secret that does not open.

use std::path::Path;
use std::time::Duration;

use ralphy_daemon::peer::key::replacement::hosts_left;
use ralphy_daemon::sealed::{ProtectionLevel, SealedError};
use ralphy_daemon::{auth, password, totp};

use crate::daemon::bearer::Answered;

use super::probe::{read_daemon_json, running_daemon_port};
use super::{Tool, ToolLine};

/// What the header of the store key says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LevelRead {
    /// The store has no store key yet: the daemon makes it at its first start.
    NoStoreKey,
    Level(ProtectionLevel),
    /// The header cannot be read.
    Unreadable(String),
}

/// What `doctor` knows about the secrets of this machine's daemon store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SealingFacts {
    pub level: LevelRead,
    /// Each login secret that does not open, then each other secret that the running daemon
    /// says does not open, as it words it.
    pub closed: Vec<String>,
    /// The secret that the first sealing left in clear, and why.
    pub plain: Option<String>,
    /// Each host that can still accept an SSH key that Ralphy replaced.
    pub old_key_hosts: Vec<String>,
}

const LOGIN_CLOSED: &str = "the running daemon cannot open its login secrets yet, so nobody can \
     sign in. It tries again by itself. The log of the daemon says why they do not open";

/// The part of `GET /api/security/state` that lists the secrets that do not open.
#[derive(serde::Deserialize)]
struct StateReply {
    #[serde(default)]
    secrets_closed: Vec<String>,
}

/// The level from the header of the store key, with no daemon needed, and the failures that the
/// running daemon keeps.
pub(super) fn probe() -> Option<SealingFacts> {
    let store = auth::store_dir().ok()?;
    let level = match ralphy_daemon::sealed::protection_level(&store) {
        Ok(Some(level)) => LevelRead::Level(level),
        Ok(None) => LevelRead::NoStoreKey,
        Err(e) => LevelRead::Unreadable(e.to_string()),
    };
    Some(SealingFacts {
        plain: matches!(level, LevelRead::Level(_))
            .then(|| plain_peer_key(&store))
            .flatten(),
        level,
        old_key_hosts: old_key_hosts(&store),
        closed: closed(login_closed(&store), daemon_closed()),
    })
}

/// The peer key of `store` that is still in clear. A key that cannot be read is
/// not said here: a tunnel that uses it says why.
fn plain_peer_key(store: &Path) -> Option<String> {
    ralphy_daemon::peer::key::key_in_clear(store).unwrap_or_else(|e| {
        tracing::debug!(error = %format!("{e:#}"), "could not read the peer key");
        None
    })
}

/// What the record of the replacement of the peer key in `store` says about each host.
fn old_key_hosts(store: &Path) -> Vec<String> {
    let left = match hosts_left(store) {
        Ok(left) => left,
        Err(e) => return vec![format!("the list of hosts cannot be read: {e:#}")],
    };
    let waiting = left.waiting.iter().map(|name| {
        format!(
            "{name} still accepts the old SSH key, because Ralphy did not finish the replacement \
             there. It tries again when the daemon starts and when it connects to {name} again. \
             The log of the daemon says why a try failed"
        )
    });
    let damaged = left.damaged.iter().map(|(name, copy)| {
        format!(
            "Ralphy could not finish a change of the authorized keys file on {name}, so that file \
             can be damaged. The file {copy} on {name} has the whole text. Correct the keys file, \
             then add {name} again"
        )
    });
    let unread = left.unread.iter().map(|file| {
        format!(
            "Ralphy cannot read {file} in its peers folder. It can be a host that still accepts \
             the old SSH key, so the replacement of the key does not end before you correct or \
             delete the file"
        )
    });
    let forgotten = left.forgotten.iter().map(|name| {
        format!(
            "{name} was removed while it did not answer, and it can still accept the old SSH key. \
             Add {name} again, and Ralphy removes the key there"
        )
    });
    waiting
        .chain(damaged)
        .chain(forgotten)
        .chain(unread)
        .collect()
}

/// The login secrets of `store` that do not open in this process.
fn login_closed(store: &Path) -> Vec<String> {
    let failures = [
        auth::load_token_from(&auth::token_path_in(store)).err(),
        totp::load_seed_from(&totp::seed_path_in(store)).err(),
        password::load_from(&password::password_path_in(store)).err(),
    ];
    failures
        .into_iter()
        .flatten()
        .map(|e| match e.downcast_ref::<SealedError>() {
            Some(error) => error.advice(),
            None => format!("a login secret could not be read: {e:#}"),
        })
        .collect()
}

/// `login`, then what the daemon says, each once.
fn closed(mut login: Vec<String>, daemon: Vec<String>) -> Vec<String> {
    for text in daemon {
        if !login.contains(&text) {
            login.push(text);
        }
    }
    login
}

fn daemon_closed() -> Vec<String> {
    let Some(port) = running_daemon_port() else {
        return Vec::new();
    };
    let path = "/api/security/state";
    closed_in(read_daemon_json(port, path, Duration::from_secs(3)))
}

/// What `reply` of the daemon says. While its login is closed it gives no list, only a 503, and
/// the same secrets can open in this process.
fn closed_in(reply: anyhow::Result<StateReply>) -> Vec<String> {
    match reply {
        Ok(reply) => reply.secrets_closed,
        Err(e) if matches!(e.downcast_ref(), Some(Answered(503))) => vec![LOGIN_CLOSED.to_owned()],
        Err(e) => {
            let error = format!("{e:#}");
            tracing::debug!(error, "could not read the secrets that do not open");
            Vec::new()
        }
    }
}

/// The level line, then one line for each secret that does not open or is not
/// sealed, and for each host with an old key. The level is a warning when nothing
/// protects the files, and never fails `doctor`.
pub(super) fn sealing_lines(facts: &SealingFacts) -> Vec<ToolLine> {
    let line = |name: &str, ok: bool, text: String| ToolLine {
        tool: Tool::Sealing,
        name: name.to_owned(),
        ok,
        required: false,
        version: None,
        text,
        fix: None,
    };
    let (ok, text) = match &facts.level {
        LevelRead::Level(level) => (
            *level != ProtectionLevel::OwnerOnly,
            format!("{}: {}", level.words(), level.detail()),
        ),
        LevelRead::NoStoreKey => (
            true,
            "not sealed yet: the daemon seals its secrets at its next start".to_owned(),
        ),
        LevelRead::Unreadable(why) => (false, format!("the store key cannot be read: {why}")),
    };
    std::iter::once(line("secrets", ok, text))
        .chain(
            facts
                .closed
                .iter()
                .map(|text| line("secret that does not open", false, text.clone())),
        )
        .chain(
            facts
                .plain
                .iter()
                .map(|text| line("secret that is not sealed", false, text.clone())),
        )
        .chain(
            facts
                .old_key_hosts
                .iter()
                .map(|text| line("host with an old SSH key", false, text.clone())),
        )
        .collect()
}

#[cfg(test)]
mod tests;
