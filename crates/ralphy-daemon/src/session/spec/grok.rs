//! The Grok Build console: its own service, the id of its
//! conversation, and the plugin folder with the status hooks (ADR-0114 D13).

use std::path::{Path, PathBuf};

use ralphy_proc_util::grok::{
    console_plugin_dir, prepare_console_plugin, NO_LEADER, PLUGIN_DIR_FLAG,
};

use super::conversation::open_conversation;
use super::SessionSpec;
use crate::agent_state::StatusFiles;

/// The Grok Build part of [`spec_with_status`](super::spec_with_status). The
/// operator's own plugins and hooks still load. A failed write launches the
/// console without the hooks, as for Claude.
pub(super) fn add_grok_launch(spec: &mut SessionSpec, status: Option<StatusFiles>) {
    // Without it, a shared service sends the state of one console to another.
    spec.args.push(NO_LEADER.into());
    open_conversation(spec);
    let Some(files) = status else {
        return;
    };
    let added = console_plugin_dir().and_then(|plugin| add_status_hooks(spec, files, &plugin));
    if let Err(e) = added {
        tracing::warn!(
            error = %format!("{e:#}"),
            "could not write the console's Grok Build plugin; launching without the hooks"
        );
    }
}

fn add_status_hooks(
    spec: &mut SessionSpec,
    files: StatusFiles,
    plugin: &Path,
) -> anyhow::Result<()> {
    prepare_console_plugin(plugin, &PathBuf::from(crate::dispatch::ralphy_exe()))?;
    files.create_status()?;
    spec.args.extend([PLUGIN_DIR_FLAG.into(), plugin.into()]);
    super::tail_status_file(spec, files);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Agent;

    /// A session keeps the path of its plugin folder, so the folder must stay
    /// when the console that made it ends.
    #[test]
    fn every_console_has_the_same_plugin_folder_and_it_stays() {
        let store = tempfile::tempdir().expect("a temp dir");
        let plugin = store.path().join("plugin");
        let sessions = store.path().join("sessions");
        for id in [7, 8] {
            let files = StatusFiles::for_agent(Agent::Grok, &sessions, id).expect("hooks");
            let mut spec = crate::session::spec_for(
                Agent::Grok,
                store.path(),
                store.path().to_path_buf(),
                "o/r",
                (24, 80),
            );
            add_status_hooks(&mut spec, files, &plugin).expect("the hooks");
            let plugin = plugin.as_os_str();
            assert_eq!(spec.args.first(), Some(&NO_LEADER.into()));
            assert!(spec
                .args
                .ends_with(&[PLUGIN_DIR_FLAG.into(), plugin.into()]));
            let tailed = spec.status.expect("the daemon tails the status file");
            assert!(tailed.status.is_file());
            tailed.remove();
            assert!(!tailed.status.exists());
        }
        assert!(plugin.join("hooks/hooks.json").is_file());
    }
}
