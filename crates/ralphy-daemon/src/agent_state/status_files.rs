//! The files one console's hooks need.

use std::path::{Path, PathBuf};

use ralphy_proc_util::hook_form::HookCommand;
use ralphy_proc_util::opencode::OpenCodeMajor;

use super::console_hooks::settings_document;
use super::grok::OpenSessions;
use super::{copilot, opencode, HookVendor};
use crate::session::Agent;

/// The files one console's hooks need, under `<store>/sessions/`: the
/// settings file a Claude console is launched with, and the status file the
/// hooks append to. A Codex console takes its hooks as arguments, so it has
/// no settings file. An `OpenCode` console has the state plugin instead: a
/// file for 1.x and a folder for 2.x. A Copilot console has a plugin folder.
/// The files are the session's and go with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusFiles {
    pub vendor: HookVendor,
    pub settings: Option<PathBuf>,
    pub status: PathBuf,
    /// The state plugin an `OpenCode` console loads.
    pub plugin: Option<PathBuf>,
    /// The folder of the state plugin a 2.x `OpenCode` console or a Copilot
    /// console loads.
    pub plugin_v2: Option<PathBuf>,
}

impl StatusFiles {
    /// The files of a Claude console.
    pub fn for_session(sessions_dir: &Path, id: u64) -> Self {
        StatusFiles {
            vendor: HookVendor::Claude,
            settings: Some(sessions_dir.join(format!("{id}.settings.json"))),
            status: sessions_dir.join(format!("{id}.agent-status.jsonl")),
            plugin: None,
            plugin_v2: None,
        }
    }

    /// The list of open conversations of the console whose process is `pid`;
    /// `None` for a vendor that has none.
    pub(crate) fn open_sessions(&self, pid: Option<u32>) -> Option<OpenSessions> {
        if self.vendor != HookVendor::Grok {
            return None;
        }
        let list = ralphy_proc_util::grok::operator_home()?.join("active_sessions.json");
        Some(OpenSessions::new(list, pid?))
    }

    /// The files of a console of `agent`, or `None` when its state does not
    /// come from hooks.
    pub fn for_agent(agent: Agent, sessions_dir: &Path, id: u64) -> Option<Self> {
        let claude = StatusFiles::for_session(sessions_dir, id);
        match HookVendor::of(agent)? {
            HookVendor::Claude => Some(claude),
            // Codex takes its hooks as arguments; those of Antigravity, Grok
            // Build and Kimi are in the folder Ralphy owns for each.
            vendor @ (HookVendor::Codex
            | HookVendor::Antigravity
            | HookVendor::Grok
            | HookVendor::Kimi) => Some(StatusFiles {
                vendor,
                settings: None,
                status: claude.status,
                plugin: None,
                plugin_v2: None,
            }),
            HookVendor::OpenCode => Some(StatusFiles {
                vendor: HookVendor::OpenCode,
                settings: None,
                status: claude.status,
                plugin: Some(sessions_dir.join(format!("{id}.state-plugin.js"))),
                plugin_v2: Some(sessions_dir.join(format!("{id}.state-plugin-v2"))),
            }),
            HookVendor::Copilot => Some(StatusFiles {
                vendor: HookVendor::Copilot,
                settings: None,
                status: claude.status,
                plugin: None,
                plugin_v2: Some(sessions_dir.join(format!("{id}.copilot-plugin"))),
            }),
        }
    }

    /// Write the settings file (the §4 hook set, each the `hook` entry, and
    /// the worktree `guard`) and an empty status file. The settings are the hooks and NOTHING
    /// else: the vendor merges `--settings` over the operator's own file, so
    /// their permissions and hooks stay (ADR-0059 §5).
    pub fn write(&self, hook: &HookCommand, guard: &HookCommand) -> std::io::Result<()> {
        self.write_with_env(hook, guard, &[])
    }

    /// [`write`](Self::write) with the variables the operator set for this
    /// repo's consoles. They go in this file because `--settings` is the one
    /// source that wins over the `env` of every other settings file; a
    /// variable of the process loses to them (`claude` 2.1.358, ADR-0113).
    pub fn write_with_env(
        &self,
        hook: &HookCommand,
        guard: &HookCommand,
        env: &[(&str, String)],
    ) -> std::io::Result<()> {
        self.create_status()?;
        match &self.settings {
            Some(settings) => std::fs::write(settings, settings_document(hook, guard, env)),
            None => Ok(()),
        }
    }

    /// Write the empty status file, and the folder it is in, and the state
    /// plugin when the console has one.
    pub fn create_status(&self) -> std::io::Result<()> {
        if let Some(dir) = self.status.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.status, b"")?;
        match &self.plugin {
            Some(plugin) => std::fs::write(plugin, opencode::STATE_PLUGIN),
            None => Ok(()),
        }
    }

    /// Write the empty status file and the state plugin of `major`, and give
    /// the path to name in the config: the file on 1.x, the folder on 2.x.
    pub fn create_opencode(&self, major: OpenCodeMajor) -> std::io::Result<Option<PathBuf>> {
        let Some(folder) = &self.plugin_v2 else {
            return Ok(None);
        };
        match major {
            OpenCodeMajor::V1 => {
                self.create_status()?;
                Ok(self.plugin.clone())
            }
            OpenCodeMajor::V2 => {
                if let Some(dir) = self.status.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&self.status, b"")?;
                std::fs::create_dir_all(folder)?;
                for (name, text) in opencode::STATE_PLUGIN_V2 {
                    std::fs::write(folder.join(name), text)?;
                }
                Ok(Some(folder.clone()))
            }
        }
    }

    /// Write the empty status file and the Copilot plugin folder, its hooks
    /// running `exe`, and give the folder to pass as `--plugin-dir`.
    pub fn create_copilot(&self, exe: &Path) -> std::io::Result<Option<PathBuf>> {
        let Some(folder) = &self.plugin_v2 else {
            return Ok(None);
        };
        self.create_status()?;
        std::fs::create_dir_all(folder)?;
        for (name, text) in copilot::plugin_files(exe) {
            std::fs::write(folder.join(name), text)?;
        }
        Ok(Some(folder.clone()))
    }

    pub fn remove(&self) {
        // Best effort, and quiet: a session that ended has nothing to report
        // about a file the daemon itself created.
        if let Some(settings) = &self.settings {
            let _settings = std::fs::remove_file(settings);
        }
        if let Some(plugin) = &self.plugin {
            let _plugin = std::fs::remove_file(plugin);
        }
        if let Some(folder) = &self.plugin_v2 {
            let _folder = std::fs::remove_dir_all(folder);
        }
        let _status = std::fs::remove_file(&self.status);
    }
}
