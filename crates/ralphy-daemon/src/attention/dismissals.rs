//! The dismissals of the attention list (docs/adr/0085 D12): the one fact of
//! the list that the daemon stores. `<store>/attention-dismissed.jsonl` holds
//! one line `{"id","ts","since"}` per dismissed request, appended and never
//! rewritten, so a dismissal holds after a restart and on every device.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::AttentionRequest;
use crate::owner_only;

/// The file name, next to the repo registry in the daemon store.
pub(crate) const FILE: &str = "attention-dismissed.jsonl";

/// One line of the file.
#[derive(serde::Serialize, serde::Deserialize)]
struct Line {
    id: String,
    ts: String,
    /// The `since` of the request. A line of an older daemon has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    since: Option<String>,
}

/// The dismissed request ids, each with the last `since` dismissed, and the
/// file they are kept in.
#[derive(Debug, Default)]
pub(crate) struct Dismissals {
    path: PathBuf,
    ids: HashMap<String, Option<String>>,
}

impl Dismissals {
    /// The dismissals in `path`. A missing file is none; a line that is not
    /// a dismissal is skipped, so one bad line does not lose the others. A
    /// file that cannot be read is logged and read as none.
    pub(crate) fn load(path: PathBuf) -> Self {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "could not read the dismissals");
                String::new()
            }
        };
        let ids = text
            .lines()
            .filter_map(|line| serde_json::from_str::<Line>(line).ok())
            .map(|line| (line.id, line.since))
            .collect();
        Self { path, ids }
    }

    /// The dismissals of the store whose repo registry is `registry_path`.
    pub(crate) fn in_store_of(registry_path: &Path) -> Self {
        Self::load(registry_path.with_file_name(FILE))
    }

    /// Whether a request with this `id` was ever dismissed.
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.ids.contains_key(id)
    }

    /// Whether `request` is dismissed. One that comes back is dismissed only
    /// for the `since` the operator saw.
    pub(crate) fn hides(&self, request: &AttentionRequest) -> bool {
        self.ids.get(&request.id).is_some_and(|since| {
            !request.kind.comes_back() || since.as_deref() == Some(request.since.as_str())
        })
    }

    /// Dismiss `request`: append its line, then keep it. A request already
    /// dismissed writes nothing. `Ok(false)` says so.
    pub(crate) fn dismiss(&mut self, request: &AttentionRequest) -> Result<bool> {
        if self.hides(request) {
            return Ok(false);
        }
        let line = Line {
            id: request.id.clone(),
            ts: ralphy_time::secs_z(jiff::Timestamp::now()),
            since: Some(request.since.clone()),
        };
        let mut bytes = serde_json::to_vec(&line).context("encoding a dismissal")?;
        bytes.push(b'\n');
        owner_only::append_owner_only(&self.path, &bytes)?;
        self.ids.insert(line.id, line.since);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Kind;
    use super::*;

    fn request(kind: Kind, id: &str, since: &str) -> AttentionRequest {
        AttentionRequest {
            id: id.to_owned(),
            kind,
            vendor: String::new(),
            console: None,
            name: None,
            repo: None,
            run: None,
            issue: None,
            since: since.to_owned(),
            detail: None,
            dismissable: true,
        }
    }

    #[test]
    fn a_problem_that_starts_again_is_listed_again() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join(FILE);
        let (first, second) = ("2026-12-29T10:00:00Z", "2026-12-29T11:00:00Z");
        let memory = |since| request(Kind::MemoryShort, "machine-memory", since);
        let issue = |since| request(Kind::RunFinished, "issue:1:71", since);
        let mut dismissals = Dismissals::load(path.clone());
        assert!(dismissals.dismiss(&memory(first)).expect("stored"));
        assert!(!dismissals.dismiss(&memory(first)).expect("a no-op"));
        dismissals.dismiss(&issue(first)).expect("stored");

        let mut again = Dismissals::load(path);
        assert!(
            again.hides(&memory(first)),
            "the same problem stays cleared"
        );
        assert!(!again.hides(&memory(second)), "a new one is shown");
        assert!(again.hides(&issue(second)), "an issue of a run ended once");
        assert!(again.dismiss(&memory(second)).expect("stored"));
        assert!(again.hides(&memory(second)));
    }

    #[test]
    fn a_bad_line_is_skipped_and_the_others_are_kept() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "{\"id\":\"issue:20261028-100000:71\",\"ts\":\"2026-10-28T13:00:00Z\"}\n\
             not json\n\
             {\"id\":\"issue:20261028-100000:72\",\"ts\":\"2026-10-28T13:00:01Z\"}\n",
        )
        .expect("write the file");
        let dismissals = Dismissals::load(path);
        assert!(dismissals.contains("issue:20261028-100000:71"));
        assert!(dismissals.contains("issue:20261028-100000:72"));
        assert_eq!(dismissals.ids.len(), 2);
    }
}
