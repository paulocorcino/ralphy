//! The commands of the update job, one after the other, on a thread of their own: the stop of
//! the daemon does not wait for them.

use std::io::{BufRead, BufReader};
use std::sync::{Arc, MutexGuard};

use anyhow::{Context, Result};
use serde::Deserialize;

use super::own::{self, OwnStep};
use super::{Decision, HostUpdate, Job, Phase, State, UpdateJobs};
use crate::dispatch::{self, UpdateStep};

/// A line of the command that the job uses. The other lines are for a page that adds a host.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Line {
    Note {
        text: String,
    },
    Decision(Decision),
    Changing,
    Updated,
    Failed {
        message: String,
        #[serde(default)]
        detail: Option<String>,
    },
    #[serde(other)]
    Other,
}

/// What the thread does next.
enum Work {
    ThisComputer(OwnStep),
    Host(Task),
}

/// One command to run.
struct Task {
    host: usize,
    destination: String,
    step: UpdateStep,
}

impl UpdateJobs {
    /// Start the thread that does the work, when none does.
    pub(super) fn work(self: &Arc<Self>, mut state: MutexGuard<'_, State>) {
        if state.working {
            return;
        }
        state.working = true;
        drop(state);
        let jobs = Arc::clone(self);
        let thread = std::thread::Builder::new().name("host-updates".into());
        if let Err(e) = thread.spawn(move || jobs.work_to_the_end()) {
            tracing::warn!(error = %e, "could not start the update of hosts");
            self.lock().working = false;
        }
    }

    fn work_to_the_end(&self) {
        while let Some(work) = self.next() {
            match work {
                Work::ThisComputer(step) => {
                    if !self.update_this_computer(&step) {
                        return;
                    }
                }
                Work::Host(task) => {
                    let ran = self.run(&task);
                    self.ended(&task, ran);
                }
            }
        }
    }

    /// The next step, or `None` when the job ended or waits for an answer.
    fn next(&self) -> Option<Work> {
        let mut state = self.lock();
        let work = state.job.as_mut().and_then(|job| {
            let own = own::step_for(job).map(Work::ThisComputer);
            own.or_else(|| next_host(job).map(Work::Host))
        });
        match &work {
            Some(_) => self.changed(&state),
            None => state.working = false,
        }
        work
    }

    fn run(&self, task: &Task) -> Result<()> {
        let argv = dispatch::host_update_argv(&task.destination, &task.step);
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let program = dispatch::ralphy_exe();
        let mut child = self
            .spawner
            .spawn(&program, &argv, &self.store, None)
            .context("starting the update of the host")?;
        if let Some(output) = child.take_output() {
            for line in BufReader::new(output).split(b'\n') {
                let line = line.context("reading what the update says")?;
                self.heard(task.host, &line);
            }
        }
        child.wait().context("waiting for the update of the host")?;
        Ok(())
    }

    fn heard(&self, at: usize, line: &[u8]) {
        let Ok(line) = serde_json::from_slice::<Line>(line) else {
            let line = String::from_utf8_lossy(line);
            tracing::debug!(%line, "the update of a host said something else");
            return;
        };
        self.change(at, |host, rules| match line {
            Line::Note { text } => host.note = Some(text),
            Line::Decision(decision) => {
                host.phase = match &decision.asks {
                    _ if !rules.all => Phase::Asking,
                    Some(_) => Phase::Refused,
                    None => Phase::Agreed,
                };
                host.decision = Some(decision);
            }
            Line::Changing => host.phase = Phase::Changing,
            Line::Updated => host.phase = Phase::Done,
            Line::Failed { message, detail } => {
                host.why = Some(message);
                host.detail = detail;
            }
            Line::Other => {}
        });
    }

    /// The command of `task` ended. One that said nothing of its end did not update the host.
    fn ended(&self, task: &Task, ran: Result<()>) {
        self.change(task.host, |host, rules| {
            if matches!(task.step, UpdateStep::Discard) {
                host.phase = after_discard(host, &rules);
                return;
            }
            if let Err(e) = ran {
                host.why = Some("the update could not start. Try again".to_owned());
                host.detail = Some(format!("{e:#}"));
            }
            if rules.stop && host.phase == Phase::Asking {
                host.phase = Phase::Refused;
            }
            if did_not_end(&task.step, host.phase) {
                host.phase = without_an_end(host.phase, &rules);
                let no_reason = || "the update stopped. Try again".to_owned();
                host.why.get_or_insert_with(no_reason);
            }
        });
    }

    fn change(&self, at: usize, edit: impl FnOnce(&mut HostUpdate, Rules)) {
        let mut state = self.lock();
        if let Some(job) = state.job.as_mut() {
            let rules = Rules {
                all: job.all,
                stop: job.stop,
            };
            if let Some(host) = job.hosts.get_mut(at) {
                edit(host, rules);
            }
        }
        self.changed(&state);
    }
}

/// What the whole job says about each host.
struct Rules {
    all: bool,
    stop: bool,
}

/// In Update all nobody said no: the host had a question.
fn after_discard(host: &HostUpdate, rules: &Rules) -> Phase {
    let asked = host.decision.as_ref().is_some_and(|d| d.asks.is_some());
    if rules.all && asked {
        Phase::Skipped
    } else {
        Phase::Cancelled
    }
}

/// Update all skips a host that it could not start to change.
fn without_an_end(phase: Phase, rules: &Rules) -> Phase {
    if rules.all && phase != Phase::Changing {
        Phase::Skipped
    } else {
        Phase::Failed
    }
}

/// The command for the first host that has no end yet.
fn next_host(job: &mut Job) -> Option<Task> {
    let mut hosts = job.hosts.iter_mut().enumerate();
    let (at, host) = hosts.find(|(_, host)| !host.phase.is_the_end())?;
    let step = step_for(host)?;
    Some(Task {
        host: at,
        destination: host.destination.clone(),
        step,
    })
}

/// Whether the command of `step` left the host where it was. The answer to a question can come
/// before the command that asked it ends.
fn did_not_end(step: &UpdateStep, phase: Phase) -> bool {
    match step {
        UpdateStep::Prepare => phase == Phase::Preparing,
        UpdateStep::Finish(_) => matches!(phase, Phase::Agreed | Phase::Changing),
        UpdateStep::Outcome(_) => phase == Phase::Changing,
        UpdateStep::Discard => false,
    }
}

/// The command for the phase of `host`, which goes to the phase of that command.
fn step_for(host: &mut HostUpdate) -> Option<UpdateStep> {
    match host.phase {
        Phase::Waiting => {
            host.phase = Phase::Preparing;
            host.decision = None;
            Some(UpdateStep::Prepare)
        }
        Phase::Agreed => {
            let facts = host.decision.as_ref().map(|d| d.facts.to_string());
            Some(UpdateStep::Finish(facts.unwrap_or_default()))
        }
        Phase::Changing => {
            let sent = host.decision.as_ref().map(|d| d.to.clone());
            Some(UpdateStep::Outcome(sent.unwrap_or_default()))
        }
        Phase::Refused => Some(UpdateStep::Discard),
        Phase::Preparing
        | Phase::Asking
        | Phase::Done
        | Phase::Failed
        | Phase::Cancelled
        | Phase::Skipped => None,
    }
}
