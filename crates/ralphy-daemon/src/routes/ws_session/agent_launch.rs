//! The agent launch of a console open (`agent`): the repo, the checkout and
//! the vendor gates are settled before anything is spawned.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;

use super::antigravity_root;
use super::refuse::Refusal;
use super::upgrade::{Launched, Open, Opened};
use super::{RecordAt, SessionLabels};
use crate::routes::blocking_read;
use crate::{agent_state, auth, checkout, registry, session, DaemonFailure};

/// The query value of the removed Gemini CLI agent, still named by saved desks.
const REMOVED_GEMINI: &str = "gemini";

/// Why a launch of [`REMOVED_GEMINI`] is refused: the words the CLI prints for
/// `--agent gemini` (ADR-0086 D19).
const GEMINI_REMOVED: &str = "the Gemini CLI agent was removed: use --agent antigravity";

/// A launch whose repo, checkout and gates are settled: what is asked for and
/// the directory the child runs in.
struct SettledLaunch {
    agent_str: String,
    agent: session::Agent,
    repo: String,
    project: String,
    path: String,
    checkout: Option<checkout::ConfinedCheckout>,
    cwd: PathBuf,
}

/// Refuse a Cursor console whose `cursor-agent` starts Grok Build. The first
/// read of a version runs the program, so it is off the runtime.
async fn refuse_grok_build() -> Result<(), String> {
    let program = PathBuf::from(session::launch_program(session::Agent::Cursor));
    blocking_read(move || ralphy_proc_util::cursor::refuse_grok_build(Some(&program)))
        .await
        .ok_or("unavailable")?
        .map_err(|e| e.to_string())
}

impl Open {
    pub(super) async fn agent(self) -> Opened {
        if self.query.agent.as_deref() == Some(REMOVED_GEMINI) {
            return Opened::refused(StatusCode::BAD_REQUEST, GEMINI_REMOVED);
        }
        let Some((agent_str, agent)) = self.requested_agent() else {
            return Opened::refused(StatusCode::BAD_REQUEST, "unknown agent");
        };
        let Some(repo) = self.query.repo.clone() else {
            return Opened::refused(StatusCode::BAD_REQUEST, "unknown repo");
        };
        let (project, path) = match self.registered_project(&repo, "a session") {
            Ok(found) => found,
            Err(why) => return Opened::refused(StatusCode::BAD_REQUEST, why),
        };
        let root = PathBuf::from(&path);
        let (checkout, cwd) = match self.settle_cwd(agent, &root).await {
            Ok(settled) => settled,
            Err(refusal) => return Opened::Refused(refusal),
        };
        let launch = SettledLaunch {
            agent_str,
            agent,
            repo,
            project,
            path,
            checkout,
            cwd,
        };
        self.spawn_agent(launch).await
    }

    fn requested_agent(&self) -> Option<(String, session::Agent)> {
        let agent_str = self.query.agent.as_deref()?;
        let agent = session::Agent::from_query(agent_str)?;
        Some((agent_str.to_owned(), agent))
    }

    /// The selected checkout and the directory the child runs in, once the
    /// vendor gates have passed.
    async fn settle_cwd(
        &self,
        agent: session::Agent,
        root: &Path,
    ) -> Result<(Option<checkout::ConfinedCheckout>, PathBuf), Refusal> {
        let checkout = self.resolve_checkout(root).await?;
        let cwd = checkout
            .as_ref()
            .map_or_else(|| root.to_path_buf(), |c| c.cwd().to_path_buf());
        self.vendor_gate(agent, root, &cwd)
            .await
            .map_err(|why| Refusal::refuse(StatusCode::BAD_REQUEST, why))?;
        Ok((checkout, cwd))
    }

