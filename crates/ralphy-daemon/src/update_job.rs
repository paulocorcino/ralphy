//! The **update job** of this daemon: the hosts it updates, one at a time, and how far each one
//! is (ADR-0067, amendment of 2026-12-29, V8). The page only shows it. The work is
//! `ralphy host update`, one command for each side of its question.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::dispatch::{ProcessSpawner, Spawner};
use crate::own_update;
use crate::peer::PeerDescriptor;
use crate::routes::{push, Push};
use crate::update_record::read_if_there;

mod own;
mod work;

use own::OwnUpdate;

/// The format of the file. Another version of Ralphy can read it after this computer was
/// updated or went back, and a job in a format that it does not know ends there.
const FORMAT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Waiting,
    /// The new version is on its way to the host.
    Preparing,
    /// The operator reads the question.
    Asking,
    /// The operator agreed.
    Agreed,
    /// The host can have the new version from here on.
    Changing,
    /// The operator said no, and the host still has the part file.
    Refused,
    Done,
    Failed,
    Cancelled,
    /// Update all left the host as it was. The operator can still update it alone.
    Skipped,
}

impl Phase {
    fn is_the_end(self) -> bool {
        match self {
            Phase::Done | Phase::Failed | Phase::Cancelled | Phase::Skipped => true,
            Phase::Waiting
            | Phase::Preparing
            | Phase::Asking
            | Phase::Agreed
            | Phase::Changing
            | Phase::Refused => false,
        }
    }

    /// Where a new daemon goes on. It does not look for the command of the old one.
    fn after_a_restart(self) -> Phase {
        match self {
            Phase::Preparing | Phase::Asking | Phase::Agreed => Phase::Waiting,
            Phase::Waiting
            | Phase::Changing
            | Phase::Refused
            | Phase::Done
            | Phase::Failed
            | Phase::Cancelled
            | Phase::Skipped => self,
        }
    }
}

/// The question of one host, as `--step prepare` printed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Decision {
    from: String,
    to: String,
    informs: Vec<String>,
    asks: Option<String>,
    /// What the answer is about; it goes back to the command as it came.
    facts: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct HostUpdate {
    daemon_id: String,
    name: String,
    destination: String,
    phase: Phase,
    #[serde(default)]
    decision: Option<Decision>,
    /// What the command said last.
    #[serde(default)]
    note: Option<String>,
    /// Why the host was not updated.
    #[serde(default)]
    why: Option<String>,
    /// The technical cause of `why`.
    #[serde(default)]
    detail: Option<String>,
}

impl HostUpdate {
    fn waiting(host: &PeerDescriptor) -> HostUpdate {
        let tunnel = host.tunnel.as_ref();
        HostUpdate {
            daemon_id: host.daemon_id.clone(),
            name: host.name.clone(),
            destination: tunnel.map_or_default(|tunnel| tunnel.destination.clone()),
            phase: Phase::Waiting,
            decision: None,
            note: None,
            why: None,
            detail: None,
        }
    }
}

/// What the operator wants to update.
pub(crate) struct Asked {
    pub(crate) hosts: Vec<PeerDescriptor>,
    /// They agreed to the whole list: no host asks a question of its own.
    pub(crate) all: bool,
    pub(crate) this_computer: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Job {
    format: u32,
    id: String,
    /// Update all: the operator agreed to the list, so a host with a question is skipped.
    #[serde(default)]
    all: bool,
    /// This computer, when it is on the list. It is the first one.
    #[serde(default)]
    this: Option<OwnUpdate>,
    hosts: Vec<HostUpdate>,
    /// The operator asked for the end while a host was in progress.
    #[serde(default)]
    stop: bool,
    /// Why the whole job ended before its hosts did.
    #[serde(default)]
    ended: Option<String>,
}

impl Job {
    fn is_active(&self) -> bool {
        let mut phases = self.hosts.iter().map(|host| host.phase);
        let own = self.this.as_ref().map(|own| own.phase);
        self.ended.is_none()
            && (own.is_some_and(|own| !own.is_the_end()) || phases.any(|p| !p.is_the_end()))
    }

    fn ended_with(reason: String) -> Job {
        Job {
            format: FORMAT,
            id: String::new(),
            all: false,
            this: None,
            hosts: Vec::new(),
            stop: false,
            ended: Some(reason),
        }
    }
}

/// Why a request about the job was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// A job is active: there is one at a time.
    Running,
    /// The job is not the active one, or no question of it is open.
    NotOpen,
}

struct State {
    job: Option<Job>,
    /// A thread does the work of the job now.
    working: bool,
}

pub(crate) struct UpdateJobs {
    store: PathBuf,
    pushes: broadcast::Sender<Push>,
    spawner: Box<dyn Spawner>,
    /// What this daemon does when the new one is in place; a test replaces it.
    end_this_daemon: fn(),
    state: Mutex<State>,
}

impl UpdateJobs {
    pub(crate) fn of(store: &Path, pushes: broadcast::Sender<Push>) -> Arc<UpdateJobs> {
        UpdateJobs::with(
            store,
            pushes,
            Box::new(ProcessSpawner),
            own_update::end_this_daemon,
        )
    }

    /// Those of a daemon that starts: it goes on with the job that the last one left.
    pub(crate) fn resumed(store: &Path, pushes: &broadcast::Sender<Push>) -> Arc<UpdateJobs> {
        let jobs = UpdateJobs::of(store, pushes.clone());
        jobs.resume();
        jobs
    }

