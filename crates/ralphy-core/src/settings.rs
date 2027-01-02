//! Per-repo operator configuration (ADR-0010).
//!
//! [`Settings`] is persisted to `<repo>/.ralphy/settings.json`. Unknown keys
//! are tolerated and round-tripped via `#[serde(flatten)]` so an older binary
//! never silently drops a key written by a newer one.
//!
//! The store holds only agent-agnostic keys. Each adapter's settings live in a
//! top-level section named after the adapter, kept as raw JSON in `extra` and
//! (de)serialized by the adapter's own typed struct through
//! [`Settings::agent_settings`] / [`Settings::set_agent_settings`] — the core
//! never interprets a section's contents (ADR-0002 amendment, #79).

use std::fs;
use std::io::ErrorKind;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Map;

use crate::Workspace;

mod write;

/// The per-repo verify-gate default (ADR-0011). `command` is the fallback verify
/// command used when a plan's `## Verify` section is absent or empty — a single
/// command line, tokenized into argv (no shell). `None` leaves the gate
/// unconfigured, so an unspecified plan closes on the self-report with a loud warn.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerifySettings {
    /// The fallback verify command (`verify.command`). One command line; the
    /// runner tokenizes it into argv and runs it directly. `None` → no fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The gate's own time budget in minutes (`verify.timeout_minutes`).
    /// `None` → [`crate::VERIFY_GATE_FALLBACK_MINUTES`]. The gate used to borrow
    /// the per-issue cap, which broke the moment that cap became opt-in and
    /// `0`-by-default: a verify command needs a finite, well-defined timeout, so
    /// it owns its clock (docs/adr/0038, amending ADR-0011).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_minutes: Option<u64>,
    /// When `true`, an issue whose verify resolution lands on no gate at all
    /// (no `## Verify` in the plan AND no `verify.command` fallback) is NOT
    /// closed on the agent's self-report: it is labeled `ready-for-human` and
    /// left open, and the run continues (ADR-0015). `None`/`false` keeps the
    /// ADR-0011 behavior — close with a loud warning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_verify_gate: Option<bool>,
}

/// Agent-agnostic queue defaults: the persisted `--assignee` filter
/// (`queue.assignee` — when set, bare `run`/`issues` build the queue only from
/// issues the login is among the assignees of; `None` → no default filter) and
/// the comment-trust opt-out (`queue.trust_all_comments`).
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// When `true`, every issue comment reaches the planner and the blocked-by
    /// gate whoever wrote it. `None`/`false` keeps only comments whose author
    /// is an owner, member or collaborator of the repo
    /// (`ralphy_core::github::TRUSTED_ASSOCIATIONS`): a labelled issue on a
    /// public repo is otherwise a prompt anyone with a GitHub account can
    /// append to. Turn on for a private repo where everyone who can comment
    /// is a collaborator anyway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_all_comments: Option<bool>,
}

/// What a new worktree carries over from the primary tree (ADR-0063 §6 as
/// amended, ADR-0058 §4): `worktree.copy` lists gitignored paths to COPY
/// (`.env`, `.vscode/`), `worktree.share` lists gitignored directories to
/// LINK (`node_modules`, `target`). Both warn-only, both relative to the
/// repository root. `config set` takes the names separated by commas.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeSettings {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub share: Vec<String>,
    /// `worktree.allow_outside`: a tree outside the repo root may be made and
    /// removed. Off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_outside: Option<bool>,
}

impl WorktreeSettings {
    pub fn is_empty(&self) -> bool {
        self.copy.is_empty() && self.share.is_empty() && self.allow_outside.is_none()
    }

    /// Whether `worktree.allow_outside` is on; off when unset.
    pub fn allow_outside(&self) -> bool {
        self.allow_outside.unwrap_or(false)
    }
}

/// The `runs.*` keys: what a repo decides for each of its runs.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunsSettings {
    /// How many run folders the repo keeps: `None` means
    /// [`crate::DEFAULT_RUNS_KEEP`], `Some(0)` keeps every folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<u64>,
    /// The agent of a run may run `git push` (ADR-0093 D7); off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_push_i_understand_the_risk: Option<bool>,
}

