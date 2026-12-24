//! The lines of `doctor` about the secrets of the daemon store (ADR-0109 D5, D7): the
//! protection level, always, and each secret that does not open.

use std::time::Duration;

use ralphy_daemon::sealed::ProtectionLevel;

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
    /// Each secret that the running daemon says does not open, as it words it. Empty with no
    /// daemon: nothing opens a secret to learn this.
    pub closed: Vec<String>,
}

/// The part of `GET /api/security/state` that lists the secrets that do not open.
#[derive(serde::Deserialize)]
struct StateReply {
    #[serde(default)]
    secrets_closed: Vec<String>,
}

/// The level from the header of the store key, with no daemon needed, and the failures that the
/// running daemon keeps.
pub(super) fn probe() -> Option<SealingFacts> {
    let store = ralphy_daemon::auth::store_dir().ok()?;
    let level = match ralphy_daemon::sealed::protection_level(&store) {
        Ok(Some(level)) => LevelRead::Level(level),
        Ok(None) => LevelRead::NoStoreKey,
        Err(e) => LevelRead::Unreadable(e.to_string()),
    };
    Some(SealingFacts {
        level,
        closed: daemon_closed(),
    })
}

fn daemon_closed() -> Vec<String> {
    let Some(port) = running_daemon_port() else {
        return Vec::new();
    };
    match read_daemon_json::<StateReply>(port, "/api/security/state", Duration::from_secs(3)) {
        Ok(reply) => reply.secrets_closed,
        Err(e) => {
            let error = format!("{e:#}");
            tracing::debug!(error, "could not read the secrets that do not open");
            Vec::new()
        }
    }
}

/// The level line, then one line for each secret that does not open. The level is a warning
/// when nothing protects the files, and never fails `doctor`.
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
        .collect()
}

#[cfg(test)]
mod tests;