    fn with(
        store: &Path,
        pushes: broadcast::Sender<Push>,
        spawner: Box<dyn Spawner>,
        end_this_daemon: fn(),
    ) -> Arc<UpdateJobs> {
        let job = read(store).unwrap_or_else(|e| {
            let reason = format!("{e:#}");
            tracing::warn!(reason, "the update of hosts does not go on");
            Some(Job::ended_with(reason))
        });
        Arc::new(UpdateJobs {
            store: store.to_owned(),
            pushes,
            spawner,
            end_this_daemon,
            state: Mutex::new(State {
                job,
                working: false,
            }),
        })
    }

    fn resume(self: &Arc<Self>) {
        let mut state = self.lock();
        let Some(job) = state.job.as_mut().filter(|job| job.is_active()) else {
            return;
        };
        for host in &mut job.hosts {
            host.phase = host.phase.after_a_restart();
            if job.stop && host.phase == Phase::Waiting {
                host.phase = Phase::Refused;
            }
        }
        self.changed(&state);
        self.work(state);
    }

    /// Start the update of what `asked` names, and give the id of the job.
    pub(crate) fn start(self: &Arc<Self>, asked: &Asked) -> Result<String, Refused> {
        let mut state = self.lock();
        if state.job.as_ref().is_some_and(Job::is_active) {
            return Err(Refused::Running);
        }
        let id = uuid::Uuid::new_v4().to_string();
        state.job = Some(Job {
            format: FORMAT,
            id: id.clone(),
            all: asked.all,
            this: asked.this_computer.then(|| OwnUpdate::waiting(&self.store)),
            hosts: asked.hosts.iter().map(HostUpdate::waiting).collect(),
            stop: false,
            ended: None,
        });
        self.changed(&state);
        self.work(state);
        Ok(id)
    }

    /// The operator agrees to the open question of the job `id`.
    pub(crate) fn agree(self: &Arc<Self>, id: &str) -> Result<(), Refused> {
        let mut state = self.lock();
        let job = active(&mut state, id)?;
        let open = job.hosts.iter_mut().find(|h| h.phase == Phase::Asking);
        open.ok_or(Refused::NotOpen)?.phase = Phase::Agreed;
        self.changed(&state);
        self.work(state);
        Ok(())
    }

    /// End the job `id`: at once when it waits for an answer, else after the host in progress.
    pub(crate) fn stop(self: &Arc<Self>, id: &str) -> Result<(), Refused> {
        let mut state = self.lock();
        let job = active(&mut state, id)?;
        job.stop = true;
        for host in &mut job.hosts {
            host.phase = match host.phase {
                Phase::Waiting => Phase::Cancelled,
                Phase::Asking => Phase::Refused,
                other @ (Phase::Preparing
                | Phase::Agreed
                | Phase::Changing
                | Phase::Refused
                | Phase::Done
                | Phase::Failed
                | Phase::Cancelled
                | Phase::Skipped) => other,
            };
        }
        self.changed(&state);
        self.work(state);
        Ok(())
    }

    /// What the page shows of the last job; it is `null` before the first one.
    pub(crate) fn view(&self) -> Value {
        let state = self.lock();
        let job = state.job.as_ref().map(|job| {
            let hosts: Vec<Value> = job.hosts.iter().map(view_of).collect();
            let this = job.this.as_ref();
            json!({
                "id": job.id,
                "all": job.all,
                "this": this.map(|own| json!({ "phase": own.phase, "why": own.why })),
                "active": job.is_active(),
                "stop": job.stop,
                "ended": job.ended,
                "hosts": hosts,
            })
        });
        json!({ "job": job })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Save the job, and tell each open page. A file that cannot be written costs only what a
    /// restart of the daemon would read.
    fn changed(&self, state: &State) {
        if let Some(Err(e)) = state.job.as_ref().map(|job| write(&self.store, job)) {
            let error = format!("{e:#}");
            tracing::warn!(error, "a restart will not go on with the update of hosts");
        }
        push(&self.pushes, Push::Updates);
    }
}

fn view_of(host: &HostUpdate) -> Value {
    let decision = host.decision.as_ref();
    json!({
        "daemon_id": host.daemon_id,
        "name": host.name,
        "phase": host.phase,
        "from": decision.map(|d| &d.from),
        "to": decision.map(|d| &d.to),
        "informs": decision.map_or_default(|d| d.informs.clone()),
        "asks": decision.and_then(|d| d.asks.as_ref()),
        "note": host.note,
        "detail": host.detail,
        "why": host.why,
    })
}

fn active<'a>(state: &'a mut State, id: &str) -> Result<&'a mut Job, Refused> {
    let job = state.job.as_mut();
    job.filter(|job| job.id == id && job.is_active())
        .ok_or(Refused::NotOpen)
}

fn path_in(store: &Path) -> PathBuf {
    store.join("update-job.json")
}

fn read(store: &Path) -> Result<Option<Job>> {
    #[derive(Deserialize)]
    struct Format {
        format: u32,
    }
    let Some(text) = read_if_there(&path_in(store))? else {
        return Ok(None);
    };
    let cannot = || "this version cannot continue the last update. Start it again";
    let Format { format } = serde_json::from_slice(&text).with_context(cannot)?;
    anyhow::ensure!(format == FORMAT, cannot());
    serde_json::from_slice(&text).map(Some).with_context(cannot)
}

/// In one step: a daemon that starts reads the job before or this one.
fn write(store: &Path, job: &Job) -> Result<()> {
    let path = path_in(store);
    let text = serde_json::to_vec(job).context("serializing the update job")?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text).with_context(|| format!("writing {}", temporary.display()))?;
    std::fs::rename(&temporary, &path).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
pub(crate) mod tests;
