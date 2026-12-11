//! The snapshot document (ADR-0047 §5) and where it lives on disk (§3).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The document version this build writes and is willing to read.
///
/// Change within a version is additive only; a reader that meets a higher `v`
/// refuses the document rather than guessing (ADR-0047 §6).
pub const SNAPSHOT_VERSION: u32 = 1;

/// A run's `RunState` projected at a moment in time — the panel's view of a run.
///
/// Every field EXCEPT `v` carries `#[serde(default)]`, so a reader parses a
/// newer document permissively within its version, ignoring what it does not
/// know. `v` deliberately has no default: a document that cannot state its own
/// version is malformed, not version 0 ([`crate::list_runs`] classifies it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSnapshot {
    pub v: u32,
    #[serde(default)]
    pub runid: String,
    /// The publishing process. An identity fact, not a liveness assertion —
    /// the reader classifies it (ADR-0047 §7).
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub plan_agent: String,
    #[serde(default)]
    pub exec_agent: String,
    #[serde(default)]
    pub started_at: String,
    /// Repo-relative path of the run's plan, never its text (ADR-0047 §5).
    #[serde(default)]
    pub plan_path: String,
    #[serde(default)]
    pub queue: QueueBlock,
    #[serde(default)]
    pub issues: Vec<IssueBlock>,
    #[serde(default)]
    pub phase: PhaseBlock,
    /// The active issue's plan steps, so the panel renders accumulated progress
    /// instead of re-deriving it from an event feed (ADR-0047 §A1).
    #[serde(default)]
    pub plan: PlanBlock,
    /// The tokens of each finished phase, per issue, plan then execute. Additive
    /// within `v: 1`: absent when empty and in an older document.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<PhaseTokens>,
}

/// The tokens one finished phase (`plan` or `execute`) spent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseTokens {
    #[serde(default)]
    pub issue: Option<u64>,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
}

/// The plan the run is working, keyed by the issue it belongs to: between issues
/// `plan.md` still holds the PREVIOUS issue's plan, so a reader that trusted the
/// steps alone would attribute them to the wrong issue (ADR-0047 §A3).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanBlock {
    #[serde(default)]
    pub issue: Option<u64>,
    #[serde(default)]
    pub steps: Vec<PlanStepBlock>,
}

/// One checkbox step: its normalized identity text and its `open`/`checked`/
/// `noticed` status — the same vocabulary the `plan.step` events ship.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanStepBlock {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QueueBlock {
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub order: Vec<u64>,
    #[serde(default)]
    pub stop_before: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IssueBlock {
    #[serde(default)]
    pub number: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub blocked_by: Vec<u64>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub budget_min: Option<u64>,
    /// Whether the idle watchdog stopped this issue's agent (docs/adr/0038).
    /// Additive within `v: 1`: absent when false and in an older document.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub idle_reaped: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PhaseBlock {
    #[serde(default)]
    pub active: Option<u64>,
    #[serde(default)]
    pub state: String,
    /// When the CURRENT phase began — RFC 3339 with local offset, the shape
    /// [`RunSnapshot::started_at`] and the run lock already use.
    ///
    /// Restamped only by a phase change, so a reader counts from a fixed anchor:
    /// the clock survives every other rewrite of this document and a browser
    /// reload, and a reader that arrives mid-phase gets the true elapsed time
    /// instead of counting from when it started looking. Additive within `v: 1`
    /// (ADR-0047 §6) — a document from an older build parses as `None`, and a
    /// reader must render nothing rather than invent a zero.
    ///
    /// The projection cannot fill this (it is pure over the fold, which has no
    /// clock): the snapshot writer stamps it, because it is the one component
    /// that sees a TRANSITION rather than a state.
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub sleep: Option<SleepBlock>,
    #[serde(default)]
    pub final_summary: Option<String>,
    /// The agent's own hook-reported state (ADR-0059 §2), additive within
    /// `v: 1`: absent from an older writer and from a vendor without hooks,
    /// and a reader renders nothing for it rather than guessing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentBlock>,
}

/// `phase.agent`: `state` is one of `working`, `waiting`, `done`, `unknown`;
/// `since` the hook event's RFC 3339 timestamp; `detail` what a `waiting`
/// agent asks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentBlock {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub since: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SleepBlock {
    #[serde(default)]
    pub reset: Option<String>,
    /// Unix seconds, so the browser computes its own countdown.
    #[serde(default)]
    pub target_epoch: i64,
}

impl Default for RunSnapshot {
    fn default() -> Self {
        Self {
            v: SNAPSHOT_VERSION,
            runid: String::new(),
            pid: 0,
            title: String::new(),
            repo: String::new(),
            branch: String::new(),
            plan_agent: String::new(),
            exec_agent: String::new(),
            started_at: String::new(),
            plan_path: String::new(),
            queue: QueueBlock::default(),
            issues: Vec::new(),
            phase: PhaseBlock::default(),
            plan: PlanBlock::default(),
            tokens: Vec::new(),
        }
    }
}

