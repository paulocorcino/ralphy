//! The Grok Build module of the usage scan (ADR-0033 §2/§6, ADR-0114 D11).
//! `<home>/agent-host/sessions/<id>/usage.json` holds the sum of the session by
//! model, resumed turns and subagents included; `meta.json` beside it holds the
//! workspace. Measured on Grok Build 2.0.31: the folder of a subagent has no
//! `usage.json`, and neither has a session whose first turn did not end.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::{GrokScan, InteractiveRecord, Tokens};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageFile {
    updated_at: String,
    session: SessionUsage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionUsage {
    /// Missing in a session that made no model call.
    #[serde(default)]
    model_usage: BTreeMap<String, Counts>,
}

#[derive(Deserialize)]
struct Counts {
    /// Holds the cached tokens too.
    #[serde(rename = "inputTokens")]
    input: u64,
    #[serde(rename = "outputTokens")]
    output: u64,
    #[serde(rename = "cachedReadTokens", default)]
    cache_read: u64,
    #[serde(rename = "cacheCreationTokens", default)]
    cache_creation: u64,
}

impl Counts {
    fn tokens(&self) -> Tokens {
        let cached = self.cache_read.saturating_add(self.cache_creation);
        Tokens {
            input: self.input.saturating_sub(cached),
            output: self.output,
            cache_read: self.cache_read,
            cache_creation: self.cache_creation,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    created_at_ms: Option<i64>,
    #[serde(default)]
    workspace_paths: Vec<String>,
}

/// Scan one Grok Build home into records, one per session × model. A missing
/// store gives no record; a file that cannot be read is left out, and the whole
/// scan writes one log line for it.
pub fn scan_grok(input: &GrokScan<'_>) -> Vec<InteractiveRecord> {
    let root = input.home.join("agent-host").join("sessions");
    let sessions = match fs::read_dir(&root) {
        Ok(sessions) => sessions,
        Err(error) => {
            log_unread(&root, &error);
            return Vec::new();
        }
    };
    let mut emails = HashMap::new();
    let mut records = Vec::new();
    let mut broken = Vec::new();
    for session in sessions.flatten() {
        let id = session.file_name().to_string_lossy().into_owned();
        if input.run_session_ids.contains(&id) {
            continue;
        }
        match session_records(input, &mut emails, &session.path(), &id) {
            Ok(found) => records.extend(found),
            Err(error) => broken.push(format!("{id}: {error}")),
        }
    }
    if let Some(first) = broken.first() {
        tracing::warn!(count = broken.len(), %first, "left out Grok Build sessions it cannot read");
    }
    crate::since::retain_since(&mut records, input.since);
    records
}

/// A machine without Grok Build is the usual case, so a missing store is not a
/// warning.
fn log_unread(root: &Path, error: &std::io::Error) {
    if error.kind() == ErrorKind::NotFound {
        tracing::debug!(path = %root.display(), "no Grok Build sessions on this machine");
    } else {
        tracing::warn!(path = %root.display(), %error, "cannot read the Grok Build sessions");
    }
}

fn session_records(
    input: &GrokScan<'_>,
    emails: &mut HashMap<String, Option<String>>,
    dir: &Path,
    id: &str,
) -> std::io::Result<Vec<InteractiveRecord>> {
    let Some(usage) = read_json::<UsageFile>(&dir.join("usage.json"))? else {
        return Ok(Vec::new());
    };
    let meta: Meta = read_json(&dir.join("meta.json"))?.unwrap_or_default();
    let repo = meta
        .workspace_paths
        .iter()
        .find_map(|path| crate::attribution::find_repo(input.repos, path));
    let (project, actor_email) = crate::attribution::project_and_actor(repo, emails);
    let last_ts = utc(&usage.updated_at);
    let first_ts = meta
        .created_at_ms
        .and_then(|ms| ralphy_time::Timestamp::from_millisecond(ms).ok())
        .map_or_else(
            || last_ts.clone(),
            |t| ralphy_time::rfc3339(t, ralphy_time::Offset::UTC),
        );
    let records = usage.session.model_usage.iter();
    Ok(records
        .map(|(model, counts)| InteractiveRecord {
            agent: "grok".to_owned(),
            model: model.clone(),
            session_id: id.to_owned(),
            project: project.clone(),
            actor_email: actor_email.clone(),
            tokens: Some(counts.tokens()),
            first_ts: first_ts.clone(),
            last_ts: last_ts.clone(),
            lower_bound: false,
        })
        .collect())
}

/// The JSON of `path`; `None` when there is no such file.
fn read_json<T: DeserializeOwned>(path: &Path) -> std::io::Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// `text` as the other scans write a time; a time that does not parse stays as
/// it is.
fn utc(text: &str) -> String {
    text.parse::<ralphy_time::Timestamp>().map_or_else(
        |_| text.to_owned(),
        |t| ralphy_time::rfc3339(t, ralphy_time::Offset::UTC),
    )
}

#[cfg(test)]
pub(crate) mod tests;