impl RunsSettings {
    pub fn is_empty(&self) -> bool {
        self.keep.is_none() && self.agent_push_i_understand_the_risk.is_none()
    }

    /// Whether the agent of a run may push.
    pub fn agent_push(&self) -> bool {
        self.agent_push_i_understand_the_risk.unwrap_or(false)
    }
}

/// How the workbench reads a file that is neither BOM-marked, UTF-16-shaped
/// nor valid UTF-8 (`files.encoding`, ADR-0036 amendment 2026-09-22): a WHATWG
/// encoding label, decoded by the daemon, `None` → `windows-1252`. Validated
/// where it is consumed — the daemon owns the decoder and the CLI does not
/// carry one — so an unknown label here is the default plus a daemon warning,
/// never a refusal at `config set`.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilesSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// The largest file the workbench may upload, in MiB (`files.upload_max_mb`,
    /// ADR-0036 amendment 2026-10-19). `None` → 25; the daemon reads a value
    /// above 1024 as 1024.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_max_mb: Option<u64>,
}

impl FilesSettings {
    pub fn is_empty(&self) -> bool {
        self.encoding.is_none() && self.upload_max_mb.is_none()
    }
}

/// The full settings store. Fields are additive across releases; unknown keys
/// are preserved by the `extra` flatten so an older binary's `save` does not
/// silently drop a future peer's keys. Per-agent sections (e.g. a vendor's
/// model/effort defaults) also live in `extra` — see [`Settings::agent_settings`].
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Agent-agnostic base branch default (`--base-branch`). `None` → hardcoded
    /// `origin/main`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// Agent-agnostic branch-mode default (`--branch-mode`), stored as the
    /// lowercase canonical string `"new"`/`"current"`. `None` → hardcoded `new`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_mode: Option<String>,
    /// Agent-agnostic Remote-Control default (`--remote-control` /
    /// `--no-remote-control`). `None` → OFF (`false`); only the Claude adapter
    /// reads this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_control: Option<bool>,
    /// Agent-agnostic idle watchdog default (`--idle-minutes`): reap a child
    /// that has made no progress for this long. `None` → each execution path's
    /// own default ([`crate::DEFAULT_IDLE_MINUTES`] /
    /// [`crate::DEFAULT_INTERACTIVE_IDLE_MINUTES`]); `Some(0)` disables it.
    ///
    /// Top-level rather than under an agent section on purpose: liveness is a
    /// property of driving *any* child, and the per-issue cap's mistake of
    /// living under `claude.*` while governing every adapter is not one to copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_minutes: Option<u64>,
    /// The runner-enforced verify gate's per-repo fallback (ADR-0011).
    #[serde(default)]
    pub verify: VerifySettings,
    /// Agent-agnostic queue defaults (`queue.assignee`).
    #[serde(default)]
    pub queue: QueueSettings,
    /// Worktree carry-over (`worktree.copy` / `worktree.share`). Omitted when
    /// empty so a saved file keeps its pre-carry-over shape.
    #[serde(default, skip_serializing_if = "WorktreeSettings::is_empty")]
    pub worktree: WorktreeSettings,
    /// The choices for each run (`runs.*`). Omitted when unset so a saved file
    /// keeps its shape.
    #[serde(default, skip_serializing_if = "RunsSettings::is_empty")]
    pub runs: RunsSettings,
    /// The workbench's fallback text encoding (`files.encoding`). Omitted when
    /// unset so a saved file keeps its shape.
    #[serde(default, skip_serializing_if = "FilesSettings::is_empty")]
    pub files: FilesSettings,
    #[serde(flatten)]
    pub extra: Map<String, serde_json::Value>,
}