/// `<repo>/.ralphy/runstate` — deliberately not `.ralphy/runs/`, which is keyed
/// by stamp rather than `runid` (ADR-0047 §3).
pub fn snapshot_dir(repo_root: &Path) -> PathBuf {
    repo_root.join(".ralphy").join("runstate")
}

/// `<repo>/.ralphy/runstate/<runid>.json`.
pub fn snapshot_path(repo_root: &Path, runid: &str) -> PathBuf {
    snapshot_dir(repo_root).join(format!("{runid}.json"))
}

/// `<run_dir>/snapshot.json`: the last document of a finished run, kept in
/// its run folder (`<repo>/.ralphy/runs/<stamp>/`). The run writes it when it
/// ends, before the live document is removed, so the daemon can still read
/// what the run finished with (docs/adr/0085 D11). A run folder lives until
/// the run-folder pruning removes it; the live document never outlives its run.
pub fn final_snapshot_path(run_dir: &Path) -> PathBuf {
    run_dir.join("snapshot.json")
}

/// `<repo>/.ralphy/runstate/<runid>.stop` — the cooperative-stop sentinel
/// (docs/adr/0054). Written by `ralphy stop`, noticed by the run's own snapshot
/// tick, removed by the run at exit.
///
/// It shares the snapshot directory because that is the only place a run is
/// already addressable by `runid`, and it is scoped to the runid so a sentinel
/// that outlives its run is INERT for the next one. `.stop` rather than `.json`
/// is load-bearing: [`crate::list_runs`] skips every non-`.json` entry, so the
/// sentinel is invisible to the reader by construction rather than by a filter
/// someone has to remember.
pub fn stop_path(repo_root: &Path, runid: &str) -> PathBuf {
    snapshot_dir(repo_root).join(format!("{runid}.stop"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_path_is_runid_keyed_under_runstate() {
        let p = snapshot_path(Path::new("/repo"), "01ABC");
        assert_eq!(p, Path::new("/repo/.ralphy/runstate/01ABC.json"));
    }

    #[test]
    fn plan_block_parses_and_is_absent_by_default() {
        let snap: RunSnapshot = serde_json::from_str(concat!(
            r#"{"v":1,"plan":{"issue":7,"steps":[{"text":"a","status":"checked"}]},"#,
            r#""tomorrows_field":1}"#,
        ))
        .unwrap();
        assert_eq!(snap.plan.issue, Some(7));
        assert_eq!(snap.plan.steps[0].status, "checked");
        assert_eq!(snap.plan.steps[0].text, "a");

        let bare: RunSnapshot = serde_json::from_str(r#"{"v":1}"#).unwrap();
        assert_eq!(
            bare.plan,
            PlanBlock::default(),
            "a document without the block still parses"
        );
        // The block is additive within v = 1 (ADR-0047 §A1): no version bump.
        assert_eq!(SNAPSHOT_VERSION, 1);
    }

    /// An older document parses: every field it does not carry takes its
    /// default. A document written before the phase anchor existed parses as
    /// "no anchor", and the reader then draws no clock.
    #[test]
    fn missing_fields_parse_permissively() {
        // (case, document, expected phase state)
        let rows: [(&str, &str, &str); 2] = [
            ("only v", r#"{"v":1}"#, ""),
            (
                "phase without the anchor",
                r#"{"v":1,"phase":{"state":"executing","active":71}}"#,
                "executing",
            ),
        ];
        for (case, doc, state) in rows {
            let snap: RunSnapshot =
                serde_json::from_str(doc).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert!(snap.issues.is_empty(), "{case}: issues");
            assert_eq!(snap.phase.state, state, "{case}: phase state");
            assert_eq!(snap.phase.since, None, "{case}: no anchor, no clock");
        }
    }

    /// An issue the idle watchdog reaped says so, and survives a write and a
    /// read; an issue it did not reap writes no field at all.
    #[test]
    fn an_idle_reap_round_trips_on_its_issue() {
        let snap = RunSnapshot {
            issues: vec![
                IssueBlock {
                    number: 71,
                    idle_reaped: true,
                    ..IssueBlock::default()
                },
                IssueBlock {
                    number: 72,
                    ..IssueBlock::default()
                },
            ],
            ..RunSnapshot::default()
        };
        let text = serde_json::to_string(&snap).unwrap();
        let wire: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(wire["issues"][0]["idle_reaped"], true, "{wire}");
        assert!(wire["issues"][1].get("idle_reaped").is_none(), "{wire}");
        let back: RunSnapshot = serde_json::from_str(&text).unwrap();
        assert_eq!(back, snap);
    }

    /// The page reads these six keys by name: a rename here breaks it silently.
    #[test]
    fn phase_tokens_serialize_under_the_keys_the_page_reads() {
        let wire = serde_json::to_value(PhaseTokens::default()).unwrap();
        let mut keys: Vec<&str> = wire
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "cache_read",
                "cache_write",
                "input",
                "issue",
                "output",
                "phase"
            ]
        );
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let snap: RunSnapshot =
            serde_json::from_str(r#"{"v":1,"runid":"X","tomorrows_field":{"a":1}}"#).unwrap();
        assert_eq!(snap.runid, "X");
    }
}
