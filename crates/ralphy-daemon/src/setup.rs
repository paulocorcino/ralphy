//! The first-run setup in the daemon store (ADR-0102 D1-D4): the first start
//! names the daemon, records the setup as pending and mints a setup code. The
//! daemon store is the one owner of these files; the CLI and the tray call here.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::audit::{Actor, Audit, Event, EventKind};
use crate::identity::{self, AVATARS};

mod code;
mod link_page;
mod state;

pub use code::SetupCode;
pub use state::{SetupState, SetupStatus, Step, StepOutcome, Steps};

/// What a start of the daemon leaves for the first-run setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstStart {
    /// The setup waits for its owner, who opens it with this code.
    Pending(SetupCode),
    Done,
}

/// Run the first start on `store`: a store with no identity gets a name from
/// `hostname` and a pending setup; each start while pending writes a new code.
/// A store from before the first-run setup existed reads as done.
pub fn first_start(store: &Path, hostname: &str) -> Result<FirstStart> {
    if identity::load_from(&identity_path(store))?.is_none() {
        // Pending first: an identity with no setup state reads as done.
        state::save(store, SetupState::pending())?;
        identity::baptize_new(
            &identity_path(store),
            identity::suggest_name(hostname),
            any_avatar(),
        )?;
    }
    if read_state(store)?.is_done() {
        return Ok(FirstStart::Done);
    }
    // A page from an older start holds an old code.
    link_page::delete(store)?;
    Ok(FirstStart::Pending(code::mint(store)?))
}

fn identity_path(store: &Path) -> PathBuf {
    store.join("daemon.toml")
}

fn any_avatar() -> String {
    let mut bytes = [0u8; 2];
    getrandom::fill(&mut bytes).expect("the OS CSPRNG must be available to pick an avatar");
    let pick = usize::from(u16::from_le_bytes(bytes)) % AVATARS.len();
    AVATARS.get(pick).copied().unwrap_or_default().to_owned()
}

/// The setup state of `store`. A store with an identity and no setup state
/// is done; a store with neither is pending.
pub fn read_state(store: &Path) -> Result<SetupState> {
    if let Some(state) = state::load(store)? {
        return Ok(state);
    }
    if identity::load_from(&identity_path(store))?.is_some() {
        return Ok(SetupState {
            status: SetupStatus::Done,
            steps: Steps::default(),
        });
    }
    Ok(SetupState::pending())
}

/// The setup code of `store`, or `None` when the store has none.
pub fn read_code(store: &Path) -> Result<Option<SetupCode>> {
    code::read(store)
}

/// Whether `candidate` is the setup code of `store`.
pub fn code_matches(store: &Path, candidate: &str) -> Result<bool> {
    code::matches(store, candidate)
}

/// Record `outcome` for `step`. Refused when the setup is done.
pub fn mark_step(store: &Path, step: Step, outcome: StepOutcome) -> Result<()> {
    let mut state = read_state(store)?;
    if state.is_done() {
        bail!("the first-run setup is already done");
    }
    state.record(step, outcome);
    state::save(store, state)
}

/// Mark the setup done and delete its code and its link page. The code goes
/// even when the page cannot be deleted; that error is returned after.
pub fn finish(store: &Path) -> Result<()> {
    let mut state = read_state(store)?;
    state.status = SetupStatus::Done;
    state::save(store, state)?;
    let page = link_page::delete(store);
    code::delete(store)?;
    page
}

/// [`finish`] for the console setup, which has no request for the audit layer
/// to see: it also writes the `setup_finished` audit line (ADR-0102 D12).
pub fn finish_from_console(store: &Path) -> Result<()> {
    finish(store)?;
    let event = Event::new(EventKind::SetupFinished, None, Actor::Unknown);
    Audit::in_dir(Some(store.to_path_buf())).record(&event);
    Ok(())
}

/// Write the owner-only page that moves the browser to `link`, and return
/// its path. The setup link holds the code, so a command line never does.
pub fn write_link_page(store: &Path, link: &str) -> Result<PathBuf> {
    link_page::write(store, link)
}

/// The link that opens the first-run setup: the code rides in the fragment
/// only, which no browser sends to a server (ADR-0102 D4).
pub fn setup_link(host: &str, port: u16, code: &SetupCode) -> String {
    format!("http://{host}:{port}/#setup={}", code.expose())
}

/// [`setup_link`] through the operator's proxy, which serves `name` over https.
pub fn public_setup_link(name: &str, code: &SetupCode) -> String {
    format!("https://{name}/#setup={}", code.expose())
}

#[cfg(test)]
mod tests;