impl Settings {
    /// Load settings from `<repo>/.ralphy/settings.json`.
    /// Returns [`Settings::default`] when the file is absent (out-of-the-box state).
    pub fn load(ws: &Workspace) -> Result<Settings> {
        let path = ws.settings_path();
        match fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// Write settings to `<repo>/.ralphy/settings.json`, creating the
    /// `.ralphy/` directory if needed. To change a stored key, call
    /// [`Settings::update`], which loses no change of another writer.
    pub fn save(&self, ws: &Workspace) -> Result<()> {
        let dir = ws.ralphy_dir();
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = ws.settings_path();
        let text = serde_json::to_string_pretty(self).context("serializing settings")?;
        write::write_whole(&path, text.as_bytes())
    }

    /// Deserialize one agent's settings section — a top-level key in the
    /// settings file named after the adapter — into the adapter's own typed
    /// struct. An absent section yields `T::default()`. Unknown keys *inside*
    /// a section are ignored on load (as they were when the sections were
    /// typed fields here), so a typed re-save preserves today's behavior.
    pub fn agent_settings<T: serde::de::DeserializeOwned + Default>(
        &self,
        section: &str,
    ) -> Result<T> {
        match self.extra.get(section) {
            Some(v) => serde_json::from_value(v.clone())
                .with_context(|| format!("parsing settings section '{section}'")),
            None => Ok(T::default()),
        }
    }

    /// Serialize an adapter's typed settings struct back into its section.
    /// The section key is written even when the struct is all-default; callers
    /// that want an absent key should remove it from `extra` instead.
    pub fn set_agent_settings<T: Serialize>(&mut self, section: &str, value: &T) -> Result<()> {
        let v = serde_json::to_value(value)
            .with_context(|| format!("serializing settings section '{section}'"))?;
        self.extra.insert(section.to_owned(), v);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::remove_scratch;
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(0);

    fn tmp_ws(name: &str) -> (Workspace, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "ralphy-settings-{}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed),
            name
        ));
        fs::create_dir_all(&dir).unwrap();
        let ws = Workspace::new(&dir);
        (ws, dir)
    }

    /// A stand-in for an adapter's typed settings slice; the core only ever
    /// sees the section as raw JSON.
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct FakeAgentSettings {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    }