    /// ADR-0063 §3: the selected checkout, resolved with the same resolver and
    /// confinement as every git-backed verb (`spawn_cwd`), off the runtime.
    /// INVARIANT: this returns BEFORE the vendor gates, `spec_for`
    /// and every spawn — a bad name writes nothing and spawns nothing.
    async fn resolve_checkout(
        &self,
        root: &Path,
    ) -> Result<Option<checkout::ConfinedCheckout>, Refusal> {
        let Some(name) = self.query.checkout.as_deref() else {
            return Ok(None);
        };
        let (name, primary) = (name.to_owned(), root.to_path_buf());
        let resolved = blocking_read(move || {
            let c = checkout::resolve(&name, |n| checkout::is_linked(&primary, n))?;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>(c.confine(&primary)?)
        })
        .await;
        match resolved {
            Some(Ok(c)) => Ok(Some(c)),
            Some(Err(_)) => Err(Refusal::refuse(StatusCode::BAD_REQUEST, checkout::UNKNOWN)),
            None => Err(Refusal::refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "unavailable",
            )),
        }
    }

    /// ADR-0042 D6: an ordinary Cursor run uploads the enclosing repository. The
    /// run path is gated in the adapter, but this interactive launch spawns
    /// `cursor-agent` directly — so the gate has to run here too, BEFORE the spec
    /// is built and anything is spawned: it writes `.cursorindexingignore` into the
    /// unprotected repo (announced on the daemon log) and then proceeds. A write
    /// failure (read-only tree) is the only way it stops the launch. The gate
    /// walks up from `cwd`, so a checkout gets its own opt-out and the primary
    /// keeps its own (ADR-0063 §3); the opt-in is the primary's `.ralphy/`.
    ///
    /// ADR-0086 D8/D9: an Antigravity child runs in the owned root with Ralphy's
    /// hooks file in it. The daemon may not import the adapter that writes it
    /// (ADR-0032 §10), so `antigravity_root::ensure` asks the CLI to (ADR-0040
    /// Amendment 3), and refuses the launch here when the file is still missing.
    async fn vendor_gate(
        &self,
        agent: session::Agent,
        root: &Path,
        cwd: &Path,
    ) -> Result<(), String> {
        if agent == session::Agent::Cursor {
            refuse_grok_build().await?;
            ralphy_proc_util::cursor::indexing_gate(cwd, session::cursor_indexing_allowed(root))
                .map_err(|e| e.to_string())?;
        }
        if agent == session::Agent::Antigravity {
            antigravity_root::ensure(root, &self.daemon_id).await?;
        }
        if agent == session::Agent::Kimi {
            prepare_kimi_home().await?;
        }
        Ok(())
    }

    /// The conversation this launch continues: its record's, unless the page
    /// asked for a new one, the agent cannot continue or the checkout changed
    /// (ADR-0083 D7, D21).
    fn conversation_to_continue(
        &self,
        agent: session::Agent,
        checkout: Option<&str>,
    ) -> Option<String> {
        if self.query.new == Some(1) || !agent.can_continue() {
            return None;
        }
        let id = self
            .sessions
            .conversation_to_continue(self.record.as_deref()?, checkout)?;
        tracing::info!(record = ?self.record, "the console continues its conversation");
        Some(id)
    }

    /// Why the launch must not go on, read when its turn in the queue came.
    async fn refused_after_the_wait(&self, continues: bool) -> Option<Opened> {
        if self.query.continue_only && !continues {
            return Some(not_started(DaemonFailure::ConsoleCannotContinue));
        }
        let (at, record) = (self.query.automatic.clone()?, self.record.clone()?);
        let closed = is_closed(&self.sessions, at, record).await;
        closed.then(|| not_started(DaemonFailure::ConsoleClosed))
    }

    async fn spawn_agent(self, launch: SettledLaunch) -> Opened {
        let SettledLaunch {
            agent_str,
            agent,
            repo,
            project,
            path,
            checkout,
            cwd,
        } = launch;
        // The id first: the agent-state files are named by it and must exist
        // before the child that reads them is launched (ADR-0059 §5). Only a
        // vendor with hooks gets the slot; the store dir failing to resolve means
        // no hooks, never no console. The record claim comes first, so a launch
        // that joins a live session burns no id and writes no file.
        let (_claim, joined) = self.claim_and_join().await;
        if let Some(joined) = joined {
            return joined;
        }
        let permit = self.sessions.admit(self.query.start_priority()).await;
        let checkout_name = checkout.as_ref().map(checkout::ConfinedCheckout::name);
        let continued = self.conversation_to_continue(agent, checkout_name);
        if let Some(refused) = self.refused_after_the_wait(continued.is_some()).await {
            return refused;
        }
        let id = self.sessions.reserve_id();
        let status = match agent_state::state_source(agent) {
            agent_state::StateSource::Hooks => auth::store_dir()
                .ok()
                .and_then(|d| agent_state::StatusFiles::for_agent(agent, &d.join("sessions"), id)),
            agent_state::StateSource::None => None,
        };
        // The fallback `--name` is built from the project NAME: a remoteless repo's
        // identity is a `path-<hash>` key, and the operator reads this name.
        let project = registry::project_name(&project, &path);
        let root = PathBuf::from(&path);
        let console = self.query.name().map(str::to_owned);
        // Off the worker: a Claude spec waits on `claude --version`, up to the
        // read limit, and a tokio worker must not wait on a child process.
        let built = tokio::task::spawn_blocking(move || {
            let mut spec = session::spec_with_status(
                agent,
                &root,
                cwd,
                &project,
                console.as_deref(),
                24,
                80,
                status,
            );
            if let Some(id) = continued {
                session::continue_agent_conversation(agent, &mut spec, id);
            }
            spec
        })
        .await;
        let spec = match built {
            Ok(spec) => spec,
            Err(e) => {
                tracing::warn!(error = %e, "failed to build an ADE session");
                return Opened::refused(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "failed to spawn session",
                );
            }
        };
        // Lifted before the spec moves into the spawn: the bridge announces the name
        // in `session-open`, which is how the shell learns it without deriving the
        // format a second time.
        let labels = SessionLabels {
            name: spec.name.clone(),
            checkout: checkout.as_ref().map(|c| c.name().to_owned()),
            watching: false,
        };
        let spawned = self.sessions.spawn_attached_as(
            id,
            repo.clone(),
            agent_str.clone(),
            "agent".to_owned(),
            None,
            labels.checkout.clone(),
            self.record.clone(),
            spec,
        );
        let launched = Launched {
            agent: &agent_str,
            repo: Some(repo),
            labels,
        };
        self.open_spawned(spawned, permit, launched)
    }
}

fn not_started(why: DaemonFailure) -> Opened {
    Opened::Refused(Refusal::Fail(why.failure(&[]), None))
}

/// Write the status hooks into the home Ralphy owns for Kimi. `Err` is the
/// reason the console shows.
async fn prepare_kimi_home() -> Result<(), String> {
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    let ready = tokio::task::spawn_blocking(move || {
        let home = ralphy_proc_util::kimi::owned_home()?;
        ralphy_proc_util::kimi::prepare_home(&home, &exe)
    });
    match ready.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(format!("kimi: {e:#}")),
        Err(e) => Err(format!("kimi: preparing its folder failed: {e}")),
    }
}

/// Whether the console of `record` was closed on the desk that had it.
pub(super) async fn is_closed(
    sessions: &session::SessionManager,
    at: RecordAt,
    record: String,
) -> bool {
    let desk = match at {
        RecordAt::OwnDesk(desk) => desk,
        RecordAt::OtherDesk => return !sessions.keeps_for_another_desk(&record),
    };
    let closed = blocking_read(move || {
        // An unreadable desk closes no console.
        crate::desk::load_from(&desk).is_ok_and(|desk| desk.windows.iter().all(|w| w.id != record))
    });
    closed.await.unwrap_or(false)
}
