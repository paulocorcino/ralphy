//! The last quota reading of each agent on disk, so a restart keeps it with
//! its time (ADR-0098 D9). One file, written whole and owner-only; it holds
//! percentages, reset times, window and group names and the time of the
//! reading, and nothing else.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use super::fold::Reading;
use super::reading::{Limit, Window};
use crate::dispatch::agent_flag;
use crate::session::Agent;

/// The name of the file in the daemon store.
pub(crate) const FILE: &str = "quota-readings.json";

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    agents: BTreeMap<String, StoredReading>,
}

#[derive(Serialize, Deserialize)]
struct StoredReading {
    taken_at: String,
    limits: Vec<StoredLimit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused_at: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct StoredLimit {
    group: Option<String>,
    window: Window,
    minutes: Option<u32>,
    used_percent: f64,
    resets_at: Option<String>,
}

/// The readings in the file at `path`, by the agent's name on the command
/// line. A file that is missing, cannot be read or has another version gives
/// none; the log line holds no content of the file.
pub(super) fn load(path: &Path) -> BTreeMap<&'static str, Reading> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return BTreeMap::new(),
        Err(_) => {
            tracing::warn!("the stored quota readings could not be read");
            return BTreeMap::new();
        }
    };
    decode(&bytes).unwrap_or_else(|| {
        tracing::warn!("the stored quota readings are ignored: the file is not a version 1 file");
        BTreeMap::new()
    })
}

fn decode(bytes: &[u8]) -> Option<BTreeMap<&'static str, Reading>> {
    let stored: Stored = serde_json::from_slice(bytes).ok()?;
    if stored.version != VERSION {
        return None;
    }
    Some(
        stored
            .agents
            .into_iter()
            .filter_map(|(name, stored)| {
                let agent = Agent::from_query(&name)?;
                Some((agent_flag(agent), reading(stored)?))
            })
            .collect(),
    )
}

fn reading(stored: StoredReading) -> Option<Reading> {
    let limits = stored
        .limits
        .into_iter()
        .map(limit)
        .collect::<Option<Vec<_>>>()?;
    Some(Reading {
        taken_at: ralphy_time::parse_rfc3339(&stored.taken_at).ok()?.0,
        limits,
        refused: stored
            .refused_at
            .and_then(|text| Some(ralphy_time::parse_rfc3339(&text).ok()?.0)),
    })
}

fn limit(stored: StoredLimit) -> Option<Limit> {
    let resets_at = match stored.resets_at.as_deref() {
        Some(text) => Some(ralphy_time::parse_rfc3339(text).ok()?.0),
        None => None,
    };
    Some(Limit {
        group: stored.group,
        window: stored.window,
        minutes: stored.minutes,
        used_percent: stored.used_percent,
        resets_at,
    })
}

/// Write `readings` whole to `path`, owner-only.
pub(super) fn save<'a>(
    path: &Path,
    readings: impl Iterator<Item = (&'static str, &'a Reading)>,
) -> anyhow::Result<()> {
    let stored = Stored {
        version: VERSION,
        agents: readings
            .map(|(name, r)| (name.to_owned(), stored_reading(r)))
            .collect(),
    };
    let bytes = serde_json::to_vec(&stored).context("serializing the quota readings")?;
    crate::owner_only::write_owner_only(path, &bytes)
}

fn stored_reading(reading: &Reading) -> StoredReading {
    StoredReading {
        taken_at: ralphy_time::secs_z(reading.taken_at),
        limits: reading
            .limits
            .iter()
            .map(|l| StoredLimit {
                group: l.group.clone(),
                window: l.window,
                minutes: l.minutes,
                used_percent: l.used_percent,
                resets_at: l.resets_at.map(ralphy_time::secs_z),
            })
            .collect(),
        refused_at: reading.refused.map(ralphy_time::secs_z),
    }
}

#[cfg(test)]
mod tests;