    #[test]
    fn round_trip_set_and_unset() {
        let (ws, dir) = tmp_ws("round-trip");

        // Default load on missing file: no section, so the typed view defaults.
        let s = Settings::load(&ws).unwrap();
        let a: FakeAgentSettings = s.agent_settings("agent_x").unwrap();
        assert_eq!(a.model, None);

        // Set a model in the section, save, reload.
        let mut s = s;
        s.set_agent_settings(
            "agent_x",
            &FakeAgentSettings {
                model: Some("model-1".into()),
            },
        )
        .unwrap();
        s.save(&ws).unwrap();
        let reloaded = Settings::load(&ws).unwrap();
        let a: FakeAgentSettings = reloaded.agent_settings("agent_x").unwrap();
        assert_eq!(a.model.as_deref(), Some("model-1"));

        // Clear the model, save, reload.
        let mut s = reloaded;
        s.set_agent_settings("agent_x", &FakeAgentSettings { model: None })
            .unwrap();
        s.save(&ws).unwrap();
        let reloaded = Settings::load(&ws).unwrap();
        let a: FakeAgentSettings = reloaded.agent_settings("agent_x").unwrap();
        assert_eq!(a.model, None);

        // A malformed section is a section-level error, not a load failure.
        fs::write(ws.settings_path(), r#"{"agent_x":"not-an-object"}"#).unwrap();
        let s = Settings::load(&ws).unwrap();
        let err = s
            .agent_settings::<FakeAgentSettings>("agent_x")
            .unwrap_err();
        assert!(err.to_string().contains("agent_x"), "got: {err}");

        remove_scratch(&dir);
    }

    #[test]
    fn typed_keys_default_unset_and_round_trip() {
        type Get = fn(&Settings) -> String;
        type Set = fn(&mut Settings);
        // (case, read the key as Debug text, set the key, expected once set)
        // Unset `require_verify_gate` means `false` to the runner; unset
        // `trust_all_comments` keeps the comment filter on.
        let rows: [(&str, Get, Set, &str); 3] = [
            (
                "verify-require-gate",
                |s| format!("{:?}", s.verify.require_verify_gate),
                |s| s.verify.require_verify_gate = Some(true),
                "Some(true)",
            ),
            (
                "queue-assignee",
                |s| format!("{:?}", s.queue.assignee),
                |s| s.queue.assignee = Some("@me".into()),
                "Some(\"@me\")",
            ),
            (
                "queue-trust-all-comments",
                |s| format!("{:?}", s.queue.trust_all_comments),
                |s| s.queue.trust_all_comments = Some(true),
                "Some(true)",
            ),
        ];
        for (case, get, set, want) in rows {
            let (ws, dir) = tmp_ws(case);
            let mut s = Settings::load(&ws).unwrap();
            assert_eq!(get(&s), "None", "{case}: unset out of the box");
            set(&mut s);
            s.save(&ws).unwrap();
            let reloaded = Settings::load(&ws).unwrap();
            assert_eq!(get(&reloaded), want, "{case}: round trip");
            remove_scratch(&dir);
        }
    }

    /// `worktree.copy`/`worktree.share` round-trip, default empty, and an
    /// empty section is not written — the saved shape is unchanged for a repo
    /// that never set them.
    #[test]
    fn worktree_carry_over_round_trips_and_defaults_empty() {
        let (ws, dir) = tmp_ws("worktree-carry");
        let s = Settings::load(&ws).unwrap();
        assert!(s.worktree.is_empty());
        s.save(&ws).unwrap();
        let text = fs::read_to_string(ws.settings_path()).unwrap();
        assert!(
            !text.contains("worktree"),
            "empty section not written: {text}"
        );

        let mut s = s;
        s.worktree.copy = vec![".env".into(), ".vscode/".into()];
        s.worktree.share = vec!["node_modules".into()];
        s.save(&ws).unwrap();
        let reloaded = Settings::load(&ws).unwrap();
        assert_eq!(reloaded.worktree.copy, vec![".env", ".vscode/"]);
        assert_eq!(reloaded.worktree.share, vec!["node_modules"]);
        assert!(!reloaded.extra.contains_key("worktree"), "typed, not extra");
        remove_scratch(&dir);
    }

    #[test]
    fn allow_outside_defaults_to_off() {
        let (ws, dir) = tmp_ws("allow-outside");
        fs::create_dir_all(ws.ralphy_dir()).unwrap();
        fs::write(ws.settings_path(), r#"{"worktree":{"copy":[".env"]}}"#).unwrap();
        let s = Settings::load(&ws).unwrap();
        assert!(!s.worktree.allow_outside());
        assert!(!s.worktree.is_empty());

        let mut s = s;
        s.worktree.allow_outside = Some(true);
        s.save(&ws).unwrap();
        assert!(Settings::load(&ws).unwrap().worktree.allow_outside());
        remove_scratch(&dir);
    }

    #[test]
    fn unknown_key_tolerance() {
        let (ws, dir) = tmp_ws("unknown-key");
        // Write a settings file containing an agent section and an unknown peer key.
        let raw = r#"{"agent_x":{"model":"x"},"future_key":123}"#;
        fs::create_dir_all(ws.ralphy_dir()).unwrap();
        fs::write(ws.settings_path(), raw).unwrap();

        // Load succeeds and the typed view surfaces the section's model.
        let s = Settings::load(&ws).unwrap();
        let a: FakeAgentSettings = s.agent_settings("agent_x").unwrap();
        assert_eq!(a.model.as_deref(), Some("x"));

        // Save and re-read the raw file — `future_key` must survive.
        s.save(&ws).unwrap();
        let back = fs::read_to_string(ws.settings_path()).unwrap();
        assert!(
            back.contains("future_key"),
            "flatten must preserve unknown keys; got:\n{back}"
        );

        remove_scratch(&dir);
    }
}
